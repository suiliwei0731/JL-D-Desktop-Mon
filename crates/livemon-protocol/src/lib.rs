//! 控制台与固定管理机共享的协议类型。不得在此保存账号、令牌或云凭证状态。

use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::time::Duration;

pub mod wire;

pub const PROTOCOL_VERSION: u16 = 1;
pub const DEFAULT_TCP_PORT: u16 = 47650;
pub const DEFAULT_DISCOVERY_PORT: u16 = 47651;
pub const SESSION_TTL_SECS: i64 = 15;
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
pub const NETWORK_TIMEOUT: Duration = Duration::from_secs(3);
pub const DISCOVERY_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscoveryRequest {
    pub protocol_version: u16,
    pub nonce: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManagerInfo {
    pub server_id: String,
    pub protocol_version: u16,
    pub tcp_addr: SocketAddr,
    /// 原样返回发现请求 nonce，防止迟到的广播响应被误用。
    pub nonce: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct AuthClientConfig {
    pub server_id: Option<String>,
    pub server_addr: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthSessionInfo {
    pub username: String,
    pub server_id: String,
    pub server_addr: String,
    pub console_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginInput {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeInitialPasswordInput {
    pub username: String,
    pub old_password: String,
    pub new_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthLoginResult {
    pub password_change_required: bool,
    pub session: Option<AuthSessionInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AdminAccount {
    pub username: String,
    pub enabled: bool,
    pub must_change_password: bool,
    pub online: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InitialAdminAccount {
    pub username: String,
    pub password: String,
}

pub const SCHEMA_VERSION: u16 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceRecord {
    pub device_id: i64,
    pub device_name: String,
    pub hostname: String,
    pub ip_address: String,
    pub group_id: Option<i64>,
    pub remark: String,
    pub entity_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceInput {
    pub device_name: String,
    pub hostname: String,
    pub ip_address: String,
    pub group_id: Option<i64>,
    pub remark: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GroupRecord {
    pub group_id: i64,
    pub name: String,
    pub remark: String,
    pub entity_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GroupInput {
    pub name: String,
    pub remark: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentDeviceInput {
    pub device_name: String,
    pub hostname: String,
    pub ip_address: String,
    pub group_name: String,
    pub remark: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SnapshotPayload {
    pub schema_version: u16,
    pub server_version: i64,
    pub generated_at: String,
    pub groups: Vec<GroupRecord>,
    pub devices: Vec<DeviceRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Snapshot {
    pub payload: SnapshotPayload,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ChangeSet {
    pub upsert_devices: Vec<DeviceRecord>,
    pub upsert_groups: Vec<GroupRecord>,
    pub delete_device_ids: Vec<i64>,
    pub delete_group_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OperationRecord {
    pub operation_id: String,
    pub server_version: i64,
    pub actor_username: String,
    pub console_id: String,
    pub operation_type: String,
    pub entity_id: String,
    pub before_json: String,
    pub after_json: String,
    pub created_at: String,
    pub changes: ChangeSet,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncBatch {
    pub server_version: i64,
    pub operations: Vec<OperationRecord>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WriteResult {
    pub server_version: i64,
    pub operation: Option<OperationRecord>,
    pub imported_count: usize,
    pub skipped_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssuedSession {
    pub info: AuthSessionInfo,
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub protocol_version: u16,
    pub action: Action,
}

impl Request {
    pub fn new(action: Action) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            action,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    Login {
        username: String,
        password: String,
        console_id: String,
    },
    ChangeInitialPassword {
        username: String,
        old_password: String,
        new_password: String,
        console_id: String,
    },
    Heartbeat {
        username: String,
        token: String,
    },
    Logout {
        username: String,
        token: String,
    },
    AccountsList {
        username: String,
        token: String,
    },
    AccountResetPassword {
        username: String,
        token: String,
        target_username: String,
    },
    AccountSetEnabled {
        username: String,
        token: String,
        target_username: String,
        enabled: bool,
    },
    SyncSnapshot {
        username: String,
        token: String,
    },
    SyncSince {
        username: String,
        token: String,
        since_version: i64,
        limit: usize,
    },
    DeviceCreate {
        username: String,
        token: String,
        operation_id: String,
        input: DeviceInput,
    },
    DeviceUpdate {
        username: String,
        token: String,
        operation_id: String,
        device_id: i64,
        expected_version: i64,
        input: DeviceInput,
    },
    DeviceDelete {
        username: String,
        token: String,
        operation_id: String,
        device_id: i64,
        expected_version: i64,
    },
    DeviceMove {
        username: String,
        token: String,
        operation_id: String,
        device_id: i64,
        expected_version: i64,
        group_id: Option<i64>,
    },
    GroupCreate {
        username: String,
        token: String,
        operation_id: String,
        input: GroupInput,
    },
    GroupUpdate {
        username: String,
        token: String,
        operation_id: String,
        group_id: i64,
        expected_version: i64,
        input: GroupInput,
    },
    GroupDelete {
        username: String,
        token: String,
        operation_id: String,
        group_id: i64,
        expected_version: i64,
    },
    AgentImport {
        username: String,
        token: String,
        operation_id: String,
        devices: Vec<AgentDeviceInput>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub protocol_version: u16,
    #[serde(flatten)]
    pub body: ResponseBody,
}

impl Response {
    pub fn new(body: ResponseBody) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            body,
        }
    }

    pub fn error(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ResponseBody::Error {
            code: code.into(),
            message: message.into(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResponseBody {
    Login {
        password_change_required: bool,
        session: Option<IssuedSession>,
    },
    Session(IssuedSession),
    Heartbeat,
    LoggedOut,
    Accounts {
        accounts: Vec<AdminAccount>,
    },
    InitialAccount {
        account: InitialAdminAccount,
    },
    Account {
        account: AdminAccount,
    },
    Snapshot {
        snapshot: Snapshot,
    },
    Sync {
        batch: SyncBatch,
    },
    Write {
        result: WriteResult,
    },
    Error {
        code: String,
        message: String,
    },
}
