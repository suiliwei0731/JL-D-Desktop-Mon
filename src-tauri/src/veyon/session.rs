// 单机监控会话：同一时间只允许一个 Veyon 原生远程窗口
use std::process::Child;
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

/// 会话状态，前端通过 `device_session_status` 或 `veyon://session` 事件获取
#[derive(Debug, Clone, Serialize)]
pub struct SessionStatus {
    pub active: bool,
    pub device_id: Option<i64>,
}

/// 记录当前打开中的单机监控设备 ID
pub struct SessionState(Mutex<Option<i64>>);

impl Default for SessionState {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionState {
    pub fn new() -> Self {
        Self(Mutex::new(None))
    }

    pub fn status(&self) -> SessionStatus {
        match self.0.lock() {
            Ok(guard) => SessionStatus { active: guard.is_some(), device_id: *guard },
            Err(_) => SessionStatus { active: false, device_id: None },
        }
    }

    /// 登记新会话；已有会话时返回其设备 ID
    pub fn begin(&self, device_id: i64) -> Result<(), Option<i64>> {
        let mut guard = self.0.lock().map_err(|_| None)?;
        if let Some(current) = *guard {
            return Err(Some(current));
        }
        *guard = Some(device_id);
        Ok(())
    }

    /// 仅在仍是该设备的会话时清理，避免误清新会话
    pub fn end(&self, device_id: i64) {
        if let Ok(mut guard) = self.0.lock() {
            if *guard == Some(device_id) {
                *guard = None;
            }
        }
    }
}

/// 监听远程窗口进程退出，清理会话并通知前端解除锁定
pub fn watch_exit(app: AppHandle, mut child: Child, device_id: i64) {
    std::thread::spawn(move || {
        let _ = child.wait();
        app.state::<SessionState>().end(device_id);
        let _ = app.emit(
            "veyon://session",
            SessionStatus { active: false, device_id: Some(device_id) },
        );
    });
}

/// 通知前端会话已开始
pub fn emit_started(app: &AppHandle, device_id: i64) {
    let _ = app.emit(
        "veyon://session",
        SessionStatus { active: true, device_id: Some(device_id) },
    );
}
