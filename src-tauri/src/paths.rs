// 应用数据目录（Windows: %APPDATA%/<identifier>），数据库与加密凭证统一存放于此
use std::path::PathBuf;

use tauri::Manager;

use crate::error::AppError;

pub fn data_dir(app: &tauri::AppHandle) -> Result<PathBuf, AppError> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Db(format!("获取 app_data_dir 失败: {e}")))?;
    std::fs::create_dir_all(&dir).map_err(|e| AppError::Db(format!("创建数据目录失败: {e}")))?;
    Ok(dir)
}

/// 桌面目录（截图/录屏保存位置）
pub fn desktop_dir(app: &tauri::AppHandle) -> Result<PathBuf, AppError> {
    app.path()
        .desktop_dir()
        .map_err(|e| AppError::Io(format!("获取桌面目录失败: {e}")))
}
