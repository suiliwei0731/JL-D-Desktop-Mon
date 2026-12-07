// Veyon WebAPI 客户端（官方接口，见 .agentdocs/architecture/api.md）
// 禁止在日志中输出 connection-uid 与私钥。
use std::time::Duration;

use serde::Deserialize;

use super::VeyonAuthKey;
use super::AUTHKEYS_METHOD_UUID;

#[derive(Debug, thiserror::Error)]
pub enum WebApiError {
    #[error("HTTP {status}: {msg}")]
    Http { status: u16, msg: String },
    #[error("网络不可达: {0}")]
    Net(String),
    #[error("响应解析失败: {0}")]
    Parse(String),
}

impl WebApiError {
    pub fn status(&self) -> Option<u16> {
        match self {
            WebApiError::Http { status, .. } => Some(*status),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostState {
    Online,
    Down,
    /// ping 通但 Veyon 不可达，或响应无法识别
    Unreachable,
}

#[derive(Deserialize)]
struct HostStateResp {
    state: String,
}

#[derive(Deserialize)]
struct AuthResp {
    #[serde(rename = "connection-uid")]
    connection_uid: String,
}

pub struct WebApi {
    client: reqwest::Client,
}

impl WebApi {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(4))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client }
    }

    fn base(ip: &str, port: u16) -> String {
        format!("http://{ip}:{port}")
    }

    /// GET /api/v1/hoststate/<HOST>（无鉴权）
    pub async fn host_state(&self, ip: &str, port: u16) -> Result<HostState, WebApiError> {
        let url = format!("{}/api/v1/hoststate/{}", Self::base(ip, port), ip);
        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| WebApiError::Net(e.to_string()))?;
        let text = resp
            .text()
            .await
            .map_err(|e| WebApiError::Net(e.to_string()))?;
        let body = text.trim();
        if body.eq_ignore_ascii_case("up") {
            return Ok(HostState::Unreachable);
        }
        match serde_json::from_str::<HostStateResp>(body) {
            Ok(r) if r.state.eq_ignore_ascii_case("online") => Ok(HostState::Online),
            Ok(_) => Ok(HostState::Down),
            Err(_) => Ok(HostState::Unreachable),
        }
    }

    /// POST /api/v1/authentication/<HOST>，AuthKeys 方式，返回 connection-uid
    pub async fn authenticate(
        &self,
        ip: &str,
        port: u16,
        key: &VeyonAuthKey,
    ) -> Result<String, WebApiError> {
        let url = format!("{}/api/v1/authentication/{}", Self::base(ip, port), ip);
        let body = serde_json::json!({
            "method": AUTHKEYS_METHOD_UUID,
            "credentials": {
                "keyname": key.keyname,
                "keydata": key.private_key_pem,
            }
        });
        let resp = self
            .client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| WebApiError::Net(e.to_string()))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| WebApiError::Net(e.to_string()))?;
        if !status.is_success() {
            return Err(WebApiError::Http {
                status: status.as_u16(),
                msg: text.trim().to_string(),
            });
        }
        serde_json::from_str::<AuthResp>(&text)
            .map(|a| a.connection_uid)
            .map_err(|e| WebApiError::Parse(e.to_string()))
    }

    /// GET /api/v1/framebuffer（带 Connection-Uid 头），返回 JPEG 字节。
    /// width 为 None 时不传 width 参数，Veyon 返回原始（多屏合并）分辨率。
    pub async fn framebuffer(
        &self,
        ip: &str,
        port: u16,
        connection_uid: &str,
        quality: u32,
        width: Option<u32>,
    ) -> Result<Vec<u8>, WebApiError> {
        let width_param = width.map(|w| format!("&width={w}")).unwrap_or_default();
        let url = format!(
            "{}/api/v1/framebuffer?format=jpeg&quality={quality}{width_param}",
            Self::base(ip, port)
        );
        let resp = self
            .client
            .get(&url)
            .header("Connection-Uid", connection_uid)
            .send()
            .await
            .map_err(|e| WebApiError::Net(e.to_string()))?;
        let status = resp.status();
        if !status.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            return Err(WebApiError::Http {
                status: status.as_u16(),
                msg: msg.trim().to_string(),
            });
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| WebApiError::Net(e.to_string()))?;
        Ok(bytes.to_vec())
    }

    /// DELETE /api/v1/authentication/<HOST>，尽力关闭连接（失败可忽略）
    pub async fn disconnect(&self, ip: &str, port: u16, connection_uid: &str) {
        let url = format!("{}/api/v1/authentication/{}", Self::base(ip, port), ip);
        let _ = self
            .client
            .delete(&url)
            .header("Connection-Uid", connection_uid)
            .send()
            .await;
    }
}
