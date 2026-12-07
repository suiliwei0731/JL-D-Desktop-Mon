use livemon_protocol::OperationRecord;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagerStatus {
    pub server_id: String,
    pub tcp_addr: String,
    pub udp_addr: String,
    pub tcp_running: bool,
    pub udp_running: bool,
    pub tcp_error: Option<String>,
    pub udp_error: Option<String>,
}

impl ManagerStatus {
    pub fn starting(server_id: String) -> Self {
        Self {
            server_id,
            tcp_addr: String::new(),
            udp_addr: String::new(),
            tcp_running: false,
            udp_running: false,
            tcp_error: None,
            udp_error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncOverview {
    pub server_version: i64,
    pub device_count: i64,
    pub group_count: i64,
    pub recent_operations: Vec<OperationRecord>,
}

#[derive(Clone, Deserialize)]
pub struct CosConfigInput {
    pub bucket: String,
    pub region: String,
    pub endpoint: Option<String>,
    pub object_prefix: String,
    pub secret_id: String,
    pub secret_key: String,
}

impl Default for CosConfigInput {
    fn default() -> Self {
        Self {
            bucket: crate::cos::config::DEFAULT_BUCKET.to_owned(),
            region: crate::cos::config::DEFAULT_REGION.to_owned(),
            endpoint: None,
            object_prefix: crate::cos::config::DEFAULT_PREFIX.to_owned(),
            secret_id: String::new(),
            secret_key: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CosConfigView {
    pub bucket: String,
    pub region: String,
    pub endpoint: Option<String>,
    pub object_prefix: String,
    pub configured: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CosTestResult {
    pub manifest_version: Option<i64>,
    pub manifest_validated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CosArchiveStatus {
    pub pending: i64,
    pub last_success_version: Option<i64>,
    pub last_success_at: Option<String>,
    pub last_error: Option<String>,
    pub running: bool,
    pub paused: bool,
    pub configured: bool,
    pub switch_active: bool,
    pub switch_baseline_version: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CosSnapshotInfo {
    pub object_key: String,
    pub server_version: i64,
    pub last_modified: String,
    pub current: bool,
}
