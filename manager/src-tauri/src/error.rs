use serde::Serialize;
use thiserror::Error;

pub type ManagerResult<T> = Result<T, ManagerError>;

#[derive(Debug, Error)]
pub enum ManagerError {
    #[error("数据库操作失败: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("系统操作失败: {0}")]
    Io(#[from] std::io::Error),
    #[error("数据序列化失败: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("密码哈希处理失败")]
    PasswordHash,
    #[error("随机数生成失败")]
    Random,
    #[error("内部状态不可用")]
    State,
    #[error("{message}")]
    Protocol { code: &'static str, message: String },
}

impl ManagerError {
    pub fn protocol(code: &'static str, message: impl Into<String>) -> Self {
        Self::Protocol {
            code,
            message: message.into(),
        }
    }

    pub fn code(&self) -> &str {
        match self {
            Self::Database(_) => "DATABASE",
            Self::Io(_) => "IO",
            Self::Serialization(_) => "SERIALIZATION",
            Self::PasswordHash => "PASSWORD_HASH",
            Self::Random => "RANDOM",
            Self::State => "INTERNAL_STATE",
            Self::Protocol { code, .. } => code,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct IpcError {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IpcResponse<T> {
    pub ok: bool,
    pub data: Option<T>,
    pub error: Option<IpcError>,
}

pub fn ipc_response<T>(result: ManagerResult<T>) -> IpcResponse<T> {
    match result {
        Ok(data) => IpcResponse {
            ok: true,
            data: Some(data),
            error: None,
        },
        Err(error) => IpcResponse {
            ok: false,
            data: None,
            error: Some(IpcError {
                code: error.code().to_owned(),
                message: error.to_string(),
            }),
        },
    }
}
