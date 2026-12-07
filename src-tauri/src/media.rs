// 媒体文件保存：截图 PNG / 录屏 MP4 写入桌面，时间戳命名，重名自动加序号
use std::path::{Path, PathBuf};

use chrono::Local;
use tauri::AppHandle;

use crate::error::AppError;
use crate::paths;

/// Windows 文件名非法字符：\ / : * ? " < > |
const INVALID_FILENAME_CHARS: &str = "\\/:*?\"<>|";

/// 净化文件名：移除非法字符与首尾空白，空则回退为 device
fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !INVALID_FILENAME_CHARS.contains(*c))
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "device".to_string()
    } else {
        trimmed.to_string()
    }
}

fn timestamp() -> String {
    Local::now().format("%Y%m%d_%H%M%S").to_string()
}

/// 在桌面生成不重名的文件路径：<净化名>_<时间戳>.ext，重名追加 _1/_2
fn unique_path(desktop: &Path, name: &str, ext: &str) -> PathBuf {
    let base = format!("{}_{}", sanitize_name(name), timestamp());
    let mut candidate = desktop.join(format!("{base}.{ext}"));
    let mut n = 1;
    while candidate.exists() {
        candidate = desktop.join(format!("{base}_{n}.{ext}"));
        n += 1;
    }
    candidate
}

/// 保存 PNG 截图到桌面，返回绝对路径
pub fn save_png(app: &AppHandle, name: &str, bytes: &[u8]) -> Result<PathBuf, AppError> {
    let desktop = paths::desktop_dir(app)?;
    let path = unique_path(&desktop, name, "png");
    std::fs::write(&path, bytes).map_err(|e| AppError::Io(format!("写入截图失败: {e}")))?;
    Ok(path)
}

/// 保存 MP4 录屏到桌面，返回绝对路径
pub fn save_mp4(app: &AppHandle, name: &str, bytes: &[u8]) -> Result<PathBuf, AppError> {
    let desktop = paths::desktop_dir(app)?;
    let path = unique_path(&desktop, name, "mp4");
    std::fs::write(&path, bytes).map_err(|e| AppError::Io(format!("写入录屏失败: {e}")))?;
    Ok(path)
}
