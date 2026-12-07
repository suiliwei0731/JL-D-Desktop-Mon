// Tauri command 层：参数接收、会话门禁与仓库/适配层调用。
pub mod auth;

use livemon_protocol::Action;
use tauri::{AppHandle, State};

use crate::auth::AuthState;
use crate::db::{repository, Db};
use crate::error::wrap;
use crate::media;
use crate::models::{
    Alert, ApiResult, Device, DeviceInput, Group, GroupInput, Settings, VeyonStatus,
};
use crate::sync::{self, agent, ImportResult, SyncState, SyncStatus};
use crate::veyon::{
    detect, poller,
    poller::PollControl,
    secret,
    stream::{StreamInfo, StreamState, StreamStatus},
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

macro_rules! require_auth {
    ($auth:expr) => {
        if let Err(error) = $auth.require() {
            return error.into_result();
        }
    };
}

// ---------- 设备（写入只转发管理机） ----------

#[tauri::command]
pub fn device_list(db: State<'_, Db>, auth: State<'_, AuthState>) -> ApiResult<Vec<Device>> {
    require_auth!(auth);
    let conn = lock_conn!(db);
    wrap(repository::list_devices(&conn))
}

#[tauri::command(async)]
pub fn device_create(
    app: AppHandle,
    db: State<'_, Db>,
    auth: State<'_, AuthState>,
    sync: State<'_, SyncState>,
    input: DeviceInput,
) -> ApiResult<Device> {
    require_auth!(auth);
    let input = protocol_device_input(input);
    let result = sync.submit(&app, &auth, move |session, operation_id| {
        Action::DeviceCreate {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id,
            input,
        }
    });
    wrap(result.and_then(|result| sync::written_device(&db, &result, None)))
}

#[tauri::command(async)]
pub fn device_update(
    app: AppHandle,
    db: State<'_, Db>,
    auth: State<'_, AuthState>,
    sync: State<'_, SyncState>,
    id: i64,
    input: DeviceInput,
) -> ApiResult<Device> {
    require_auth!(auth);
    let expected_version = {
        let conn = lock_conn!(db);
        match repository::get_device(&conn, id) {
            Ok(device) => device.entity_version,
            Err(error) => return error.into_result(),
        }
    };
    let input = protocol_device_input(input);
    let result = sync.submit(&app, &auth, move |session, operation_id| {
        Action::DeviceUpdate {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id,
            device_id: id,
            expected_version,
            input,
        }
    });
    wrap(result.and_then(|result| sync::written_device(&db, &result, Some(id))))
}

#[tauri::command(async)]
pub fn device_delete(
    app: AppHandle,
    db: State<'_, Db>,
    auth: State<'_, AuthState>,
    sync: State<'_, SyncState>,
    id: i64,
) -> ApiResult<bool> {
    require_auth!(auth);
    let expected_version = {
        let conn = lock_conn!(db);
        match repository::get_device(&conn, id) {
            Ok(device) => device.entity_version,
            Err(error) => return error.into_result(),
        }
    };
    let result = sync.submit(&app, &auth, move |session, operation_id| {
        Action::DeviceDelete {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id,
            device_id: id,
            expected_version,
        }
    });
    wrap(result.map(|_| true))
}

// ---------- 分组 ----------

#[tauri::command]
pub fn group_list(db: State<'_, Db>, auth: State<'_, AuthState>) -> ApiResult<Vec<Group>> {
    require_auth!(auth);
    let conn = lock_conn!(db);
    wrap(repository::list_groups(&conn))
}

#[tauri::command(async)]
pub fn group_create(
    app: AppHandle,
    db: State<'_, Db>,
    auth: State<'_, AuthState>,
    sync: State<'_, SyncState>,
    input: GroupInput,
) -> ApiResult<Group> {
    require_auth!(auth);
    let input = protocol_group_input(input);
    let result = sync.submit(&app, &auth, move |session, operation_id| {
        Action::GroupCreate {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id,
            input,
        }
    });
    wrap(result.and_then(|result| sync::written_group(&db, &result, None)))
}

#[tauri::command(async)]
pub fn group_update(
    app: AppHandle,
    db: State<'_, Db>,
    auth: State<'_, AuthState>,
    sync: State<'_, SyncState>,
    id: i64,
    input: GroupInput,
) -> ApiResult<Group> {
    require_auth!(auth);
    let expected_version = {
        let conn = lock_conn!(db);
        match repository::get_group(&conn, id) {
            Ok(group) => group.entity_version,
            Err(error) => return error.into_result(),
        }
    };
    let input = protocol_group_input(input);
    let result = sync.submit(&app, &auth, move |session, operation_id| {
        Action::GroupUpdate {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id,
            group_id: id,
            expected_version,
            input,
        }
    });
    wrap(result.and_then(|result| sync::written_group(&db, &result, Some(id))))
}

#[tauri::command(async)]
pub fn group_delete(
    app: AppHandle,
    db: State<'_, Db>,
    auth: State<'_, AuthState>,
    sync: State<'_, SyncState>,
    id: i64,
) -> ApiResult<bool> {
    require_auth!(auth);
    let expected_version = {
        let conn = lock_conn!(db);
        match repository::get_group(&conn, id) {
            Ok(group) => group.entity_version,
            Err(error) => return error.into_result(),
        }
    };
    let result = sync.submit(&app, &auth, move |session, operation_id| {
        Action::GroupDelete {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id,
            group_id: id,
            expected_version,
        }
    });
    wrap(result.map(|_| true))
}

#[tauri::command(async)]
pub fn group_move_device(
    app: AppHandle,
    db: State<'_, Db>,
    auth: State<'_, AuthState>,
    sync: State<'_, SyncState>,
    device_id: i64,
    group_id: Option<i64>,
) -> ApiResult<bool> {
    require_auth!(auth);
    let expected_version = {
        let conn = lock_conn!(db);
        match repository::get_device(&conn, device_id) {
            Ok(device) => device.entity_version,
            Err(error) => return error.into_result(),
        }
    };
    let result = sync.submit(&app, &auth, move |session, operation_id| {
        Action::DeviceMove {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id,
            device_id,
            expected_version,
            group_id,
        }
    });
    wrap(result.map(|_| true))
}

// ---------- 同步与 Agent 导入 ----------

#[tauri::command]
pub fn sync_status_get(
    auth: State<'_, AuthState>,
    sync: State<'_, SyncState>,
) -> ApiResult<SyncStatus> {
    require_auth!(auth);
    ApiResult::ok(sync.status())
}

#[tauri::command(async)]
pub fn sync_now(
    app: AppHandle,
    auth: State<'_, AuthState>,
    sync: State<'_, SyncState>,
) -> ApiResult<SyncStatus> {
    require_auth!(auth);
    wrap(sync.sync_now(&app, &auth))
}

#[tauri::command(async)]
pub fn device_import_agent(
    app: AppHandle,
    auth: State<'_, AuthState>,
    sync: State<'_, SyncState>,
    path: String,
) -> ApiResult<ImportResult> {
    require_auth!(auth);
    let input = match agent::read_agent_file(&path) {
        Ok(input) => input,
        Err(error) => return error.into_result(),
    };
    let result = sync.submit(&app, &auth, move |session, operation_id| {
        Action::AgentImport {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id,
            devices: vec![input],
        }
    });
    wrap(result.map(|result| ImportResult {
        imported_count: result.imported_count,
        skipped_count: result.skipped_count,
        server_version: result.server_version,
    }))
}

fn protocol_device_input(input: DeviceInput) -> livemon_protocol::DeviceInput {
    livemon_protocol::DeviceInput {
        device_name: input.device_name,
        hostname: input.hostname,
        ip_address: input.ip_address,
        group_id: input.group_id,
        remark: input.remark,
    }
}

fn protocol_group_input(input: GroupInput) -> livemon_protocol::GroupInput {
    livemon_protocol::GroupInput {
        name: input.name,
        remark: input.remark,
    }
}

// ---------- 本机配置与异常 ----------

#[tauri::command]
pub fn settings_get(db: State<'_, Db>, auth: State<'_, AuthState>) -> ApiResult<Settings> {
    require_auth!(auth);
    let conn = lock_conn!(db);
    wrap(repository::get_settings(&conn))
}

#[tauri::command]
pub fn settings_set(
    db: State<'_, Db>,
    auth: State<'_, AuthState>,
    settings: Settings,
) -> ApiResult<Settings> {
    require_auth!(auth);
    let conn = lock_conn!(db);
    wrap(repository::set_settings(&conn, &settings))
}

#[tauri::command]
pub fn alert_list(db: State<'_, Db>, auth: State<'_, AuthState>) -> ApiResult<Vec<Alert>> {
    require_auth!(auth);
    let conn = lock_conn!(db);
    wrap(repository::list_alerts(&conn))
}

// ---------- Veyon ----------

fn veyon_path(db: &Db) -> Result<String, ApiResult<bool>> {
    match db.0.lock() {
        Ok(conn) => Ok(repository::get_settings(&conn)
            .map(|settings| settings.veyon_path)
            .unwrap_or_default()),
        Err(_) => Err(ApiResult::err("DB_ERROR", "数据库锁失败")),
    }
}

#[tauri::command]
pub fn veyon_detect(db: State<'_, Db>, auth: State<'_, AuthState>) -> ApiResult<VeyonStatus> {
    require_auth!(auth);
    match veyon_path(&db) {
        Ok(path) => ApiResult::ok(detect::detect(&path)),
        Err(_) => ApiResult::err("DB_ERROR", "数据库锁失败"),
    }
}

#[tauri::command]
pub fn veyon_authkey_status(app: AppHandle, auth: State<'_, AuthState>) -> ApiResult<bool> {
    require_auth!(auth);
    ApiResult::ok(secret::exists(&app))
}

#[tauri::command]
pub fn veyon_set_authkey(
    app: AppHandle,
    auth: State<'_, AuthState>,
    keyname: String,
    private_key_pem: String,
) -> ApiResult<bool> {
    require_auth!(auth);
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
pub fn veyon_clear_authkey(app: AppHandle, auth: State<'_, AuthState>) -> ApiResult<bool> {
    require_auth!(auth);
    wrap(secret::clear(&app).map(|_| true))
}

/// 建立推流并暂停总览抓帧；失败时保持总览轮询不变。
#[tauri::command(async)]
pub fn veyon_stream_start(
    app: AppHandle,
    db: State<'_, Db>,
    ctl: State<'_, PollControl>,
    stream: State<'_, StreamState>,
    auth: State<'_, AuthState>,
    device_id: i64,
) -> ApiResult<StreamInfo> {
    require_auth!(auth);
    let device = {
        let conn = lock_conn!(db);
        match repository::get_device(&conn, device_id) {
            Ok(device) => device,
            Err(error) => return error.into_result(),
        }
    };
    let key = match secret::load(&app) {
        Ok(Some(key)) => key,
        Ok(None) => return ApiResult::err("CRYPTO_ERROR", "未配置 AuthKeys 私钥"),
        Err(error) => return error.into_result(),
    };
    match stream.start(&device.ip_address, &key.keyname, &key.private_key_pem) {
        Ok(info) => {
            ctl.set_paused(true);
            ApiResult::ok(info)
        }
        Err(error) => {
            ctl.set_paused(false);
            error.into_result()
        }
    }
}

#[tauri::command(async)]
pub fn veyon_stream_stop(
    ctl: State<'_, PollControl>,
    stream: State<'_, StreamState>,
    auth: State<'_, AuthState>,
) -> ApiResult<bool> {
    require_auth!(auth);
    stream.stop();
    ctl.set_paused(false);
    ApiResult::ok(true)
}

/// 未登录时返回空二进制，不泄露任何已缓存推流内容。
#[tauri::command(async)]
pub fn veyon_stream_poll(
    stream: State<'_, StreamState>,
    auth: State<'_, AuthState>,
) -> tauri::ipc::Response {
    if auth.require().is_err() {
        return tauri::ipc::Response::new(Vec::new());
    }
    tauri::ipc::Response::new(stream.take_frame())
}

#[tauri::command]
pub fn veyon_stream_status(
    stream: State<'_, StreamState>,
    auth: State<'_, AuthState>,
) -> ApiResult<StreamStatus> {
    require_auth!(auth);
    ApiResult::ok(stream.status())
}

// ---------- 媒体保存（截图 / 录屏 → 桌面） ----------

#[tauri::command]
pub fn media_save_png(
    app: AppHandle,
    auth: State<'_, AuthState>,
    name: String,
    bytes: Vec<u8>,
) -> ApiResult<String> {
    require_auth!(auth);
    match media::save_png(&app, &name, &bytes) {
        Ok(path) => ApiResult::ok(path.to_string_lossy().to_string()),
        Err(error) => error.into_result(),
    }
}

#[tauri::command]
pub fn media_save_mp4(
    app: AppHandle,
    auth: State<'_, AuthState>,
    name: String,
    bytes: Vec<u8>,
) -> ApiResult<String> {
    require_auth!(auth);
    match media::save_mp4(&app, &name, &bytes) {
        Ok(path) => ApiResult::ok(path.to_string_lossy().to_string()),
        Err(error) => error.into_result(),
    }
}

#[tauri::command]
pub fn veyon_start_polling(
    app: AppHandle,
    ctl: State<'_, PollControl>,
    auth: State<'_, AuthState>,
) -> ApiResult<bool> {
    require_auth!(auth);
    poller::start(app, &ctl);
    ApiResult::ok(true)
}

#[tauri::command]
pub fn veyon_stop_polling(
    ctl: State<'_, PollControl>,
    auth: State<'_, AuthState>,
) -> ApiResult<bool> {
    require_auth!(auth);
    poller::stop(&ctl);
    ApiResult::ok(true)
}

#[tauri::command]
pub fn veyon_polling_status(
    ctl: State<'_, PollControl>,
    auth: State<'_, AuthState>,
) -> ApiResult<bool> {
    require_auth!(auth);
    ApiResult::ok(ctl.is_running())
}

#[tauri::command]
pub fn veyon_set_view(
    ctl: State<'_, PollControl>,
    auth: State<'_, AuthState>,
    device_ids: Vec<i64>,
    status_interval: i64,
) -> ApiResult<bool> {
    require_auth!(auth);
    ctl.set_view(device_ids, status_interval);
    ApiResult::ok(true)
}
