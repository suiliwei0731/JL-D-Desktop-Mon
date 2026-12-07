// 管理机 TCP 客户端。密码和令牌仅经 Rust 内存传递，不进入渲染进程或 SQLite。
use livemon_protocol::wire::{self, ProtocolError};
use livemon_protocol::{
    Action, AdminAccount, AuthLoginResult, ChangeInitialPasswordInput, InitialAdminAccount,
    IssuedSession, LoginInput, ManagerInfo, Request, ResponseBody,
};

use super::discovery::validate_identity;
use crate::error::AppError;

pub fn login(
    manager: &ManagerInfo,
    console_id: &str,
    input: &LoginInput,
) -> Result<(AuthLoginResult, Option<IssuedSession>), AppError> {
    validate_credentials(&input.username, &input.password)?;
    let response = wire::request(
        manager.tcp_addr,
        &Request::new(Action::Login {
            username: input.username.clone(),
            password: input.password.clone(),
            console_id: console_id.to_string(),
        }),
    )
    .map_err(map_protocol_error)?;
    let ResponseBody::Login {
        password_change_required,
        session,
    } = response.body
    else {
        return Err(AppError::auth(
            "PROTOCOL_ERROR",
            "管理机返回了错误的登录响应",
        ));
    };
    let session = match session {
        Some(session) => Some(validate_session(
            manager,
            console_id,
            &input.username,
            session,
        )?),
        None if !password_change_required => {
            return Err(AppError::auth("PROTOCOL_ERROR", "管理机未返回有效会话"));
        }
        None => None,
    };
    Ok((
        AuthLoginResult {
            password_change_required,
            session: session.as_ref().map(|session| session.info.clone()),
        },
        session,
    ))
}

pub fn change_initial_password(
    manager: &ManagerInfo,
    console_id: &str,
    input: &ChangeInitialPasswordInput,
) -> Result<IssuedSession, AppError> {
    validate_credentials(&input.username, &input.old_password)?;
    validate_new_password(&input.new_password)?;
    if input.old_password == input.new_password {
        return Err(AppError::Invalid("新密码不能与初始密码相同".into()));
    }
    let response = wire::request(
        manager.tcp_addr,
        &Request::new(Action::ChangeInitialPassword {
            username: input.username.clone(),
            old_password: input.old_password.clone(),
            new_password: input.new_password.clone(),
            console_id: console_id.to_string(),
        }),
    )
    .map_err(map_protocol_error)?;
    let ResponseBody::Session(session) = response.body else {
        return Err(AppError::auth(
            "PROTOCOL_ERROR",
            "管理机返回了错误的改密响应",
        ));
    };
    validate_session(manager, console_id, &input.username, session)
}

pub fn heartbeat_at(
    manager_addr: std::net::SocketAddr,
    username: &str,
    token: &str,
) -> Result<(), AppError> {
    let response = wire::request(
        manager_addr,
        &Request::new(Action::Heartbeat {
            username: username.to_string(),
            token: token.to_string(),
        }),
    )
    .map_err(map_protocol_error)?;
    if matches!(response.body, ResponseBody::Heartbeat) {
        Ok(())
    } else {
        Err(AppError::auth(
            "PROTOCOL_ERROR",
            "管理机返回了错误的心跳响应",
        ))
    }
}

pub fn logout(
    manager_addr: std::net::SocketAddr,
    username: &str,
    token: &str,
) -> Result<(), AppError> {
    let response = wire::request(
        manager_addr,
        &Request::new(Action::Logout {
            username: username.to_string(),
            token: token.to_string(),
        }),
    )
    .map_err(map_protocol_error)?;
    if matches!(response.body, ResponseBody::LoggedOut) {
        Ok(())
    } else {
        Err(AppError::auth(
            "PROTOCOL_ERROR",
            "管理机返回了错误的退出响应",
        ))
    }
}

pub fn list_accounts(
    manager_addr: std::net::SocketAddr,
    username: &str,
    token: &str,
) -> Result<Vec<AdminAccount>, AppError> {
    let response = wire::request(
        manager_addr,
        &Request::new(Action::AccountsList {
            username: username.to_string(),
            token: token.to_string(),
        }),
    )
    .map_err(map_protocol_error)?;
    let ResponseBody::Accounts { accounts } = response.body else {
        return Err(AppError::auth(
            "PROTOCOL_ERROR",
            "管理机返回了错误的账号列表响应",
        ));
    };
    Ok(accounts)
}

pub fn reset_password(
    manager_addr: std::net::SocketAddr,
    username: &str,
    token: &str,
    target_username: &str,
) -> Result<InitialAdminAccount, AppError> {
    let response = wire::request(
        manager_addr,
        &Request::new(Action::AccountResetPassword {
            username: username.to_string(),
            token: token.to_string(),
            target_username: target_username.to_string(),
        }),
    )
    .map_err(map_protocol_error)?;
    let ResponseBody::InitialAccount { account } = response.body else {
        return Err(AppError::auth(
            "PROTOCOL_ERROR",
            "管理机返回了错误的重置密码响应",
        ));
    };
    Ok(account)
}

pub fn set_account_enabled(
    manager_addr: std::net::SocketAddr,
    username: &str,
    token: &str,
    target_username: &str,
    enabled: bool,
) -> Result<AdminAccount, AppError> {
    let response = wire::request(
        manager_addr,
        &Request::new(Action::AccountSetEnabled {
            username: username.to_string(),
            token: token.to_string(),
            target_username: target_username.to_string(),
            enabled,
        }),
    )
    .map_err(map_protocol_error)?;
    let ResponseBody::Account { account } = response.body else {
        return Err(AppError::auth(
            "PROTOCOL_ERROR",
            "管理机返回了错误的账号状态响应",
        ));
    };
    Ok(account)
}

fn validate_session(
    manager: &ManagerInfo,
    console_id: &str,
    username: &str,
    mut session: IssuedSession,
) -> Result<IssuedSession, AppError> {
    validate_identity(
        &livemon_protocol::AuthClientConfig {
            server_id: Some(manager.server_id.clone()),
            server_addr: Some(manager.tcp_addr.to_string()),
        },
        &ManagerInfo {
            server_id: session.info.server_id.clone(),
            protocol_version: livemon_protocol::PROTOCOL_VERSION,
            tcp_addr: manager.tcp_addr,
            nonce: String::new(),
        },
    )?;
    if session.info.username != username || session.info.console_id != console_id {
        return Err(AppError::auth("PROTOCOL_ERROR", "管理机会话身份不匹配"));
    }
    session.info.server_addr = manager.tcp_addr.to_string();
    Ok(session)
}

pub fn validate_new_password(password: &str) -> Result<(), AppError> {
    let length = password.chars().count();
    if !(8..=128).contains(&length) {
        return Err(AppError::Invalid("新密码长度必须为 8–128 位".into()));
    }
    Ok(())
}

fn validate_credentials(username: &str, password: &str) -> Result<(), AppError> {
    let username = username.trim();
    if username.is_empty() || username.len() > 64 || password.is_empty() || password.len() > 256 {
        return Err(AppError::Invalid("请输入有效的管理员账号和密码".into()));
    }
    Ok(())
}

pub fn map_protocol_error(error: ProtocolError) -> AppError {
    match error {
        ProtocolError::Remote { code, message } => AppError::auth(code, message),
        ProtocolError::IncompatibleVersion => AppError::auth(
            "PROTOCOL_INCOMPATIBLE",
            "管理机与控制台协议版本不兼容，请同步升级程序",
        ),
        ProtocolError::UnexpectedResponse
        | ProtocolError::Json(_)
        | ProtocolError::InvalidLength => AppError::auth("PROTOCOL_ERROR", error.to_string()),
        ProtocolError::Io(_) => AppError::auth(
            "MANAGER_UNAVAILABLE",
            "无法连接后台管理机，请检查管理机程序和局域网",
        ),
    }
}
