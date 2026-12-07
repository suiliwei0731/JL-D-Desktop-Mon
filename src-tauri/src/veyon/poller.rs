// 轮询调度器：双通道调度，总览只刷新当前页。
// 快速通道：当前页设备，hoststate + framebuffer，10 并发，间隔 = settings.refresh_interval。
// 状态通道：全部设备 hoststate，8 并发、1s 超时，间隔由前端按页面下传（总览 10s / 其他页 30s）。
// 事件：
//   veyon://status -> { deviceId, status, detail }
//   veyon://frame  -> { deviceId, dataUrl }
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use chrono::Utc;
use rusqlite::params;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::secret;
use super::webapi::{HostState, WebApi, WebApiError};
use super::VeyonAuthKey;
use crate::db::{repository, Db};
use crate::error::AppError;
use crate::models::{Device, Settings};

/// 快速通道并发（当前页画面）
const FRAME_CONCURRENCY: usize = 10;
/// 状态通道并发（全量状态）
const STATUS_CONCURRENCY: usize = 8;
/// 调度 tick
const TICK: Duration = Duration::from_millis(200);
/// 单台状态探测超时
const STATUS_TIMEOUT: Duration = Duration::from_secs(1);
/// 配置/私钥缓存刷新间隔（视图变化时立即刷新）
const DATA_TTL: Duration = Duration::from_secs(1);

/// 轮询控制句柄（作为 Tauri state 托管）
pub struct PollControl {
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    /// 当前页设备集合（只有这些设备抓画面）
    active_ids: Arc<Mutex<HashSet<i64>>>,
    /// 状态轮询间隔（秒），由前端按页面下传
    status_interval: Arc<AtomicI64>,
    /// 视图版本号：变化时新页设备立即抓取
    epoch: Arc<AtomicU64>,
    /// 单机推流期间暂停总览抓帧与全量状态扫描
    paused: Arc<AtomicBool>,
}

impl PollControl {
    pub fn new() -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(true)),
            running: Arc::new(AtomicBool::new(false)),
            active_ids: Arc::new(Mutex::new(HashSet::new())),
            status_interval: Arc::new(AtomicI64::new(30)),
            epoch: Arc::new(AtomicU64::new(0)),
            paused: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// 单机推流开关：暂停时完全不抓帧、不扫状态，把带宽让给推流
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }

    /// 前端上报当前页设备与状态轮询间隔；新页设备在下一 tick 立即抓取。
    pub fn set_view(&self, ids: Vec<i64>, status_interval: i64) {
        if let Ok(mut set) = self.active_ids.lock() {
            set.clear();
            set.extend(ids);
        }
        self.status_interval
            .store(status_interval.clamp(5, 3600), Ordering::SeqCst);
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }
}

impl Default for PollControl {
    fn default() -> Self {
        Self::new()
    }
}

pub fn start(app: AppHandle, ctl: &PollControl) {
    if ctl.running.swap(true, Ordering::SeqCst) {
        return; // 已在运行
    }
    ctl.stop.store(false, Ordering::SeqCst);
    let stop = ctl.stop.clone();
    let running = ctl.running.clone();
    let active_ids = ctl.active_ids.clone();
    let status_interval = ctl.status_interval.clone();
    let epoch = ctl.epoch.clone();
    let paused = ctl.paused.clone();
    tauri::async_runtime::spawn(async move {
        run_loop(app, stop, active_ids, status_interval, epoch, paused).await;
        running.store(false, Ordering::SeqCst);
    });
}

pub fn stop(ctl: &PollControl) {
    ctl.stop.store(true, Ordering::SeqCst);
}

async fn run_loop(
    app: AppHandle,
    stop: Arc<AtomicBool>,
    active_ids: Arc<Mutex<HashSet<i64>>>,
    status_interval: Arc<AtomicI64>,
    epoch: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
) {
    tracing::info!("Veyon 轮询已启动");
    let api = Arc::new(WebApi::new());
    let uid_cache: Arc<Mutex<HashMap<i64, String>>> = Arc::new(Mutex::new(HashMap::new()));
    let last_reported: Arc<Mutex<HashMap<i64, String>>> = Arc::new(Mutex::new(HashMap::new()));
    let frame_slots = Arc::new(Semaphore::new(FRAME_CONCURRENCY));
    let status_slots = Arc::new(Semaphore::new(STATUS_CONCURRENCY));

    let mut tasks: tokio::task::JoinSet<()> = tokio::task::JoinSet::new();
    let mut last_frame_at: HashMap<i64, Instant> = HashMap::new();
    let mut last_status_at: HashMap<i64, Instant> = HashMap::new();
    let mut seen_epoch = epoch.load(Ordering::SeqCst);

    // 配置/私钥缓存：大屏需要毫秒级唤醒，不能每轮读库并做 DPAPI 解密
    let mut settings = Settings::default();
    let mut devices: Vec<Device> = Vec::new();
    let mut key: Option<VeyonAuthKey> = None;
    let mut data_loaded = false;
    let mut data_at = Instant::now();

    while !stop.load(Ordering::SeqCst) {
        while tasks.try_join_next().is_some() {}

        // 单机推流期间完全暂停总览抓帧与状态扫描，退出推流后自动恢复
        if paused.load(Ordering::SeqCst) {
            tokio::time::sleep(TICK).await;
            continue;
        }

        let current_epoch = epoch.load(Ordering::SeqCst);
        if !data_loaded || current_epoch != seen_epoch || data_at.elapsed() >= DATA_TTL {
            match snapshot(&app) {
                Ok((s, d)) => {
                    settings = s;
                    devices = d;
                }
                Err(e) => tracing::warn!("轮询读取配置失败: {e}"),
            }
            // 私钥仅在主进程内存使用
            key = secret::load(&app).ok().flatten();
            data_loaded = true;
            data_at = Instant::now();
        }
        let active: HashSet<i64> = active_ids.lock().map(|s| s.clone()).unwrap_or_default();

        // 视图变化：切页时新页设备立即到期；离开总览时清空全量状态，进入其他页先扫一遍
        if current_epoch != seen_epoch {
            seen_epoch = current_epoch;
            if active.is_empty() {
                last_frame_at.clear();
                last_status_at.clear();
            } else {
                for id in &active {
                    last_frame_at.remove(id);
                    last_status_at.remove(id);
                }
            }
        }

        let now = Instant::now();
        let frame_interval = Duration::from_secs(settings.refresh_interval.clamp(1, 3600) as u64);
        let status_every =
            Duration::from_secs(status_interval.load(Ordering::SeqCst).clamp(5, 3600) as u64);

        // 快速通道：只抓当前页
        for device in devices.iter().filter(|d| active.contains(&d.device_id)) {
            let due = last_frame_at
                .get(&device.device_id)
                .is_none_or(|t| now.duration_since(*t) >= frame_interval);
            if !due {
                continue;
            }
            let Ok(permit) = frame_slots.clone().try_acquire_owned() else {
                break;
            };
            last_frame_at.insert(device.device_id, now);
            last_status_at.insert(device.device_id, now);
            spawn_frame_task(
                &mut tasks,
                &app,
                &api,
                &settings,
                &key,
                &uid_cache,
                &last_reported,
                device.clone(),
                Some(settings.frame_width.clamp(160, 4096) as u32),
                permit,
            );
        }

        // 状态通道：全量按间隔到期才查；已被快速通道刷新的设备会被跳过。
        for device in &devices {
            let due = last_status_at
                .get(&device.device_id)
                .is_none_or(|t| now.duration_since(*t) >= status_every);
            if !due {
                continue;
            }
            let Ok(permit) = status_slots.clone().try_acquire_owned() else {
                break;
            };
            last_status_at.insert(device.device_id, now);
            spawn_status_task(
                &mut tasks,
                &app,
                &api,
                &uid_cache,
                &last_reported,
                device.clone(),
                settings.webapi_port.clamp(1, 65535) as u16,
                permit,
            );
        }

        tokio::time::sleep(TICK).await;
    }

    tracing::info!("Veyon 轮询已停止");
    while tasks.join_next().await.is_some() {}
}

#[allow(clippy::too_many_arguments)]
fn spawn_frame_task(
    tasks: &mut tokio::task::JoinSet<()>,
    app: &AppHandle,
    api: &Arc<WebApi>,
    settings: &Settings,
    key: &Option<VeyonAuthKey>,
    uid_cache: &Arc<Mutex<HashMap<i64, String>>>,
    last_reported: &Arc<Mutex<HashMap<i64, String>>>,
    device: Device,
    width: Option<u32>,
    permit: OwnedSemaphorePermit,
) {
    let app = app.clone();
    let api = api.clone();
    let settings = settings.clone();
    let key = key.clone();
    let uid_cache = uid_cache.clone();
    let last_reported = last_reported.clone();
    tasks.spawn(async move {
        let _permit = permit;
        poll_frame(
            &app,
            &api,
            &device,
            &settings,
            key.as_ref(),
            &uid_cache,
            &last_reported,
            width,
        )
        .await;
    });
}

#[allow(clippy::too_many_arguments)]
fn spawn_status_task(
    tasks: &mut tokio::task::JoinSet<()>,
    app: &AppHandle,
    api: &Arc<WebApi>,
    uid_cache: &Arc<Mutex<HashMap<i64, String>>>,
    last_reported: &Arc<Mutex<HashMap<i64, String>>>,
    device: Device,
    port: u16,
    permit: OwnedSemaphorePermit,
) {
    let app = app.clone();
    let api = api.clone();
    let uid_cache = uid_cache.clone();
    let last_reported = last_reported.clone();
    tasks.spawn(async move {
        let _permit = permit;
        update_status(&app, &api, &device, port, &uid_cache, &last_reported).await;
    });
}

/// 当前页设备：状态 + 画面。width=None 时抓原始（多屏合并）分辨率。
#[allow(clippy::too_many_arguments)]
async fn poll_frame(
    app: &AppHandle,
    api: &WebApi,
    device: &Device,
    settings: &Settings,
    key: Option<&VeyonAuthKey>,
    uid_cache: &Mutex<HashMap<i64, String>>,
    last_reported: &Mutex<HashMap<i64, String>>,
    width: Option<u32>,
) {
    let port = settings.webapi_port.clamp(1, 65535) as u16;
    if !update_status(app, api, device, port, uid_cache, last_reported).await {
        return;
    }

    let Some(key) = key else {
        emit_status(app, device.device_id, "error", "未配置 AuthKeys 私钥");
        return;
    };

    // 复用 connection-uid；缺失时重新认证
    let cached = uid_cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&device.device_id)
        .cloned();
    let uid = match cached {
        Some(u) => u,
        None => match api.authenticate(&device.ip_address, port, key).await {
            Ok(u) => {
                uid_cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(device.device_id, u.clone());
                u
            }
            Err(e) => {
                emit_status(app, device.device_id, "error", &format!("认证失败: {e}"));
                create_alert(
                    app,
                    device.device_id,
                    "connect_failed",
                    &format!("认证失败: {e}"),
                );
                return;
            }
        },
    };

    let quality = settings.frame_quality.clamp(1, 100) as u32;

    match grab_frame(api, &device.ip_address, port, &uid, quality, width).await {
        Ok(bytes) => {
            let ts = Utc::now().timestamp_millis();
            let data_url = format!(
                "data:image/jpeg;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&bytes)
            );
            let _ = app.emit(
                "veyon://frame",
                serde_json::json!({ "deviceId": device.device_id, "dataUrl": data_url, "ts": ts }),
            );
        }
        Err(e) => {
            if e.status() == Some(401) {
                uid_cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&device.device_id);
            }
            emit_status(
                app,
                device.device_id,
                "error",
                &format!("画面获取失败: {e}"),
            );
            create_alert(
                app,
                device.device_id,
                "frame_failed",
                &format!("画面获取失败: {e}"),
            );
        }
    }
}

/// 状态探测：写入在线状态、按状态变化告警；返回是否在线
async fn update_status(
    app: &AppHandle,
    api: &WebApi,
    device: &Device,
    port: u16,
    uid_cache: &Mutex<HashMap<i64, String>>,
    last_reported: &Mutex<HashMap<i64, String>>,
) -> bool {
    let result =
        tokio::time::timeout(STATUS_TIMEOUT, api.host_state(&device.ip_address, port)).await;
    let (status, detail) = match result {
        Err(_) => (
            "error",
            format!("主机状态检测超时（{}s）", STATUS_TIMEOUT.as_secs()),
        ),
        Ok(Ok(HostState::Online)) => ("online", String::new()),
        Ok(Ok(HostState::Down)) => ("offline", "主机状态为 down".to_string()),
        Ok(Ok(HostState::Unreachable)) => ("error", "Veyon 服务不可达".to_string()),
        Ok(Err(e)) => ("error", format!("主机状态检测失败: {e}")),
    };

    emit_status(app, device.device_id, status, &detail);

    let changed = {
        let mut map = last_reported.lock().unwrap_or_else(|e| e.into_inner());
        map.insert(device.device_id, status.to_string()).as_deref() != Some(status)
    };
    if changed {
        if status == "online" {
            set_online(app, device.device_id, true);
        } else {
            set_online(app, device.device_id, false);
            let alert_type = if status == "offline" {
                "offline"
            } else {
                "connect_failed"
            };
            create_alert(app, device.device_id, alert_type, &detail);
        }
    }

    if status != "online" {
        // 设备离线时释放已建立的 Veyon 连接
        let uid = uid_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&device.device_id);
        if let Some(uid) = uid {
            api.disconnect(&device.ip_address, port, &uid).await;
        }
        return false;
    }

    true
}

/// 抓取一帧桌面画面。Veyon 认证成功后需要短暂时间初始化帧缓冲，
/// 期间会返回 503（Framebuffer not yet available），短暂重试避免误报告警。
async fn grab_frame(
    api: &WebApi,
    ip: &str,
    port: u16,
    uid: &str,
    quality: u32,
    width: Option<u32>,
) -> Result<Vec<u8>, WebApiError> {
    let mut retries_left = 2;
    loop {
        match api.framebuffer(ip, port, uid, quality, width).await {
            Ok(bytes) => return Ok(bytes),
            Err(e) if e.status() == Some(503) && retries_left > 0 => {
                retries_left -= 1;
                tokio::time::sleep(Duration::from_millis(600)).await;
            }
            Err(e) => return Err(e),
        }
    }
}

fn emit_status(app: &AppHandle, device_id: i64, status: &str, detail: &str) {
    let _ = app.emit(
        "veyon://status",
        serde_json::json!({ "deviceId": device_id, "status": status, "detail": detail }),
    );
}

fn snapshot(app: &AppHandle) -> Result<(Settings, Vec<Device>), AppError> {
    let db = app.state::<Db>();
    let conn =
        db.0.lock()
            .map_err(|_| AppError::Db("数据库锁失败".into()))?;
    let settings = repository::get_settings(&conn)?;
    let devices = repository::list_devices(&conn)?;
    Ok((settings, devices))
}

fn set_online(app: &AppHandle, device_id: i64, online: bool) {
    let db = app.state::<Db>();
    let Ok(conn) = db.0.lock() else {
        return;
    };
    let now = if online {
        Some(Utc::now().to_rfc3339())
    } else {
        None
    };
    let status = if online { "online" } else { "offline" };
    let _ = conn.execute(
        "UPDATE devices SET status=?1, last_seen=COALESCE(?2, last_seen) WHERE device_id=?3",
        params![status, now, device_id],
    );
}

fn create_alert(app: &AppHandle, device_id: i64, alert_type: &str, message: &str) {
    let db = app.state::<Db>();
    let Ok(conn) = db.0.lock() else {
        return;
    };
    let _ = repository::create_alert(&conn, Some(device_id), alert_type, message);
}
