// 同步与写入的 TCP 客户端；写操作只在网络结果不确定时按原操作 ID 重试一次。
use std::net::SocketAddr;

use livemon_protocol::wire::{self, ProtocolError};
use livemon_protocol::{Action, Request, ResponseBody, Snapshot, SyncBatch, WriteResult};

use crate::auth::{client::map_protocol_error, ClientSession};
use crate::error::AppError;

pub fn snapshot(addr: SocketAddr, session: &ClientSession) -> Result<Snapshot, AppError> {
    let response = wire::request(
        addr,
        &Request::new(Action::SyncSnapshot {
            username: session.info.username.clone(),
            token: session.token.clone(),
        }),
    )
    .map_err(map_protocol_error)?;
    let ResponseBody::Snapshot { snapshot } = response.body else {
        return Err(protocol_error("管理机返回了错误的快照响应"));
    };
    Ok(snapshot)
}

pub fn since(
    addr: SocketAddr,
    session: &ClientSession,
    since_version: i64,
    limit: usize,
) -> Result<SyncBatch, AppError> {
    let response = wire::request(
        addr,
        &Request::new(Action::SyncSince {
            username: session.info.username.clone(),
            token: session.token.clone(),
            since_version,
            limit,
        }),
    )
    .map_err(map_protocol_error)?;
    let ResponseBody::Sync { batch } = response.body else {
        return Err(protocol_error("管理机返回了错误的增量响应"));
    };
    Ok(batch)
}

pub fn write(addr: SocketAddr, action: Action) -> Result<WriteResult, AppError> {
    let request = Request::new(action);
    let response = match wire::request(addr, &request) {
        Err(error) if network_outcome_unknown(&error) => wire::request(addr, &request),
        result => result,
    }
    .map_err(map_protocol_error)?;
    let ResponseBody::Write { result } = response.body else {
        return Err(protocol_error("管理机返回了错误的写入响应"));
    };
    Ok(result)
}

fn network_outcome_unknown(error: &ProtocolError) -> bool {
    matches!(
        error,
        ProtocolError::Io(_) | ProtocolError::Json(_) | ProtocolError::InvalidLength
    )
}

fn protocol_error(message: &str) -> AppError {
    AppError::auth("PROTOCOL_ERROR", message)
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use livemon_protocol::wire::{read_frame, write_frame};
    use livemon_protocol::{DeviceInput, Response};

    use super::*;

    #[test]
    fn uncertain_write_retries_with_same_operation_id() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("绑定测试服务");
        let addr = listener.local_addr().expect("读取测试地址");
        let server = thread::spawn(move || {
            let (mut first, _) = listener.accept().expect("接收首次请求");
            let first_request: Request = read_frame(&mut first).expect("读取首次请求");
            let first_operation_id = match &first_request.action {
                Action::DeviceCreate { operation_id, .. } => operation_id.clone(),
                _ => panic!("请求类型不匹配"),
            };
            // 不写响应直接断开，模拟管理机已收到请求但提交结果未知。
            drop(first);

            let (mut second, _) = listener.accept().expect("接收重试请求");
            let second_request: Request = read_frame(&mut second).expect("读取重试请求");
            let second_operation_id = match &second_request.action {
                Action::DeviceCreate { operation_id, .. } => operation_id.clone(),
                _ => panic!("重试请求类型不匹配"),
            };
            assert_eq!(first_operation_id, second_operation_id);
            write_frame(
                &mut second,
                &Response::new(ResponseBody::Write {
                    result: WriteResult {
                        server_version: 7,
                        operation: None,
                        imported_count: 0,
                        skipped_count: 0,
                    },
                }),
            )
            .expect("返回首次提交结果");
        });

        let result = write(
            addr,
            Action::DeviceCreate {
                username: "admin01".into(),
                token: "test-token".into(),
                operation_id: "operation-test".into(),
                input: DeviceInput {
                    device_name: "测试设备".into(),
                    hostname: "host-test".into(),
                    ip_address: "192.168.1.10".into(),
                    group_id: None,
                    remark: String::new(),
                },
            },
        )
        .expect("重试获得提交结果");

        assert_eq!(result.server_version, 7);
        server.join().expect("结束测试服务");
    }
}
