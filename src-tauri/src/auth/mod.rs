// 控制台认证状态：令牌只在 Rust 内存，心跳失效时统一停止监控资源。
pub mod client;
pub mod discovery;

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use livemon_protocol::{AuthSessionInfo, IssuedSession, HEARTBEAT_INTERVAL, SESSION_TTL_SECS};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::db::{auth_repository, Db};
use crate::error::AppError;
use crate::sync::SyncState;
use crate::veyon::{poller, stream::StreamState};

#[derive(Clone)]
pub(crate) struct ClientSession {
    pub info: AuthSessionInfo,
    pub token: String,
}

impl ClientSession {
    pub fn addr(&self) -> Result<SocketAddr, AppError> {
        discovery::validate_server_addr(&self.info.server_addr)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthExpired {
    pub code: String,
    pub message: String,
}

struct AuthInner {
    session: Mutex<Option<ClientSession>>,
    generation: AtomicU64,
    console_id: String,
}

#[derive(Clone)]
pub struct AuthState {
    inner: Arc<AuthInner>,
}

impl AuthState {
    pub fn new(console_id: String) -> Self {
        Self {
            inner: Arc::new(AuthInner {
                session: Mutex::new(None),
                generation: AtomicU64::new(0),
                console_id,
            }),
        }
    }

    pub fn console_id(&self) -> &str {
        &self.inner.console_id
    }

    pub fn session_info(&self) -> Option<AuthSessionInfo> {
        self.inner
            .session
            .lock()
            .ok()
            .and_then(|session| session.as_ref().map(|session| session.info.clone()))
    }

    pub fn require(&self) -> Result<ClientSession, AppError> {
        self.inner
            .session
            .lock()
            .map_err(|_| AppError::auth("AUTH_REQUIRED", "登录状态不可用，请重新登录"))?
            .clone()
            .ok_or_else(|| AppError::auth("AUTH_REQUIRED", "请先登录管理员账号"))
    }

    pub(crate) fn require_with_generation(&self) -> Result<(u64, ClientSession), AppError> {
        let session = self
            .inner
            .session
            .lock()
            .map_err(|_| AppError::auth("AUTH_REQUIRED", "登录状态不可用，请重新登录"))?;
        let generation = self.inner.generation.load(Ordering::SeqCst);
        let session = session
            .clone()
            .ok_or_else(|| AppError::auth("AUTH_REQUIRED", "请先登录管理员账号"))?;
        Ok((generation, session))
    }

    /// 在会话锁内应用缓存，确保旧会话的迟到响应不会写入新会话。
    pub(crate) fn run_if_current<T>(
        &self,
        generation: u64,
        token: &str,
        operation: impl FnOnce() -> T,
    ) -> Option<T> {
        let session = self.inner.session.lock().ok()?;
        if self.inner.generation.load(Ordering::SeqCst) != generation {
            return None;
        }
        let current = session.as_ref()?;
        if current.token != token {
            return None;
        }
        Some(operation())
    }

    /// 原子替换旧会话并启动独立心跳世代，旧线程不得误清新会话。
    pub fn establish(
        &self,
        app: &AppHandle,
        issued: IssuedSession,
    ) -> Result<AuthSessionInfo, AppError> {
        if issued.token.is_empty() {
            return Err(AppError::auth("PROTOCOL_ERROR", "管理机返回了空会话令牌"));
        }
        let session = ClientSession {
            info: issued.info,
            token: issued.token,
        };
        let info = session.info.clone();
        let generation = {
            let mut slot = self
                .inner
                .session
                .lock()
                .map_err(|_| AppError::auth("AUTH_REQUIRED", "无法保存登录会话"))?;
            let generation = self.inner.generation.fetch_add(1, Ordering::SeqCst) + 1;
            *slot = Some(session);
            generation
        };
        let startup = self
            .spawn_heartbeat(app.clone(), generation)
            .and_then(|_| app.state::<SyncState>().start(app.clone(), generation));
        if let Err(error) = startup {
            if let Ok(mut slot) = self.inner.session.lock() {
                if self.inner.generation.load(Ordering::SeqCst) == generation {
                    slot.take();
                    self.inner.generation.fetch_add(1, Ordering::SeqCst);
                }
            }
            return Err(error);
        }
        poller::start(app.clone(), &app.state::<poller::PollControl>());
        Ok(info)
    }

    /// 本地退出不依赖管理机可达；网络请求失败也必须释放全部监控资源。
    pub fn logout(&self, app: &AppHandle) {
        let session = {
            let Ok(mut slot) = self.inner.session.lock() else {
                stop_monitoring(app);
                return;
            };
            self.inner.generation.fetch_add(1, Ordering::SeqCst);
            slot.take()
        };
        app.state::<SyncState>().stop();
        if let Some(session) = session {
            if let Ok(addr) = session.addr() {
                let _ = client::logout(addr, &session.info.username, &session.token);
            }
        }
        stop_monitoring(app);
    }

    fn spawn_heartbeat(&self, app: AppHandle, generation: u64) -> Result<(), AppError> {
        let state = self.clone();
        thread::Builder::new()
            .name("livemon-auth-heartbeat".into())
            .spawn(move || state.heartbeat_loop(app, generation))
            .map_err(|e| AppError::Io(format!("创建认证心跳线程失败: {e}")))?;
        Ok(())
    }

    fn heartbeat_loop(&self, app: AppHandle, generation: u64) {
        let mut unavailable_since: Option<Instant> = None;
        loop {
            thread::sleep(HEARTBEAT_INTERVAL);
            let Some(session) = self.current_session(generation) else {
                return;
            };
            let Ok(addr) = session.addr() else {
                self.expire(
                    &app,
                    generation,
                    "AUTH_REQUIRED",
                    "管理机地址失效，请重新登录",
                );
                return;
            };
            match client::heartbeat_at(addr, &session.info.username, &session.token) {
                Ok(()) => unavailable_since = None,
                Err(error) if error.code() == "MANAGER_UNAVAILABLE" => {
                    let since = unavailable_since.get_or_insert_with(Instant::now);
                    self.try_rediscover(&app, generation);
                    if since.elapsed() >= std::time::Duration::from_secs(SESSION_TTL_SECS as u64) {
                        self.expire(
                            &app,
                            generation,
                            "MANAGER_UNAVAILABLE",
                            "与后台管理机失联，请确认管理机已启动后重新登录",
                        );
                        return;
                    }
                }
                Err(error) => {
                    let message = if error.code() == "SESSION_REPLACED" {
                        "账号已在其他设备登录，本端已退出监控".to_string()
                    } else {
                        error.to_string()
                    };
                    self.expire(&app, generation, error.code(), &message);
                    return;
                }
            }
        }
    }

    pub(crate) fn current_session(&self, generation: u64) -> Option<ClientSession> {
        let session = self.inner.session.lock().ok()?;
        if self.inner.generation.load(Ordering::SeqCst) != generation {
            return None;
        }
        session.clone()
    }

    fn try_rediscover(&self, app: &AppHandle, generation: u64) {
        let config = {
            let db = app.state::<Db>();
            let Ok(conn) = db.0.lock() else {
                return;
            };
            auth_repository::client_config(&conn).ok()
        };
        let Some(config) = config else {
            return;
        };
        let Ok(info) = discovery::discover(&config) else {
            return;
        };
        let Ok(mut slot) = self.inner.session.lock() else {
            return;
        };
        if self.inner.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        let Some(session) = slot.as_mut() else {
            return;
        };
        if session.info.server_id != info.server_id {
            return;
        }
        session.info.server_addr = info.tcp_addr.to_string();
        session.info.server_id = info.server_id.clone();
        drop(slot);
        if let Ok(conn) = app.state::<Db>().0.lock() {
            let _ = auth_repository::save_client_config(
                &conn,
                &livemon_protocol::AuthClientConfig {
                    server_id: Some(info.server_id),
                    server_addr: Some(info.tcp_addr.to_string()),
                },
            );
        }
    }

    fn expire(&self, app: &AppHandle, generation: u64, code: &str, message: &str) {
        {
            let Ok(mut slot) = self.inner.session.lock() else {
                return;
            };
            if self.inner.generation.load(Ordering::SeqCst) != generation {
                return;
            }
            if slot.take().is_none() {
                return;
            }
            self.inner.generation.fetch_add(1, Ordering::SeqCst);
        }
        stop_monitoring(app);
        let _ = app.emit(
            "auth://expired",
            AuthExpired {
                code: code.to_string(),
                message: message.to_string(),
            },
        );
    }
}

fn stop_monitoring(app: &AppHandle) {
    app.state::<SyncState>().stop();
    let stream = app.state::<StreamState>();
    stream.stop();
    let ctl = app.state::<poller::PollControl>();
    poller::stop(&ctl);
    ctl.set_paused(false);
    ctl.set_view(Vec::new(), 30);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_state_requires_login_and_has_stable_console_id() {
        let state = AuthState::new("console-test".into());
        assert_eq!(state.console_id(), "console-test");
        assert!(state.session_info().is_none());
        let error = match state.require() {
            Err(error) => error,
            Ok(_) => panic!("未登录必须拒绝"),
        };
        assert_eq!(error.code(), "AUTH_REQUIRED");
    }
}
