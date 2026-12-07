// 领域模型 —— 字段与 src/types/index.ts 保持镜像，修改必须同步两端
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub device_id: i64,
    pub device_name: String,
    pub hostname: String,
    pub ip_address: String,
    pub group_id: Option<i64>,
    pub status: String,
    pub last_seen: Option<String>,
    pub remark: String,
    pub entity_version: i64,
}

impl From<livemon_protocol::DeviceRecord> for Device {
    fn from(record: livemon_protocol::DeviceRecord) -> Self {
        Self {
            device_id: record.device_id,
            device_name: record.device_name,
            hostname: record.hostname,
            ip_address: record.ip_address,
            group_id: record.group_id,
            status: "unknown".into(),
            last_seen: None,
            remark: record.remark,
            entity_version: record.entity_version,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeviceInput {
    pub device_name: String,
    pub hostname: String,
    pub ip_address: String,
    pub group_id: Option<i64>,
    pub remark: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Group {
    pub group_id: i64,
    pub name: String,
    pub remark: String,
    pub entity_version: i64,
}

impl From<livemon_protocol::GroupRecord> for Group {
    fn from(record: livemon_protocol::GroupRecord) -> Self {
        Self {
            group_id: record.group_id,
            name: record.name,
            remark: record.remark,
            entity_version: record.entity_version,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroupInput {
    pub name: String,
    pub remark: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Alert {
    pub alert_id: i64,
    pub device_id: Option<i64>,
    pub device_name: Option<String>,
    #[serde(rename = "type")]
    pub alert_type: String,
    pub message: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub veyon_path: String,
    pub webapi_port: i64,
    pub refresh_interval: i64,
    pub frame_quality: i64,
    pub frame_width: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            veyon_path: String::new(),
            webapi_port: 11080,
            refresh_interval: 5,
            frame_quality: 75,
            frame_width: 1920,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

/// 所有 Tauri command 的统一返回结构，前端按 { ok, data, error } 解析
#[derive(Debug, Clone, Serialize)]
pub struct ApiResult<T: Serialize> {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ApiError>,
}

impl<T: Serialize> ApiResult<T> {
    pub fn ok(data: T) -> Self {
        Self {
            ok: true,
            data: Some(data),
            error: None,
        }
    }
    pub fn err(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            ok: false,
            data: None,
            error: Some(ApiError {
                code: code.into(),
                message: message.into(),
            }),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct VeyonStatus {
    pub installed: bool,
    pub install_path: Option<String>,
    pub cli_available: bool,
    pub service_running: Option<bool>,
    pub webapi_enabled: Option<bool>,
    pub webapi_port: Option<i64>,
    pub plugin_installed: Option<bool>,
}
