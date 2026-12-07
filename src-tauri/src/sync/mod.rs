// 控制台同步状态机：登录世代隔离、互斥追赶、10 秒后台轮询和写入后刷新。
pub mod agent;
mod cache;
mod client;

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use chrono::Utc;
use livemon_protocol::{Action, SyncBatch, WriteResult};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::auth::{AuthState, ClientSession};
use crate::db::{auth_repository::random_nonce, repository, Db};
use crate::error::AppError;
use crate::models::{Device, Group};

const SYNC_INTERVAL: Duration = Duration::from_secs(10);
const SYNC_BATCH_LIMIT: usize = 200;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SyncStatus {
    pub server_version: i64,
    pub last_sync_version: i64,
    pub last_sync_at: Option<String>,
    pub last_error: Option<String>,
    pub running: bool,
}

impl Default for SyncStatus {
    fn default() -> Self {
        Self {
            server_version: -1,
            last_sync_version: -1,
            last_sync_at: None,
            last_error: None,
            running: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ImportResult {
    pub imported_count: usize,
    pub skipped_count: usize,
    pub server_version: i64,
}

struct SyncInner {
    worker_generation: Mutex<Option<u64>>,
    sync_lock: Mutex<()>,
    status: Mutex<SyncStatus>,
}

#[derive(Clone)]
pub struct SyncState {
    inner: Arc<SyncInner>,
}

impl SyncState {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(SyncInner {
                worker_generation: Mutex::new(None),
                sync_lock: Mutex::new(()),
                status: Mutex::new(SyncStatus::default()),
            }),
        }
    }

    pub fn status(&self) -> SyncStatus {
        self.inner
            .status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn start(&self, app: AppHandle, generation: u64) -> Result<(), AppError> {
        let auth = app.state::<AuthState>();
        let session = auth
            .current_session(generation)
            .ok_or_else(|| AppError::auth("AUTH_REQUIRED", "登录会话已失效"))?;
        let last_sync_version = {
            let db = app.state::<Db>();
            let conn =
                db.0.lock()
                    .map_err(|_| AppError::Db("数据库锁失败".into()))?;
            match cache::position(&conn, &session.info.server_id)? {
                cache::CachePosition::Since(version) => version,
                cache::CachePosition::SnapshotRequired => -1,
            }
        };
        {
            let mut worker = self.lock_worker()?;
            if *worker == Some(generation) {
                return Ok(());
            }
            *worker = Some(generation);
        }
        {
            let mut status = self.lock_status();
            *status = SyncStatus {
                server_version: last_sync_version,
                last_sync_version,
                running: true,
                ..SyncStatus::default()
            };
        }
        let state = self.clone();
        if let Err(error) = thread::Builder::new()
            .name("livemon-device-sync".into())
            .spawn(move || state.background_loop(app, generation))
        {
            self.finish_worker(generation);
            return Err(AppError::Io(format!("创建同步线程失败: {error}")));
        }
        Ok(())
    }

    pub fn stop(&self) {
        if let Ok(mut worker) = self.inner.worker_generation.lock() {
            worker.take();
        }
        self.lock_status().running = false;
    }

    pub fn sync_now(&self, app: &AppHandle, auth: &AuthState) -> Result<SyncStatus, AppError> {
        let (generation, session) = auth.require_with_generation()?;
        if let Err(error) = self.catch_up(app, auth, generation, &session) {
            self.record_error(generation, &error);
            return Err(error);
        }
        Ok(self.status())
    }

    /// 写入成功后即使追赶失败也返回已提交结果，错误只记录在同步状态中。
    pub fn submit(
        &self,
        app: &AppHandle,
        auth: &AuthState,
        build_action: impl FnOnce(&ClientSession, String) -> Action,
    ) -> Result<WriteResult, AppError> {
        let (generation, session) = auth.require_with_generation()?;
        let addr = session.addr()?;
        let action = build_action(&session, random_nonce());
        let result = client::write(addr, action)?;
        self.record_server_version(generation, result.server_version);
        if let Err(error) = self.catch_up(app, auth, generation, &session) {
            self.record_error(generation, &error);
        }
        Ok(result)
    }

    fn background_loop(&self, app: AppHandle, generation: u64) {
        loop {
            if !self.is_active(generation) {
                break;
            }
            let auth = app.state::<AuthState>();
            let Some(session) = auth.current_session(generation) else {
                break;
            };
            if let Err(error) = self.catch_up(&app, &auth, generation, &session) {
                self.record_error(generation, &error);
            }
            if !self.is_active(generation) {
                break;
            }
            thread::sleep(SYNC_INTERVAL);
        }
        self.finish_worker(generation);
    }

    fn catch_up(
        &self,
        app: &AppHandle,
        auth: &AuthState,
        generation: u64,
        session: &ClientSession,
    ) -> Result<(), AppError> {
        let _guard = self
            .inner
            .sync_lock
            .lock()
            .map_err(|_| AppError::auth("SYNC_ERROR", "同步锁不可用"))?;
        let addr = session.addr()?;
        let mut snapshot_recovered = false;

        loop {
            let Some(position) = self.read_position(app, auth, generation, session)? else {
                return Ok(());
            };
            let since_version = match position {
                cache::CachePosition::SnapshotRequired => {
                    if self
                        .fetch_and_apply_snapshot(app, auth, generation, session, addr)?
                        .is_none()
                    {
                        return Ok(());
                    }
                    continue;
                }
                cache::CachePosition::Since(version) => version,
            };

            let batch = match client::since(addr, session, since_version, SYNC_BATCH_LIMIT) {
                Ok(batch) => batch,
                Err(error) if error.code() == "SNAPSHOT_REQUIRED" && !snapshot_recovered => {
                    snapshot_recovered = true;
                    if self
                        .fetch_and_apply_snapshot(app, auth, generation, session, addr)?
                        .is_none()
                    {
                        return Ok(());
                    }
                    continue;
                }
                Err(error) => return Err(error),
            };
            let server_version = batch.server_version;
            let has_more = batch.has_more;
            let Some(applied) =
                self.apply_batch(app, auth, generation, session, since_version, &batch)?
            else {
                return Ok(());
            };
            match applied {
                None => {
                    self.record_success(generation, server_version, since_version);
                    return Ok(());
                }
                Some(applied) => {
                    self.record_success(generation, server_version, applied.target_version);
                    if applied.changed {
                        self.emit_changed(app, generation);
                    }
                    if !has_more {
                        return Ok(());
                    }
                }
            }
        }
    }

    fn read_position(
        &self,
        app: &AppHandle,
        auth: &AuthState,
        generation: u64,
        session: &ClientSession,
    ) -> Result<Option<cache::CachePosition>, AppError> {
        let result = auth.run_if_current(generation, &session.token, || {
            let db = app.state::<Db>();
            let conn =
                db.0.lock()
                    .map_err(|_| AppError::Db("数据库锁失败".into()))?;
            cache::position(&conn, &session.info.server_id)
        });
        match result {
            Some(result) => result.map(Some),
            None => Ok(None),
        }
    }

    fn fetch_and_apply_snapshot(
        &self,
        app: &AppHandle,
        auth: &AuthState,
        generation: u64,
        session: &ClientSession,
        addr: std::net::SocketAddr,
    ) -> Result<Option<i64>, AppError> {
        let snapshot = client::snapshot(addr, session)?;
        let result = auth.run_if_current(generation, &session.token, || {
            let db = app.state::<Db>();
            let mut conn =
                db.0.lock()
                    .map_err(|_| AppError::Db("数据库锁失败".into()))?;
            cache::apply_snapshot(&mut conn, &session.info.server_id, &snapshot)
        });
        let Some(result) = result else {
            return Ok(None);
        };
        let version = result?;
        self.record_success(generation, version, version);
        self.emit_changed(app, generation);
        Ok(Some(version))
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_batch(
        &self,
        app: &AppHandle,
        auth: &AuthState,
        generation: u64,
        session: &ClientSession,
        since_version: i64,
        batch: &SyncBatch,
    ) -> Result<Option<Option<cache::AppliedBatch>>, AppError> {
        let result = auth.run_if_current(generation, &session.token, || {
            let db = app.state::<Db>();
            let mut conn =
                db.0.lock()
                    .map_err(|_| AppError::Db("数据库锁失败".into()))?;
            cache::apply_batch(&mut conn, &session.info.server_id, since_version, batch)
        });
        match result {
            Some(result) => result.map(Some),
            None => Ok(None),
        }
    }

    fn record_success(&self, generation: u64, server_version: i64, synced_version: i64) {
        if !self.is_active(generation) {
            return;
        }
        let mut status = self.lock_status();
        status.server_version = status.server_version.max(server_version);
        status.last_sync_version = synced_version;
        status.last_sync_at = Some(Utc::now().to_rfc3339());
        status.last_error = None;
    }

    fn record_server_version(&self, generation: u64, server_version: i64) {
        if self.is_active(generation) {
            let mut status = self.lock_status();
            status.server_version = status.server_version.max(server_version);
        }
    }

    fn record_error(&self, generation: u64, error: &AppError) {
        if self.is_active(generation) {
            self.lock_status().last_error = Some(error.to_string());
        }
    }

    fn emit_changed(&self, app: &AppHandle, generation: u64) {
        if self.is_active(generation) {
            let _ = app.emit("sync://changed", self.status());
        }
    }

    fn is_active(&self, generation: u64) -> bool {
        self.inner
            .worker_generation
            .lock()
            .map(|worker| *worker == Some(generation))
            .unwrap_or(false)
    }

    fn finish_worker(&self, generation: u64) {
        if let Ok(mut worker) = self.inner.worker_generation.lock() {
            if *worker == Some(generation) {
                worker.take();
                self.lock_status().running = false;
            }
        }
    }

    fn lock_worker(&self) -> Result<std::sync::MutexGuard<'_, Option<u64>>, AppError> {
        self.inner
            .worker_generation
            .lock()
            .map_err(|_| AppError::auth("SYNC_ERROR", "同步线程状态不可用"))
    }

    fn lock_status(&self) -> std::sync::MutexGuard<'_, SyncStatus> {
        self.inner
            .status
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// 优先采用本次审计中的完整实体；缓存不可用时仍能返回明确的已提交结果。
pub fn written_device(
    db: &Db,
    result: &WriteResult,
    id_hint: Option<i64>,
) -> Result<Device, AppError> {
    let record = result.operation.as_ref().and_then(|operation| {
        operation
            .changes
            .upsert_devices
            .iter()
            .find(|device| Some(device.device_id) == id_hint)
            .or_else(|| operation.changes.upsert_devices.last())
            .cloned()
    });
    if let Some(record) = record {
        let id = record.device_id;
        let mut device = Device::from(record);
        if let Ok(conn) = db.0.lock() {
            if let Ok(cached) = repository::get_device(&conn, id) {
                device.status = cached.status;
                device.last_seen = cached.last_seen;
            }
        }
        return Ok(device);
    }
    if let Some(id) = id_hint {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::Db("数据库锁失败".into()))?;
        return repository::get_device(&conn, id);
    }
    Err(write_committed_without_entity(result, "设备"))
}

pub fn written_group(
    db: &Db,
    result: &WriteResult,
    id_hint: Option<i64>,
) -> Result<Group, AppError> {
    let record = result.operation.as_ref().and_then(|operation| {
        operation
            .changes
            .upsert_groups
            .iter()
            .find(|group| Some(group.group_id) == id_hint)
            .or_else(|| operation.changes.upsert_groups.last())
            .cloned()
    });
    if let Some(record) = record {
        return Ok(Group::from(record));
    }
    if let Some(id) = id_hint {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::Db("数据库锁失败".into()))?;
        return repository::get_group(&conn, id);
    }
    Err(write_committed_without_entity(result, "分组"))
}

fn write_committed_without_entity(result: &WriteResult, entity: &str) -> AppError {
    AppError::auth(
        "WRITE_COMMITTED",
        format!(
            "写入已在管理机版本 {} 提交，但响应缺少{entity}详情，请执行同步刷新",
            result.server_version
        ),
    )
}
