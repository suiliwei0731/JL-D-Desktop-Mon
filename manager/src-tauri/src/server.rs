use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::thread;

use livemon_protocol::wire::{configure_timeouts, read_frame, write_frame};
use livemon_protocol::{
    Request, Response, DEFAULT_DISCOVERY_PORT, DEFAULT_TCP_PORT, NETWORK_TIMEOUT,
};

use crate::auth::AuthService;
use crate::discovery;
use crate::models::ManagerStatus;

pub fn start(auth: Arc<AuthService>, status: Arc<Mutex<ManagerStatus>>) {
    start_tcp(auth.clone(), status.clone());
    start_udp(auth, status);
}

fn start_tcp(auth: Arc<AuthService>, status: Arc<Mutex<ManagerStatus>>) {
    let listener = match TcpListener::bind(("0.0.0.0", DEFAULT_TCP_PORT)) {
        Ok(listener) => listener,
        Err(error) => {
            update_status(&status, |state| {
                state.tcp_running = false;
                state.tcp_addr = format!("0.0.0.0:{DEFAULT_TCP_PORT}");
                state.tcp_error = Some(format!("无法监听 TCP {DEFAULT_TCP_PORT}: {error}"));
            });
            return;
        }
    };
    let listen_addr = listener
        .local_addr()
        .map(|address| address.to_string())
        .unwrap_or_else(|_| format!("0.0.0.0:{DEFAULT_TCP_PORT}"));
    update_status(&status, |state| {
        state.tcp_running = true;
        state.tcp_addr = listen_addr.clone();
        state.tcp_error = None;
    });
    let thread_status = status.clone();
    let spawn_result = thread::Builder::new()
        .name("manager-tcp".to_owned())
        .spawn(move || tcp_accept_loop(listener, auth, thread_status));
    if let Err(error) = spawn_result {
        update_status(&status, |state| {
            state.tcp_running = false;
            state.tcp_error = Some(format!("无法启动 TCP 服务线程: {error}"));
        });
    }
}

fn tcp_accept_loop(
    listener: TcpListener,
    auth: Arc<AuthService>,
    status: Arc<Mutex<ManagerStatus>>,
) {
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let connection_auth = auth.clone();
                if let Err(error) = thread::Builder::new()
                    .name("manager-connection".to_owned())
                    .spawn(move || handle_connection(stream, connection_auth))
                {
                    tracing::warn!("无法创建连接处理线程: {error}");
                }
            }
            Err(error) => {
                update_status(&status, |state| {
                    state.tcp_running = false;
                    state.tcp_error = Some(format!("TCP 服务已停止: {error}"));
                });
                break;
            }
        }
    }
}

fn handle_connection(mut stream: TcpStream, auth: Arc<AuthService>) {
    if configure_timeouts(&stream, NETWORK_TIMEOUT).is_err() {
        return;
    }
    let server_addr = match stream.local_addr() {
        Ok(address) => address.to_string(),
        Err(_) => {
            let _ = write_frame(
                &mut stream,
                &Response::error("INTERNAL_ERROR", "无法确定管理机连接地址"),
            );
            return;
        }
    };
    let request: Request = match read_frame(&mut stream) {
        Ok(request) => request,
        Err(_) => return,
    };
    let response = auth.handle_request(request, server_addr);
    let _ = write_frame(&mut stream, &response);
}

fn start_udp(auth: Arc<AuthService>, status: Arc<Mutex<ManagerStatus>>) {
    let socket = match UdpSocket::bind(("0.0.0.0", DEFAULT_DISCOVERY_PORT)) {
        Ok(socket) => socket,
        Err(error) => {
            update_status(&status, |state| {
                state.udp_running = false;
                state.udp_addr = format!("0.0.0.0:{DEFAULT_DISCOVERY_PORT}");
                state.udp_error = Some(format!("无法监听 UDP {DEFAULT_DISCOVERY_PORT}: {error}"));
            });
            return;
        }
    };
    let listen_addr = socket
        .local_addr()
        .map(|address| address.to_string())
        .unwrap_or_else(|_| format!("0.0.0.0:{DEFAULT_DISCOVERY_PORT}"));
    update_status(&status, |state| {
        state.udp_running = true;
        state.udp_addr = listen_addr.clone();
        state.udp_error = None;
    });
    let thread_status = status.clone();
    let spawn_result = thread::Builder::new()
        .name("manager-discovery".to_owned())
        .spawn(move || udp_response_loop(socket, auth, thread_status));
    if let Err(error) = spawn_result {
        update_status(&status, |state| {
            state.udp_running = false;
            state.udp_error = Some(format!("无法启动 UDP 服务线程: {error}"));
        });
    }
}

fn udp_response_loop(socket: UdpSocket, auth: Arc<AuthService>, status: Arc<Mutex<ManagerStatus>>) {
    let mut buffer = [0_u8; 2048];
    loop {
        let (length, peer) = match socket.recv_from(&mut buffer) {
            Ok(received) => received,
            Err(error) => {
                update_status(&status, |state| {
                    state.udp_running = false;
                    state.udp_error = Some(format!("UDP 发现服务已停止: {error}"));
                });
                break;
            }
        };
        let tcp_addr = match discovery::response_tcp_addr(peer, DEFAULT_TCP_PORT) {
            Ok(address) => address,
            Err(_) => continue,
        };
        let response =
            match discovery::build_response(&buffer[..length], auth.server_id(), tcp_addr) {
                Ok(response) => response,
                Err(_) => continue,
            };
        let _ = socket.send_to(&response, peer);
    }
}

fn update_status(status: &Mutex<ManagerStatus>, update: impl FnOnce(&mut ManagerStatus)) {
    if let Ok(mut state) = status.lock() {
        update(&mut state);
    }
}
