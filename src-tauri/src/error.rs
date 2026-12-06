use crate::models::ApiResult;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("数据库错误: {0}")]
    Db(String),
    #[error("未找到: {0}")]
    NotFound(String),
    #[error("参数错误: {0}")]
    Invalid(String),
    #[error("Veyon 错误: {0}")]
    Veyon(String),
    #[error("凭证错误: {0}")]
    Crypto(String),
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::Db(e.to_string())
    }
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            AppError::Db(_) => "DB_ERROR",
            AppError::NotFound(_) => "NOT_FOUND",
            AppError::Invalid(_) => "INVALID_ARG",
            AppError::Veyon(_) => "VEYON_ERROR",
            AppError::Crypto(_) => "CRYPTO_ERROR",
        }
    }

    pub fn into_result<T: serde::Serialize>(self) -> ApiResult<T> {
        ApiResult::<T>::err(self.code(), self.to_string())
    }
}

/// Result<T, AppError> -> ApiResult<T>，用于 command 返回
pub fn wrap<T: serde::Serialize>(r: Result<T, AppError>) -> ApiResult<T> {
    match r {
        Ok(v) => ApiResult::ok(v),
        Err(e) => e.into_result(),
    }
}
