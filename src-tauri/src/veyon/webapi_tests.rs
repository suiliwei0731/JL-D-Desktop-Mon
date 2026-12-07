// WebAPI 客户端单测：本地起最小 HTTP 服务，不依赖真实 Veyon。
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use super::webapi::{HostState, WebApi};
use super::VeyonAuthKey;

#[derive(Clone, Copy)]
enum Mode {
    Ok,
    Unauthorized,
}

/// 启动一次性 mock HTTP 服务，返回端口
fn spawn_mock(mode: Mode) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定端口失败");
    let port = listener.local_addr().expect("获取端口失败").port();
    thread::spawn(move || {
        for stream in listener.incoming().take(8) {
            let Ok(mut stream) = stream else { continue };
            let mut buf = [0u8; 4096];
            let Ok(n) = stream.read(&mut buf) else {
                continue;
            };
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let first = req.lines().next().unwrap_or("");
            let mut parts = first.split_whitespace();
            let method = parts.next().unwrap_or("");
            let path = parts.next().unwrap_or("");

            let (status, body) = route(mode, method, path);
            let reason = if status == 200 { "OK" } else { "Unauthorized" };
            let header = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
        }
    });
    port
}

fn route(mode: Mode, method: &str, path: &str) -> (u16, Vec<u8>) {
    if path.starts_with("/api/v1/hoststate") {
        (200, br#"{"state":"online"}"#.to_vec())
    } else if path.starts_with("/api/v1/authentication") && method == "POST" {
        (
            200,
            br#"{"connection-uid":"uid-123","validUntil":0}"#.to_vec(),
        )
    } else if path.starts_with("/api/v1/framebuffer") {
        match mode {
            Mode::Ok => (200, vec![0xFF, 0xD8, 0xFF, 0xD9]),
            Mode::Unauthorized => (401, b"authentication failed".to_vec()),
        }
    } else {
        (404, b"not found".to_vec())
    }
}

fn test_key() -> VeyonAuthKey {
    VeyonAuthKey {
        keyname: "teacher".into(),
        private_key_pem: "-----BEGIN PRIVATE KEY-----\nTEST\n-----END PRIVATE KEY-----".into(),
    }
}

#[tokio::test]
async fn hoststate_online() {
    let port = spawn_mock(Mode::Ok);
    let api = WebApi::new();
    let state = api.host_state("127.0.0.1", port).await.unwrap();
    assert_eq!(state, HostState::Online);
}

#[tokio::test]
async fn authenticate_returns_uid() {
    let port = spawn_mock(Mode::Ok);
    let api = WebApi::new();
    let uid = api
        .authenticate("127.0.0.1", port, &test_key())
        .await
        .unwrap();
    assert_eq!(uid, "uid-123");
}

#[tokio::test]
async fn framebuffer_returns_bytes() {
    let port = spawn_mock(Mode::Ok);
    let api = WebApi::new();
    let bytes = api
        .framebuffer("127.0.0.1", port, "uid-123", 60, Some(480))
        .await
        .unwrap();
    assert_eq!(bytes, vec![0xFF, 0xD8, 0xFF, 0xD9]);
}

#[tokio::test]
async fn framebuffer_401_is_http_error() {
    let port = spawn_mock(Mode::Unauthorized);
    let api = WebApi::new();
    let err = api
        .framebuffer("127.0.0.1", port, "uid-123", 60, Some(480))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(401));
}
