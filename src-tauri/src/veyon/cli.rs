// veyon-cli 安全调用：参数数组传参（禁止字符串拼接）、路径探测
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::AppError;

/// 执行 veyon-cli 并返回 stdout；非零退出转为错误
pub fn run(cli: &Path, args: &[&str]) -> Result<String, AppError> {
    let out = Command::new(cli)
        .args(args)
        .output()
        .map_err(|e| AppError::Veyon(format!("执行 veyon-cli 失败: {e}")))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(AppError::Veyon(format!("veyon-cli 返回非零状态: {err}")));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// 探测 veyon-cli.exe：显式配置 → PATH → 默认安装目录
pub fn locate(explicit: &str) -> Option<PathBuf> {
    let explicit = explicit.trim();
    if !explicit.is_empty() {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
        let exe = p.join("veyon-cli.exe");
        if exe.is_file() {
            return Some(exe);
        }
    }
    if let Ok(out) = Command::new("where").arg("veyon-cli.exe").output() {
        if out.status.success() {
            if let Some(first) = String::from_utf8_lossy(&out.stdout).lines().next() {
                let p = PathBuf::from(first.trim());
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let default = PathBuf::from(r"C:\Program Files\Veyon\veyon-cli.exe");
    if default.is_file() {
        return Some(default);
    }
    None
}
