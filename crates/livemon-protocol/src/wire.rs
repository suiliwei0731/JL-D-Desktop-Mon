//! 单连接单请求的长度前缀 JSON 帧；长度上限同时约束异常流量和后续快照大小。

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use crate::{Request, Response, NETWORK_TIMEOUT, PROTOCOL_VERSION};

pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("网络连接失败: {0}")]
    Io(#[from] std::io::Error),
    #[error("协议数据格式错误: {0}")]
    Json(#[from] serde_json::Error),
    #[error("协议消息长度超出限制")]
    InvalidLength,
    #[error("管理机协议版本不兼容")]
    IncompatibleVersion,
    #[error("管理机返回了不匹配的响应")]
    UnexpectedResponse,
    #[error("{message}")]
    Remote { code: String, message: String },
}

impl ProtocolError {
    pub fn remote_code(&self) -> Option<&str> {
        match self {
            Self::Remote { code, .. } => Some(code),
            _ => None,
        }
    }
}

pub fn configure_timeouts(stream: &TcpStream, timeout: Duration) -> std::io::Result<()> {
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))
}

pub fn write_frame<T: Serialize>(stream: &mut TcpStream, value: &T) -> Result<(), ProtocolError> {
    let bytes = serde_json::to_vec(value)?;
    if bytes.is_empty() || bytes.len() > MAX_FRAME_BYTES {
        return Err(ProtocolError::InvalidLength);
    }
    let length = u32::try_from(bytes.len()).map_err(|_| ProtocolError::InvalidLength)?;
    stream.write_all(&length.to_be_bytes())?;
    stream.write_all(&bytes)?;
    stream.flush()?;
    Ok(())
}

pub fn read_frame<T: DeserializeOwned>(stream: &mut TcpStream) -> Result<T, ProtocolError> {
    let mut prefix = [0_u8; 4];
    stream.read_exact(&mut prefix)?;
    let length = u32::from_be_bytes(prefix) as usize;
    if length == 0 || length > MAX_FRAME_BYTES {
        return Err(ProtocolError::InvalidLength);
    }
    let mut bytes = vec![0_u8; length];
    stream.read_exact(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn request(addr: SocketAddr, request: &Request) -> Result<Response, ProtocolError> {
    request_with_timeout(addr, request, NETWORK_TIMEOUT)
}

pub fn request_with_timeout(
    addr: SocketAddr,
    request: &Request,
    timeout: Duration,
) -> Result<Response, ProtocolError> {
    let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
    configure_timeouts(&stream, timeout)?;
    write_frame(&mut stream, request)?;
    let response: Response = read_frame(&mut stream)?;
    if response.protocol_version != PROTOCOL_VERSION {
        return Err(ProtocolError::IncompatibleVersion);
    }
    if let crate::ResponseBody::Error { code, message } = response.body {
        return Err(ProtocolError::Remote { code, message });
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Action, ResponseBody};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn frame_round_trip_rejects_wrong_version() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("绑定测试端口");
        let addr = listener.local_addr().expect("读取测试地址");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("接收测试连接");
            let request: Request = read_frame(&mut stream).expect("读取请求");
            assert_eq!(request.protocol_version, PROTOCOL_VERSION);
            let mut response = Response::new(ResponseBody::Heartbeat);
            response.protocol_version += 1;
            write_frame(&mut stream, &response).expect("写入响应");
        });
        let result = request(
            addr,
            &Request::new(Action::Heartbeat {
                username: "admin01".into(),
                token: "test-token".into(),
            }),
        );
        assert!(matches!(result, Err(ProtocolError::IncompatibleVersion)));
        server.join().expect("测试服务线程");
    }
}
