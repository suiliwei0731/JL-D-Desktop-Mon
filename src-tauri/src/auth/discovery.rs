// UDP 只负责发现固定管理机；缓存的 server_id 防止误接另一套服务。
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use livemon_protocol::{
    AuthClientConfig, DiscoveryRequest, ManagerInfo, DEFAULT_DISCOVERY_PORT, DISCOVERY_TIMEOUT,
    PROTOCOL_VERSION,
};

use crate::db::auth_repository::random_nonce;
use crate::error::AppError;

pub fn discover(config: &AuthClientConfig) -> Result<ManagerInfo, AppError> {
    let nonce = random_nonce();
    let socket = UdpSocket::bind("0.0.0.0:0")
        .map_err(|e| AppError::auth("DISCOVERY_FAILED", format!("无法创建发现套接字: {e}")))?;
    socket
        .set_broadcast(true)
        .map_err(|e| AppError::auth("DISCOVERY_FAILED", format!("无法启用局域网广播: {e}")))?;
    socket
        .set_read_timeout(Some(Duration::from_millis(100)))
        .map_err(|e| AppError::auth("DISCOVERY_FAILED", format!("无法设置发现超时: {e}")))?;

    let request = DiscoveryRequest {
        protocol_version: PROTOCOL_VERSION,
        nonce: nonce.clone(),
    };
    let payload = serde_json::to_vec(&request)
        .map_err(|e| AppError::Invalid(format!("序列化发现请求失败: {e}")))?;
    // 某些受限网络会拒绝广播；手动地址仍可继续完成单播发现。
    let _ = socket.send_to(
        &payload,
        SocketAddr::from(([255, 255, 255, 255], DEFAULT_DISCOVERY_PORT)),
    );
    if let Some(addr) = config.server_addr.as_deref() {
        let addr = validate_server_addr(addr)?;
        if addr.is_ipv4() {
            let target = SocketAddr::new(addr.ip(), DEFAULT_DISCOVERY_PORT);
            let _ = socket.send_to(&payload, target);
        }
    }

    let deadline = Instant::now() + DISCOVERY_TIMEOUT;
    let mut managers: BTreeMap<String, ManagerInfo> = BTreeMap::new();
    while Instant::now() < deadline {
        let mut buffer = [0_u8; 2048];
        match socket.recv_from(&mut buffer) {
            Ok((length, source)) => {
                let Ok(mut info) = serde_json::from_slice::<ManagerInfo>(&buffer[..length]) else {
                    continue;
                };
                if info.nonce != nonce {
                    continue;
                }
                if info.protocol_version != PROTOCOL_VERSION {
                    return Err(AppError::auth(
                        "PROTOCOL_INCOMPATIBLE",
                        format!(
                            "管理机协议版本 {} 与控制台版本 {PROTOCOL_VERSION} 不兼容",
                            info.protocol_version
                        ),
                    ));
                }
                if info.server_id.trim().is_empty() || info.tcp_addr.port() == 0 {
                    continue;
                }
                if info.tcp_addr.ip().is_unspecified() {
                    info.tcp_addr = SocketAddr::new(source.ip(), info.tcp_addr.port());
                }
                managers.entry(info.server_id.clone()).or_insert(info);
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
            Err(e) => {
                return Err(AppError::auth(
                    "DISCOVERY_FAILED",
                    format!("读取管理机发现响应失败: {e}"),
                ));
            }
        }
    }

    if managers.len() > 1 {
        return Err(AppError::auth(
            "MULTIPLE_MANAGERS",
            "发现多个不同的管理机，请只保留一套服务后再试",
        ));
    }
    let info = managers.into_values().next().ok_or_else(|| {
        AppError::auth(
            "MANAGER_NOT_FOUND",
            "未发现后台管理机，请确认管理机程序已打开",
        )
    })?;
    validate_identity(config, &info)?;
    Ok(info)
}

/// 发现暂时失败时只允许使用已确认身份的缓存地址；多管理机和身份冲突绝不能回退。
pub fn resolve(config: &AuthClientConfig) -> Result<ManagerInfo, AppError> {
    match discover(config) {
        Ok(info) => Ok(info),
        Err(error) if matches!(error.code(), "MANAGER_NOT_FOUND" | "DISCOVERY_FAILED") => {
            let (Some(server_id), Some(server_addr)) =
                (config.server_id.clone(), config.server_addr.as_deref())
            else {
                return Err(error);
            };
            Ok(ManagerInfo {
                server_id,
                protocol_version: PROTOCOL_VERSION,
                tcp_addr: validate_server_addr(server_addr)?,
                nonce: String::new(),
            })
        }
        Err(error) => Err(error),
    }
}

pub fn validate_identity(config: &AuthClientConfig, info: &ManagerInfo) -> Result<(), AppError> {
    if let Some(expected) = config.server_id.as_deref() {
        if expected != info.server_id {
            return Err(AppError::auth(
                "MANAGER_ID_CONFLICT",
                "发现的管理机身份与已缓存身份不一致，已拒绝连接",
            ));
        }
    }
    Ok(())
}

pub fn validate_server_addr(value: &str) -> Result<SocketAddr, AppError> {
    let addr = value
        .trim()
        .parse::<SocketAddr>()
        .map_err(|_| AppError::Invalid("管理机地址必须为数字 IP:端口".into()))?;
    if addr.port() == 0 || addr.ip().is_unspecified() || addr.ip().is_multicast() {
        return Err(AppError::Invalid("管理机地址或端口无效".into()));
    }
    if matches!(addr.ip(), IpAddr::V6(_)) {
        return Err(AppError::Invalid("当前局域网发现仅支持 IPv4 地址".into()));
    }
    Ok(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manager(server_id: &str) -> ManagerInfo {
        ManagerInfo {
            server_id: server_id.into(),
            protocol_version: PROTOCOL_VERSION,
            tcp_addr: "192.168.1.20:47650".parse().expect("测试地址"),
            nonce: "nonce".into(),
        }
    }

    #[test]
    fn cached_manager_identity_cannot_be_replaced() {
        let config = AuthClientConfig {
            server_id: Some("manager-a".into()),
            server_addr: Some("192.168.1.20:47650".into()),
        };
        assert!(validate_identity(&config, &manager("manager-a")).is_ok());
        let error =
            validate_identity(&config, &manager("manager-b")).expect_err("不同管理机必须被拒绝");
        assert_eq!(error.code(), "MANAGER_ID_CONFLICT");
    }

    #[test]
    fn manual_address_must_be_numeric_and_nonzero() {
        assert!(validate_server_addr("192.168.1.20:47650").is_ok());
        assert!(validate_server_addr("manager.local:47650").is_err());
        assert!(validate_server_addr("0.0.0.0:47650").is_err());
        assert!(validate_server_addr("192.168.1.20:0").is_err());
    }
}
