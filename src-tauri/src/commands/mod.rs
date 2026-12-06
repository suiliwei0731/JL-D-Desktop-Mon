// Tauri command 层：仅做参数接收 + 调仓库 + 统一返回，不含业务逻辑。
// 命令名采用 snake_case（前端 invoke 字符串需与之一致）。
use tauri::{AppHandle, State};

use crate::db::{repository, Db};
use crate::error::wrap;
use crate::models::{
    Alert, ApiResult, Device, DeviceInput, Group, GroupInput, Settings, TestConnectionResult,
    VeyonStatus,
};
use crate::veyon::{
    cli, detect, poller,
    poller::PollControl,
    secret,
    session::{self, SessionState, SessionStatus},
    VeyonAuthKey,
};

macro_rules! lock_conn {
    ($db:expr) => {
        match $db.0.lock() {
            Ok(c) => c,
            Err(_) => return ApiResult::err("DB_ERROR", "数据库锁失败"),
        }
    };
}

// ---------- 设备 ----------

#[tauri::command]
pub fn device_list(db: State<'_, Db>) -> ApiResult<Vec<Device>> {
    let conn = lock_conn!(db);
    wrap(repository::list_devices(&conn))
}

#[tauri::command]
pub fn device_create(db: State<'_, Db>, input: DeviceInput) -> ApiResult<Device> {
    let conn = lock_conn!(db);
    wrap(repository::create_device(&conn, &input))
}

#[tauri::command]
pub fn device_update(db: State<'_, Db>, id: i64, input: DeviceInput) -> ApiResult<Device> {
    let conn = lock_conn!(db);
    wrap(repository::update_device(&conn, id, &input))
}

#[tauri::command]
pub fn device_delete(db: State<'_, Db>, id: i64) -> ApiResult<bool> {
    let conn = lock_conn!(db);
    wrap(repository::delete_device(&conn, id))
}

#[tauri::command]
pub fn device_test_connection(_id: i64) -> ApiResult<TestConnectionResult> {
    // Task 8/9 接入真实 Veyon 检测前的占位
    ApiResult::err("NOT_IMPLEMENTED", "连接测试将在 Veyon 适配层接入后可用")
}

// ---------- 分组 ----------

#[tauri::command]
pub fn group_list(db: State<'_, Db>) -> ApiResult<Vec<Group>> {
    let conn = lock_conn!(db);
    wrap(repository::list_groups(&conn))
}

#[tauri::command]
pub fn group_create(db: State<'_, Db>, input: GroupInput) -> ApiResult<Group> {
    let conn = lock_conn!(db);
    wrap(repository::create_group(&conn, &input))
}

#[tauri::command]
pub fn group_delete(db: State<'_, Db>, id: i64) -> ApiResult<bool> {
    let conn = lock_conn!(db);
    wrap(repository::delete_group(&conn, id))
}

#[tauri::command]
pub fn group_move_device(
    db: State<'_, Db>,
    device_id: i64,
    group_id: Option<i64>,
) -> ApiResult<bool> {
    let conn = lock_conn!(db);
    wrap(repository::move_device(&conn, device_id, group_id))
}

// ---------- 配置 ----------

#[tauri::command]
pub fn settings_get(db: State<'_, Db>) -> ApiResult<Settings> {
    let conn = lock_conn!(db);
    wrap(repository::get_settings(&conn))
}

#[tauri::command]
pub fn settings_set(db: State<'_, Db>, settings: Settings) -> ApiResult<Settings> {
    let conn = lock_conn!(db);
    wrap(repository::set_settings(&conn, &settings))
}

// ---------- 异常 ----------

#[tauri::command]
pub fn alert_list(db: State<'_, Db>) -> ApiResult<Vec<Alert>> {
    let conn = lock_conn!(db);
    wrap(repository::list_alerts(&conn))
}

// ---------- Veyon ----------

/// 读取设置中的 Veyon 路径（短暂持锁，不做耗时操作）
fn veyon_path(db: &State<'_, Db>) -> Result<String, ApiResult<bool>> {
    match db.0.lock() {
        Ok(conn) => Ok(repository::get_settings(&conn)
            .map(|s| s.veyon_path)
            .unwrap_or_default()),
        Err(_) => Err(ApiResult::err("DB_ERROR", "数据库锁失败")),
    }
}

#[tauri::command]
pub fn veyon_detect(db: State<'_, Db>) -> ApiResult<VeyonStatus> {
    let explicit = match veyon_path(&db) {
        Ok(p) => p,
        Err(_) => return ApiResult::err("DB_ERROR", "数据库锁失败"),
    };
    ApiResult::ok(detect::detect(&explicit))
}

#[tauri::command]
pub fn veyon_authkey_status(app: AppHandle) -> ApiResult<bool> {
    ApiResult::ok(secret::exists(&app))
}

#[tauri::command]
pub fn veyon_set_authkey(
    app: AppHandle,
    keyname: String,
    private_key_pem: String,
) -> ApiResult<bool> {
    wrap(
        secret::save(
            &app,
            &VeyonAuthKey {
                keyname,
                private_key_pem,
            },
        )
        .map(|_| true),
    )
}

#[tauri::command]
pub fn veyon_clear_authkey(app: AppHandle) -> ApiResult<bool> {
    wrap(secret::clear(&app).map(|_| true))
}

// ---------- 单机监控（Veyon 原生窗口） ----------

#[tauri::command]
pub fn device_session_status(session: State<'_, SessionState>) -> ApiResult<SessionStatus> {
    ApiResult::ok(session.status())
}

/// 打开 Veyon 原生单机监控窗口（初始仅查看，窗口工具栏可切换为控制）。
/// 全局同一时间只允许一个窗口；窗口关闭后由后台线程自动解除锁定。
#[tauri::command]
pub fn device_open_session(
    app: AppHandle,
    db: State<'_, Db>,
    session: State<'_, SessionState>,
    device_id: i64,
) -> ApiResult<bool> {
    let path = match veyon_path(&db) {
        Ok(p) => p,
        Err(_) => return ApiResult::err("DB_ERROR", "数据库锁失败"),
    };
    let device = {
        let conn = lock_conn!(db);
        match repository::list_devices(&conn) {
            Ok(list) => list.into_iter().find(|d| d.device_id == device_id),
            Err(e) => return e.into_result(),
        }
    };
    let Some(device) = device else {
        return ApiResult::err("NOT_FOUND", "设备不存在");
    };
    if device.status != "online" {
        return ApiResult::err("DEVICE_OFFLINE", "设备当前离线，无法打开单机监控");
    }
    if let Err(e) = cli::validate_host(&device.ip_address) {
        return e.into_result();
    }
    let Some(exe) = cli::locate(&path) else {
        return ApiResult::err("VEYON_NOT_FOUND", "未找到 veyon-cli，请检查 Veyon 安装或设置路径");
    };
    if let Err(active) = session.begin(device_id) {
        let message = match active {
            Some(id) => format!("已有单机监控窗口打开（设备 ID {id}），请先关闭后再打开新的窗口"),
            None => "已有单机监控窗口打开，请先关闭后再打开新的窗口".to_string(),
        };
        return ApiResult::err("SESSION_ACTIVE", message);
    }
    // 私钥名用于 veyon-cli 直接定位 AuthKeys 私钥；读取失败时退回自动探测
    let keyname = match secret::load(&app) {
        Ok(Some(key)) => Some(key.keyname),
        _ => None,
    };
    match cli::spawn_view(&exe, &device.ip_address, keyname.as_deref()) {
        Ok(child) => {
            // 单机监控属敏感操作，写入审计记录；窗口内切换控制无法在此感知
            if let Ok(conn) = db.0.lock() {
                let _ = repository::create_alert(
                    &conn,
                    Some(device_id),
                    "remote_view",
                    &format!("打开单机监控: {} ({})", device.device_name, device.ip_address),
                );
            }
            session::watch_exit(app.clone(), child, device_id);
            session::emit_started(&app, device_id);
            ApiResult::ok(true)
        }
        Err(e) => {
            session.end(device_id);
            e.into_result()
        }
    }
}

#[tauri::command]
pub fn veyon_start_polling(app: AppHandle, ctl: State<'_, PollControl>) -> ApiResult<bool> {
    poller::start(app, &ctl);
    ApiResult::ok(true)
}

#[tauri::command]
pub fn veyon_stop_polling(ctl: State<'_, PollControl>) -> ApiResult<bool> {
    poller::stop(&ctl);
    ApiResult::ok(true)
}

#[tauri::command]
pub fn veyon_polling_status(ctl: State<'_, PollControl>) -> ApiResult<bool> {
    ApiResult::ok(ctl.is_running())
}

/// 前端上报当前页设备与状态轮询间隔：只有当前页设备抓画面，新页设备下一 tick 立即抓取。
/// status_interval 单位秒：总览 10，其他页面 30。
#[tauri::command]
pub fn veyon_set_view(
    ctl: State<'_, PollControl>,
    device_ids: Vec<i64>,
    status_interval: i64,
) -> ApiResult<bool> {
    ctl.set_view(device_ids, status_interval);
    ApiResult::ok(true)
}
