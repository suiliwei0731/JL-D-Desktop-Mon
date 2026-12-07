// 未登录仅开放发现、登录与首次改密；账号操作由管理机再次校验会话。
use livemon_protocol::{
    AdminAccount, AuthClientConfig, AuthLoginResult, AuthSessionInfo, ChangeInitialPasswordInput,
    InitialAdminAccount, LoginInput, ManagerInfo,
};
use tauri::{AppHandle, State};

use crate::auth::{client, discovery, AuthState};
use crate::db::{auth_repository, Db};
use crate::error::AppError;
use crate::models::ApiResult;

#[tauri::command]
pub fn auth_client_config_get(db: State<'_, Db>) -> ApiResult<AuthClientConfig> {
    match db.0.lock() {
        Ok(conn) => match auth_repository::client_config(&conn) {
            Ok(config) => ApiResult::ok(config),
            Err(error) => error.into_result(),
        },
        Err(_) => ApiResult::err("DB_ERROR", "数据库锁失败"),
    }
}

#[tauri::command]
pub fn auth_client_config_set(
    db: State<'_, Db>,
    config: AuthClientConfig,
) -> ApiResult<AuthClientConfig> {
    let result: Result<_, AppError> = (|| {
        let server_addr = config
            .server_addr
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| discovery::validate_server_addr(value).map(|addr| addr.to_string()))
            .transpose()?;
        let conn =
            db.0.lock()
                .map_err(|_| AppError::Db("数据库锁失败".into()))?;
        // server_id 只能由真实发现/登录响应写入，防止前端伪造固定身份。
        let current = auth_repository::client_config(&conn)?;
        let next = AuthClientConfig {
            server_id: current.server_id,
            server_addr,
        };
        auth_repository::save_client_config(&conn, &next)?;
        Ok(next)
    })();
    match result {
        Ok(config) => ApiResult::ok(config),
        Err(error) => error.into_result(),
    }
}

#[tauri::command(async)]
pub fn auth_discover(db: State<'_, Db>) -> ApiResult<ManagerInfo> {
    let result: Result<_, AppError> = (|| {
        let config = {
            let conn =
                db.0.lock()
                    .map_err(|_| AppError::Db("数据库锁失败".into()))?;
            auth_repository::client_config(&conn)?
        };
        let info = discovery::discover(&config)?;
        save_manager(&db, &info)?;
        Ok(info)
    })();
    match result {
        Ok(info) => ApiResult::ok(info),
        Err(error) => error.into_result(),
    }
}

#[tauri::command(async)]
pub fn auth_login(
    app: AppHandle,
    db: State<'_, Db>,
    auth: State<'_, AuthState>,
    input: LoginInput,
) -> ApiResult<AuthLoginResult> {
    let result: Result<_, AppError> = (|| {
        let config = load_config(&db)?;
        let manager = discovery::resolve(&config)?;
        let (mut result, issued) = client::login(&manager, auth.console_id(), &input)?;
        // 即使需要先改密，也立即固定管理机身份，避免改密请求漂移到另一套服务。
        save_manager(&db, &manager)?;
        if let Some(issued) = issued {
            let info = auth.establish(&app, issued)?;
            result.session = Some(info);
        }
        Ok(result)
    })();
    match result {
        Ok(result) => ApiResult::ok(result),
        Err(error) => error.into_result(),
    }
}

#[tauri::command(async)]
pub fn auth_change_initial_password(
    app: AppHandle,
    db: State<'_, Db>,
    auth: State<'_, AuthState>,
    input: ChangeInitialPasswordInput,
) -> ApiResult<AuthSessionInfo> {
    let result: Result<_, AppError> = (|| {
        let config = load_config(&db)?;
        let manager = discovery::resolve(&config)?;
        let issued = client::change_initial_password(&manager, auth.console_id(), &input)?;
        save_manager(&db, &manager)?;
        auth.establish(&app, issued)
    })();
    match result {
        Ok(info) => ApiResult::ok(info),
        Err(error) => error.into_result(),
    }
}

#[tauri::command]
pub fn auth_session_get(auth: State<'_, AuthState>) -> ApiResult<Option<AuthSessionInfo>> {
    ApiResult::ok(auth.session_info())
}

#[tauri::command(async)]
pub fn auth_logout(app: AppHandle, auth: State<'_, AuthState>) -> ApiResult<bool> {
    auth.logout(&app);
    ApiResult::ok(true)
}

#[tauri::command(async)]
pub fn auth_accounts_list(auth: State<'_, AuthState>) -> ApiResult<Vec<AdminAccount>> {
    match with_session(&auth, |addr, session| {
        client::list_accounts(addr, &session.info.username, &session.token)
    }) {
        Ok(accounts) => ApiResult::ok(accounts),
        Err(error) => error.into_result(),
    }
}

#[tauri::command(async)]
pub fn auth_account_reset_password(
    auth: State<'_, AuthState>,
    target_username: String,
) -> ApiResult<InitialAdminAccount> {
    match with_session(&auth, |addr, session| {
        client::reset_password(
            addr,
            &session.info.username,
            &session.token,
            &target_username,
        )
    }) {
        Ok(account) => ApiResult::ok(account),
        Err(error) => error.into_result(),
    }
}

#[tauri::command(async)]
pub fn auth_account_set_enabled(
    auth: State<'_, AuthState>,
    target_username: String,
    enabled: bool,
) -> ApiResult<AdminAccount> {
    match with_session(&auth, |addr, session| {
        client::set_account_enabled(
            addr,
            &session.info.username,
            &session.token,
            &target_username,
            enabled,
        )
    }) {
        Ok(account) => ApiResult::ok(account),
        Err(error) => error.into_result(),
    }
}

fn with_session<T>(
    auth: &AuthState,
    operation: impl FnOnce(SocketAddr, crate::auth::ClientSession) -> Result<T, AppError>,
) -> Result<T, AppError> {
    let session = auth.require()?;
    let addr = session.addr()?;
    operation(addr, session)
}

fn load_config(db: &Db) -> Result<AuthClientConfig, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::Db("数据库锁失败".into()))?;
    auth_repository::client_config(&conn)
}

fn save_manager(db: &Db, manager: &ManagerInfo) -> Result<(), AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::Db("数据库锁失败".into()))?;
    auth_repository::save_client_config(
        &conn,
        &AuthClientConfig {
            server_id: Some(manager.server_id.clone()),
            server_addr: Some(manager.tcp_addr.to_string()),
        },
    )
}

use std::net::SocketAddr;
