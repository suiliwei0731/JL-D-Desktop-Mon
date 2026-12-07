use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use chrono::Utc;
use livemon_protocol::{
    Action, AdminAccount, AuthSessionInfo, InitialAdminAccount, IssuedSession, Request, Response,
    ResponseBody, PROTOCOL_VERSION,
};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::credentials::{
    generate_initial_password, generate_session_token, hash_password, session_expiry,
    session_token_hash, validate_new_password, verify_password,
};
use crate::db;
use crate::error::{ManagerError, ManagerResult};
use crate::models::SyncOverview;
use crate::sync;

const ACCOUNT_COLUMNS: &str = "username, password_hash, must_change_password, enabled,
    session_token_hash, session_console_id, session_expires_at";

#[derive(Clone)]
pub(crate) struct AccountRecord {
    pub(crate) username: String,
    password_hash: String,
    must_change_password: bool,
    enabled: bool,
    session_token_hash: Option<String>,
    pub(crate) session_console_id: Option<String>,
    session_expires_at: Option<i64>,
}

pub struct AuthService {
    connection: Mutex<Connection>,
    server_id: String,
}

impl AuthService {
    pub fn initialize(path: &Path) -> ManagerResult<(Self, Vec<InitialAdminAccount>)> {
        let initialized = db::initialize(path)?;
        Ok((
            Self {
                connection: Mutex::new(initialized.connection),
                server_id: initialized.server_id,
            },
            initialized.initial_accounts,
        ))
    }

    pub fn server_id(&self) -> &str {
        &self.server_id
    }

    pub fn handle_request(&self, request: Request, server_addr: String) -> Response {
        if request.protocol_version != PROTOCOL_VERSION {
            return Response::error("INCOMPATIBLE_VERSION", "管理机协议版本不兼容");
        }
        let result = self.dispatch(request.action, server_addr);
        match result {
            Ok(body) => Response::new(body),
            Err(ManagerError::Protocol { code, message }) => Response::error(code, message),
            Err(_) => Response::error("INTERNAL_ERROR", "管理机处理请求失败"),
        }
    }

    fn dispatch(&self, action: Action, server_addr: String) -> ManagerResult<ResponseBody> {
        match action {
            Action::Login {
                username,
                password,
                console_id,
            } => self.login(&username, &password, &console_id, &server_addr),
            Action::ChangeInitialPassword {
                username,
                old_password,
                new_password,
                console_id,
            } => self.change_initial_password(
                &username,
                &old_password,
                &new_password,
                &console_id,
                &server_addr,
            ),
            Action::Heartbeat { username, token } => {
                self.heartbeat(&username, &token)?;
                Ok(ResponseBody::Heartbeat)
            }
            Action::Logout { username, token } => {
                self.logout(&username, &token)?;
                Ok(ResponseBody::LoggedOut)
            }
            Action::AccountsList { username, token } => {
                let accounts = self.accounts_for_operator(&username, &token)?;
                Ok(ResponseBody::Accounts { accounts })
            }
            Action::AccountResetPassword {
                username,
                token,
                target_username,
            } => {
                let account = self.reset_for_operator(&username, &token, &target_username)?;
                Ok(ResponseBody::InitialAccount { account })
            }
            Action::AccountSetEnabled {
                username,
                token,
                target_username,
                enabled,
            } => {
                let account =
                    self.set_enabled_for_operator(&username, &token, &target_username, enabled)?;
                Ok(ResponseBody::Account { account })
            }
            action => sync::dispatch(&self.connection, action),
        }
    }

    fn login(
        &self,
        username: &str,
        password: &str,
        console_id: &str,
        server_addr: &str,
    ) -> ManagerResult<ResponseBody> {
        validate_console_id(console_id)?;
        let connection = self.lock()?;
        let record = find_account(&connection, username)?
            .ok_or_else(|| ManagerError::protocol("INVALID_CREDENTIALS", "账号或密码错误"))?;
        ensure_enabled(&record)?;
        if !verify_password(password, &record.password_hash)? {
            return Err(ManagerError::protocol(
                "INVALID_CREDENTIALS",
                "账号或密码错误",
            ));
        }
        if record.must_change_password {
            return Ok(ResponseBody::Login {
                password_change_required: true,
                session: None,
            });
        }
        let session = issue_session(
            &connection,
            username,
            console_id,
            server_addr,
            &self.server_id,
        )?;
        Ok(ResponseBody::Login {
            password_change_required: false,
            session: Some(session),
        })
    }

    fn change_initial_password(
        &self,
        username: &str,
        old_password: &str,
        new_password: &str,
        console_id: &str,
        server_addr: &str,
    ) -> ManagerResult<ResponseBody> {
        validate_console_id(console_id)?;
        validate_new_password(new_password)?;
        let mut connection = self.lock()?;
        let record = find_account(&connection, username)?
            .ok_or_else(|| ManagerError::protocol("INVALID_CREDENTIALS", "账号或原密码错误"))?;
        ensure_enabled(&record)?;
        if !verify_password(old_password, &record.password_hash)? {
            return Err(ManagerError::protocol(
                "INVALID_CREDENTIALS",
                "账号或原密码错误",
            ));
        }
        if !record.must_change_password {
            return Err(ManagerError::protocol(
                "PASSWORD_CHANGE_NOT_REQUIRED",
                "该账号已完成初始改密，请直接登录",
            ));
        }
        if old_password == new_password {
            return Err(ManagerError::protocol(
                "WEAK_PASSWORD",
                "新密码不能与初始密码相同",
            ));
        }
        let password_hash = hash_password(new_password)?;
        // 密码与正式会话一起提交；任一步失败都不会暴露新会话。
        let transaction = connection.transaction()?;
        transaction.execute(
            "UPDATE admin_accounts
             SET password_hash = ?2, must_change_password = 0,
                 session_token_hash = NULL, session_console_id = NULL, session_expires_at = NULL
             WHERE username = ?1",
            params![username, password_hash],
        )?;
        let session = issue_session(
            &transaction,
            username,
            console_id,
            server_addr,
            &self.server_id,
        )?;
        transaction.commit()?;
        Ok(ResponseBody::Session(session))
    }

    fn heartbeat(&self, username: &str, token: &str) -> ManagerResult<()> {
        let now = Utc::now().timestamp();
        let connection = self.lock()?;
        let record = validate_session(&connection, username, token, now)?;
        let token_hash = session_token_hash(token);
        let changed = connection.execute(
            "UPDATE admin_accounts SET session_expires_at = ?3
             WHERE username = ?1 AND session_token_hash = ?2",
            params![username, token_hash, session_expiry(now)],
        )?;
        if changed != 1 || record.session_token_hash.as_deref() != Some(token_hash.as_str()) {
            return Err(ManagerError::protocol(
                "SESSION_REPLACED",
                "账号已在其他设备登录",
            ));
        }
        Ok(())
    }

    fn logout(&self, username: &str, token: &str) -> ManagerResult<()> {
        let now = Utc::now().timestamp();
        let connection = self.lock()?;
        validate_session(&connection, username, token, now)?;
        connection.execute(
            "UPDATE admin_accounts
             SET session_token_hash = NULL, session_console_id = NULL, session_expires_at = NULL
             WHERE username = ?1 AND session_token_hash = ?2",
            params![username, session_token_hash(token)],
        )?;
        Ok(())
    }

    fn accounts_for_operator(
        &self,
        username: &str,
        token: &str,
    ) -> ManagerResult<Vec<AdminAccount>> {
        let connection = self.lock()?;
        validate_session(&connection, username, token, Utc::now().timestamp())?;
        list_accounts(&connection)
    }

    fn reset_for_operator(
        &self,
        username: &str,
        token: &str,
        target_username: &str,
    ) -> ManagerResult<InitialAdminAccount> {
        let connection = self.lock()?;
        validate_session(&connection, username, token, Utc::now().timestamp())?;
        reset_account(&connection, username, target_username)
    }

    fn set_enabled_for_operator(
        &self,
        username: &str,
        token: &str,
        target_username: &str,
        enabled: bool,
    ) -> ManagerResult<AdminAccount> {
        let connection = self.lock()?;
        validate_session(&connection, username, token, Utc::now().timestamp())?;
        set_account_enabled(&connection, Some(username), target_username, enabled)
    }

    pub fn accounts_snapshot(&self) -> ManagerResult<Vec<AdminAccount>> {
        let connection = self.lock()?;
        list_accounts(&connection)
    }

    pub fn reset_local(&self, target_username: &str) -> ManagerResult<InitialAdminAccount> {
        let connection = self.lock()?;
        reset_account(&connection, "", target_username)
    }

    pub fn set_enabled_local(
        &self,
        target_username: &str,
        enabled: bool,
    ) -> ManagerResult<AdminAccount> {
        let connection = self.lock()?;
        set_account_enabled(&connection, None, target_username, enabled)
    }

    pub fn sync_overview(&self) -> ManagerResult<SyncOverview> {
        sync::overview(&self.connection)
    }

    pub(crate) fn lock(&self) -> ManagerResult<MutexGuard<'_, Connection>> {
        self.connection.lock().map_err(|_| ManagerError::State)
    }
}

fn validate_console_id(console_id: &str) -> ManagerResult<()> {
    if console_id.trim().is_empty() || console_id.len() > 128 {
        return Err(ManagerError::protocol(
            "INVALID_CONSOLE_ID",
            "控制台标识无效",
        ));
    }
    Ok(())
}

fn ensure_enabled(record: &AccountRecord) -> ManagerResult<()> {
    if !record.enabled {
        return Err(ManagerError::protocol("ACCOUNT_DISABLED", "账号已停用"));
    }
    Ok(())
}

fn issue_session(
    connection: &Connection,
    username: &str,
    console_id: &str,
    server_addr: &str,
    server_id: &str,
) -> ManagerResult<IssuedSession> {
    let token = generate_session_token()?;
    let token_hash = session_token_hash(&token);
    let now = Utc::now().timestamp();
    let changed = connection.execute(
        "UPDATE admin_accounts
         SET session_token_hash = ?2, session_console_id = ?3, session_expires_at = ?4
         WHERE username = ?1",
        params![username, token_hash, console_id, session_expiry(now)],
    )?;
    if changed != 1 {
        return Err(ManagerError::protocol("ACCOUNT_NOT_FOUND", "账号不存在"));
    }
    Ok(IssuedSession {
        info: AuthSessionInfo {
            username: username.to_owned(),
            server_id: server_id.to_owned(),
            server_addr: server_addr.to_owned(),
            console_id: console_id.to_owned(),
        },
        token,
    })
}

pub(crate) fn validate_session(
    connection: &Connection,
    username: &str,
    token: &str,
    now: i64,
) -> ManagerResult<AccountRecord> {
    let record = find_account(connection, username)?
        .ok_or_else(|| ManagerError::protocol("SESSION_REVOKED", "会话无效或已撤销"))?;
    ensure_enabled(&record)?;
    if record.must_change_password || token.is_empty() {
        return Err(ManagerError::protocol(
            "SESSION_REVOKED",
            "会话无效或已撤销",
        ));
    }
    let provided_hash = session_token_hash(token);
    match record.session_token_hash.as_deref() {
        None => {
            return Err(ManagerError::protocol(
                "SESSION_REVOKED",
                "会话无效或已撤销",
            ));
        }
        Some(stored) if stored != provided_hash => {
            return Err(ManagerError::protocol(
                "SESSION_REPLACED",
                "账号已在其他设备登录",
            ));
        }
        Some(_) => {}
    }
    if record.session_expires_at.is_none_or(|expiry| expiry <= now) {
        connection.execute(
            "UPDATE admin_accounts
             SET session_token_hash = NULL, session_console_id = NULL, session_expires_at = NULL
             WHERE username = ?1 AND session_token_hash = ?2",
            params![username, provided_hash],
        )?;
        return Err(ManagerError::protocol(
            "SESSION_EXPIRED",
            "会话已过期，请重新登录",
        ));
    }
    Ok(record)
}

fn reset_account(
    connection: &Connection,
    operator: &str,
    target_username: &str,
) -> ManagerResult<InitialAdminAccount> {
    if !operator.is_empty() && operator == target_username {
        return Err(ManagerError::protocol(
            "SELF_OPERATION_FORBIDDEN",
            "不能重置当前操作者自己的密码",
        ));
    }
    if find_account(connection, target_username)?.is_none() {
        return Err(ManagerError::protocol(
            "ACCOUNT_NOT_FOUND",
            "目标账号不存在",
        ));
    }
    let password = generate_initial_password()?;
    let password_hash = hash_password(&password)?;
    connection.execute(
        "UPDATE admin_accounts
         SET password_hash = ?2, must_change_password = 1,
             session_token_hash = NULL, session_console_id = NULL, session_expires_at = NULL
         WHERE username = ?1",
        params![target_username, password_hash],
    )?;
    Ok(InitialAdminAccount {
        username: target_username.to_owned(),
        password,
    })
}

fn set_account_enabled(
    connection: &Connection,
    operator: Option<&str>,
    target_username: &str,
    enabled: bool,
) -> ManagerResult<AdminAccount> {
    if operator == Some(target_username) {
        return Err(ManagerError::protocol(
            "SELF_OPERATION_FORBIDDEN",
            "不能停用当前操作者自己的账号",
        ));
    }
    let changed = if enabled {
        connection.execute(
            "UPDATE admin_accounts SET enabled = 1 WHERE username = ?1",
            [target_username],
        )?
    } else {
        connection.execute(
            "UPDATE admin_accounts
             SET enabled = 0, session_token_hash = NULL,
                 session_console_id = NULL, session_expires_at = NULL
             WHERE username = ?1",
            [target_username],
        )?
    };
    if changed != 1 {
        return Err(ManagerError::protocol(
            "ACCOUNT_NOT_FOUND",
            "目标账号不存在",
        ));
    }
    let record = find_account(connection, target_username)?
        .ok_or_else(|| ManagerError::protocol("ACCOUNT_NOT_FOUND", "目标账号不存在"))?;
    Ok(to_admin_account(record, Utc::now().timestamp()))
}

fn find_account(connection: &Connection, username: &str) -> ManagerResult<Option<AccountRecord>> {
    let sql = format!("SELECT {ACCOUNT_COLUMNS} FROM admin_accounts WHERE username = ?1");
    Ok(connection
        .query_row(&sql, [username], account_from_row)
        .optional()?)
}

fn list_accounts(connection: &Connection) -> ManagerResult<Vec<AdminAccount>> {
    let sql = format!("SELECT {ACCOUNT_COLUMNS} FROM admin_accounts ORDER BY username");
    let mut statement = connection.prepare(&sql)?;
    let now = Utc::now().timestamp();
    let rows = statement.query_map([], account_from_row)?;
    let mut accounts = Vec::new();
    for row in rows {
        accounts.push(to_admin_account(row?, now));
    }
    Ok(accounts)
}

fn to_admin_account(record: AccountRecord, now: i64) -> AdminAccount {
    let online = record.enabled
        && !record.must_change_password
        && record.session_token_hash.is_some()
        && record.session_expires_at.is_some_and(|expiry| expiry > now);
    AdminAccount {
        username: record.username,
        enabled: record.enabled,
        must_change_password: record.must_change_password,
        online,
    }
}

fn account_from_row(row: &Row<'_>) -> rusqlite::Result<AccountRecord> {
    Ok(AccountRecord {
        username: row.get(0)?,
        password_hash: row.get(1)?,
        must_change_password: row.get::<_, i64>(2)? != 0,
        enabled: row.get::<_, i64>(3)? != 0,
        session_token_hash: row.get(4)?,
        session_console_id: row.get(5)?,
        session_expires_at: row.get(6)?,
    })
}
