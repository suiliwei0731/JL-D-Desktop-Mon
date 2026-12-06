// veyon-cli 安全调用：参数数组传参（禁止字符串拼接）、主机地址校验、路径探测
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use crate::error::AppError;

/// 校验主机地址：IPv4 或合法主机名（仅字母/数字/点/连字符）
pub fn validate_host(host: &str) -> Result<(), AppError> {
    let h = host.trim();
    if h.is_empty() || h.len() > 255 {
        return Err(AppError::Invalid("主机地址为空或过长".into()));
    }
    let is_ipv4 = h.parse::<std::net::Ipv4Addr>().is_ok();
    let is_hostname = h
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && !h.starts_with('.')
        && !h.ends_with('.')
        && !h.starts_with('-')
        && !h.ends_with('-');
    if !(is_ipv4 || is_hostname) {
        return Err(AppError::Invalid(format!("非法主机地址: {h}")));
    }
    Ok(())
}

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

/// 启动 Veyon 原生远程查看窗口（初始仅查看，窗口内可切换控制）。
/// 通过 VEYON_AUTH_KEY_NAME 指定 AuthKeys 私钥名，避免依赖密钥目录遍历权限。
pub fn spawn_view(cli: &Path, host: &str, auth_key_name: Option<&str>) -> Result<Child, AppError> {
    let mut cmd = Command::new(cli);
    cmd.args(["remoteaccess", "view", host])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(name) = auth_key_name.map(str::trim).filter(|n| !n.is_empty()) {
        cmd.env("VEYON_AUTH_KEY_NAME", name);
    }
    cmd.spawn()
        .map_err(|e| AppError::Veyon(format!("启动 Veyon 远程窗口失败: {e}")))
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
