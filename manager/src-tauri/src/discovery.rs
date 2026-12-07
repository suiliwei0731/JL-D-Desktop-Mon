use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use livemon_protocol::{DiscoveryRequest, ManagerInfo, PROTOCOL_VERSION};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DiscoveryError {
    #[error("发现请求格式无效")]
    InvalidData,
    #[error("发现请求 nonce 无效")]
    InvalidNonce,
    #[error("发现响应序列化失败")]
    Encoding,
}

pub fn build_response(
    datagram: &[u8],
    server_id: &str,
    tcp_addr: SocketAddr,
) -> Result<Vec<u8>, DiscoveryError> {
    let request: DiscoveryRequest =
        serde_json::from_slice(datagram).map_err(|_| DiscoveryError::InvalidData)?;
    if request.nonce.is_empty() || request.nonce.trim().is_empty() || request.nonce.len() > 128 {
        return Err(DiscoveryError::InvalidNonce);
    }
    let info = ManagerInfo {
        server_id: server_id.to_owned(),
        protocol_version: PROTOCOL_VERSION,
        tcp_addr,
        nonce: request.nonce,
    };
    serde_json::to_vec(&info).map_err(|_| DiscoveryError::Encoding)
}

pub fn response_tcp_addr(peer: SocketAddr, tcp_port: u16) -> std::io::Result<SocketAddr> {
    let unspecified = match peer {
        SocketAddr::V4(_) => SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 0),
        SocketAddr::V6(_) => SocketAddr::new(IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED), 0),
    };
    // UDP connect 不发送数据，仅让系统选择响应请求来源所使用的本机网卡。
    let probe = std::net::UdpSocket::bind(unspecified)?;
    probe.connect(peer)?;
    let local = probe.local_addr()?;
    Ok(SocketAddr::new(local.ip(), tcp_port))
}
