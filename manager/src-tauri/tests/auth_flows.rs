use std::net::SocketAddr;
use std::thread;
use std::time::Duration;

use livemon_manager_lib::auth::AuthService;
use livemon_manager_lib::discovery::{build_response, DiscoveryError};
use livemon_protocol::{
    Action, AdminAccount, DiscoveryRequest, InitialAdminAccount, IssuedSession, ManagerInfo,
    Request, Response, ResponseBody, PROTOCOL_VERSION,
};
use rusqlite::Connection;
use tempfile::TempDir;

const TEST_NEW_PASSWORD: &str = "pseudo-new-password-01";
const TEST_ADDR: &str = "127.0.0.1:47650";

fn setup() -> (TempDir, AuthService, Vec<InitialAdminAccount>) {
    let directory = tempfile::tempdir().expect("创建测试目录");
    let path = directory.path().join("manager.db");
    let (service, accounts) = AuthService::initialize(&path).expect("初始化测试数据库");
    assert_eq!(accounts.len(), 10);
    (directory, service, accounts)
}

fn dispatch(service: &AuthService, action: Action) -> Response {
    service.handle_request(Request::new(action), TEST_ADDR.to_owned())
}

fn success_body(response: Response) -> ResponseBody {
    match response.body {
        ResponseBody::Error { code, message } => {
            panic!("测试请求失败: {code} {message}")
        }
        body => body,
    }
}

fn error_code(response: Response) -> String {
    match response.body {
        ResponseBody::Error { code, .. } => code,
        _ => panic!("测试预期返回错误"),
    }
}

fn login(service: &AuthService, username: &str, password: &str, console: &str) -> ResponseBody {
    success_body(dispatch(
        service,
        Action::Login {
            username: username.to_owned(),
            password: password.to_owned(),
            console_id: console.to_owned(),
        },
    ))
}

fn change_password(
    service: &AuthService,
    account: &InitialAdminAccount,
    console: &str,
) -> IssuedSession {
    match success_body(dispatch(
        service,
        Action::ChangeInitialPassword {
            username: account.username.clone(),
            old_password: account.password.clone(),
            new_password: TEST_NEW_PASSWORD.to_owned(),
            console_id: console.to_owned(),
        },
    )) {
        ResponseBody::Session(session) => session,
        _ => panic!("首次改密应签发会话"),
    }
}

fn heartbeat(service: &AuthService, username: &str, token: &str) -> Response {
    dispatch(
        service,
        Action::Heartbeat {
            username: username.to_owned(),
            token: token.to_owned(),
        },
    )
}

fn accounts(service: &AuthService, session: &IssuedSession) -> Vec<AdminAccount> {
    match success_body(dispatch(
        service,
        Action::AccountsList {
            username: session.info.username.clone(),
            token: session.token.clone(),
        },
    )) {
        ResponseBody::Accounts { accounts } => accounts,
        _ => panic!("账号列表响应类型错误"),
    }
}

#[test]
fn initialization_runs_only_once() {
    let directory = tempfile::tempdir().expect("创建测试目录");
    let path = directory.path().join("manager.db");
    let (first, initial) = AuthService::initialize(&path).expect("首次初始化");
    let server_id = first.server_id().to_owned();
    let connection = Connection::open(&path).expect("打开测试数据库");
    let stored_hash: String = connection
        .query_row(
            "SELECT password_hash FROM admin_accounts WHERE username = 'admin01'",
            [],
            |row| row.get(0),
        )
        .expect("读取密码哈希");
    assert!(stored_hash.starts_with("$argon2id$"));
    assert!(!stored_hash.contains(&initial[0].password));
    drop(connection);
    drop(first);

    let (second, repeated) = AuthService::initialize(&path).expect("重复启动");
    assert!(repeated.is_empty());
    assert_eq!(second.server_id(), server_id);
    assert_eq!(second.accounts_snapshot().expect("账号列表").len(), 10);
}

#[test]
fn initial_password_must_be_changed_before_session() {
    let (_directory, service, initial) = setup();
    match login(&service, "admin01", &initial[0].password, "console-a") {
        ResponseBody::Login {
            password_change_required,
            session,
        } => {
            assert!(password_change_required);
            assert!(session.is_none());
        }
        _ => panic!("初始登录响应类型错误"),
    }

    let session = change_password(&service, &initial[0], "console-a");
    assert!(matches!(
        success_body(heartbeat(&service, "admin01", &session.token)),
        ResponseBody::Heartbeat
    ));
    assert_eq!(
        error_code(dispatch(
            &service,
            Action::Login {
                username: "admin01".to_owned(),
                password: initial[0].password.clone(),
                console_id: "console-old".to_owned(),
            },
        )),
        "INVALID_CREDENTIALS"
    );
    match login(&service, "admin01", TEST_NEW_PASSWORD, "console-b") {
        ResponseBody::Login {
            password_change_required,
            session: Some(_),
        } => assert!(!password_change_required),
        _ => panic!("改密后应正常登录"),
    }
}

#[test]
fn later_login_replaces_old_session() {
    let (_directory, service, initial) = setup();
    let first = change_password(&service, &initial[0], "console-a");
    let second = match login(&service, "admin01", TEST_NEW_PASSWORD, "console-b") {
        ResponseBody::Login {
            session: Some(session),
            ..
        } => session,
        _ => panic!("第二次登录应成功"),
    };
    assert_eq!(
        error_code(heartbeat(&service, "admin01", &first.token)),
        "SESSION_REPLACED"
    );
    assert_eq!(
        error_code(dispatch(
            &service,
            Action::AccountsList {
                username: "admin01".to_owned(),
                token: first.token,
            },
        )),
        "SESSION_REPLACED"
    );
    assert!(matches!(
        success_body(heartbeat(&service, "admin01", &second.token)),
        ResponseBody::Heartbeat
    ));
}

#[test]
fn heartbeat_extends_expiry() {
    let (directory, service, initial) = setup();
    let session = change_password(&service, &initial[0], "console-a");
    let connection = Connection::open(directory.path().join("manager.db")).expect("打开测试数据库");
    let before: i64 = connection
        .query_row(
            "SELECT session_expires_at FROM admin_accounts WHERE username = 'admin01'",
            [],
            |row| row.get(0),
        )
        .expect("读取初始过期时间");
    thread::sleep(Duration::from_millis(1100));
    assert!(matches!(
        success_body(heartbeat(&service, "admin01", &session.token)),
        ResponseBody::Heartbeat
    ));
    let after: i64 = connection
        .query_row(
            "SELECT session_expires_at FROM admin_accounts WHERE username = 'admin01'",
            [],
            |row| row.get(0),
        )
        .expect("读取续期时间");
    assert!(after > before);
}

#[test]
fn logout_revokes_token() {
    let (_directory, service, initial) = setup();
    let session = change_password(&service, &initial[0], "console-a");
    assert!(matches!(
        success_body(dispatch(
            &service,
            Action::Logout {
                username: "admin01".to_owned(),
                token: session.token.clone(),
            },
        )),
        ResponseBody::LoggedOut
    ));
    assert_eq!(
        error_code(heartbeat(&service, "admin01", &session.token)),
        "SESSION_REVOKED"
    );
}

#[test]
fn reset_and_disable_revoke_target_sessions() {
    let (_directory, service, initial) = setup();
    let operator = change_password(&service, &initial[0], "console-admin01");
    let second = change_password(&service, &initial[1], "console-admin02");
    let third = change_password(&service, &initial[2], "console-admin03");

    let reset = match success_body(dispatch(
        &service,
        Action::AccountResetPassword {
            username: "admin01".to_owned(),
            token: operator.token.clone(),
            target_username: "admin02".to_owned(),
        },
    )) {
        ResponseBody::InitialAccount { account } => account,
        _ => panic!("重置应返回一次性密码"),
    };
    assert_eq!(reset.username, "admin02");
    assert_eq!(
        error_code(heartbeat(&service, "admin02", &second.token)),
        "SESSION_REVOKED"
    );

    assert!(matches!(
        success_body(dispatch(
            &service,
            Action::AccountSetEnabled {
                username: "admin01".to_owned(),
                token: operator.token.clone(),
                target_username: "admin03".to_owned(),
                enabled: false,
            },
        )),
        ResponseBody::Account { .. }
    ));
    assert_eq!(
        error_code(heartbeat(&service, "admin03", &third.token)),
        "ACCOUNT_DISABLED"
    );

    assert_eq!(
        error_code(dispatch(
            &service,
            Action::AccountResetPassword {
                username: "admin01".to_owned(),
                token: operator.token.clone(),
                target_username: "admin01".to_owned(),
            },
        )),
        "SELF_OPERATION_FORBIDDEN"
    );
    assert_eq!(
        error_code(dispatch(
            &service,
            Action::AccountSetEnabled {
                username: "admin01".to_owned(),
                token: operator.token.clone(),
                target_username: "admin01".to_owned(),
                enabled: false,
            },
        )),
        "SELF_OPERATION_FORBIDDEN"
    );
    let current = accounts(&service, &operator);
    assert!(current[1].must_change_password);
    assert!(!current[2].enabled);
}

#[test]
fn management_actions_require_valid_session() {
    let (_directory, service, initial) = setup();
    let session = change_password(&service, &initial[0], "console-a");
    let fake_token = "pseudo-invalid-token".to_owned();
    let actions = [
        Action::AccountsList {
            username: "admin01".to_owned(),
            token: fake_token.clone(),
        },
        Action::AccountResetPassword {
            username: "admin01".to_owned(),
            token: fake_token.clone(),
            target_username: "admin02".to_owned(),
        },
        Action::AccountSetEnabled {
            username: "admin01".to_owned(),
            token: fake_token,
            target_username: "admin02".to_owned(),
            enabled: false,
        },
    ];
    for action in actions {
        assert_eq!(error_code(dispatch(&service, action)), "SESSION_REPLACED");
    }
    assert_eq!(accounts(&service, &session).len(), 10);
}

#[test]
fn invalid_protocol_and_discovery_nonce_are_rejected() {
    let (_directory, service, _initial) = setup();
    let mut request = Request::new(Action::Heartbeat {
        username: "admin01".to_owned(),
        token: "pseudo-token".to_owned(),
    });
    request.protocol_version += 1;
    assert_eq!(
        error_code(service.handle_request(request, TEST_ADDR.to_owned())),
        "INCOMPATIBLE_VERSION"
    );

    let discovery = DiscoveryRequest {
        protocol_version: PROTOCOL_VERSION,
        nonce: "pseudo-discovery-nonce".to_owned(),
    };
    let bytes = serde_json::to_vec(&discovery).expect("编码测试发现请求");
    let tcp_addr: SocketAddr = "192.0.2.10:47650".parse().expect("测试地址");
    let response = build_response(&bytes, service.server_id(), tcp_addr).expect("有效发现响应");
    let info: ManagerInfo = serde_json::from_slice(&response).expect("解码发现响应");
    assert_eq!(info.nonce, discovery.nonce);
    assert_eq!(info.server_id, service.server_id());
    assert_eq!(info.tcp_addr, tcp_addr);

    let wrong_version = DiscoveryRequest {
        protocol_version: PROTOCOL_VERSION + 1,
        nonce: "pseudo-discovery-nonce".to_owned(),
    };
    let response = build_response(
        &serde_json::to_vec(&wrong_version).expect("编码错误版本请求"),
        service.server_id(),
        tcp_addr,
    )
    .expect("版本不兼容仍应返回本机发现信息");
    let incompatible: ManagerInfo = serde_json::from_slice(&response).expect("解码不兼容响应");
    assert_eq!(incompatible.protocol_version, PROTOCOL_VERSION);
    assert_eq!(incompatible.nonce, wrong_version.nonce);
    let empty_nonce = DiscoveryRequest {
        protocol_version: PROTOCOL_VERSION,
        nonce: String::new(),
    };
    assert!(matches!(
        build_response(
            &serde_json::to_vec(&empty_nonce).expect("编码空 nonce 请求"),
            service.server_id(),
            tcp_addr,
        ),
        Err(DiscoveryError::InvalidNonce)
    ));
}
