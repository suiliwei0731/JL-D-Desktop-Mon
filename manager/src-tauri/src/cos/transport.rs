use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION, CONTENT_TYPE, HOST};
use reqwest::Method;

use crate::cos::config::ResolvedConfig;
use crate::cos::signing::{authorization, encode_component, encode_path};
use crate::error::{ManagerError, ManagerResult};

pub struct CosRequest {
    pub method: String,
    pub url: String,
    pub object_key: String,
    pub query: BTreeMap<String, String>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub struct CosResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

pub trait CosTransport: Send + Sync {
    fn send(&self, request: CosRequest) -> ManagerResult<CosResponse>;
}

pub struct ReqwestTransport {
    client: Client,
}

impl ReqwestTransport {
    pub fn new() -> ManagerResult<Self> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()
            .map_err(|_| {
                ManagerError::protocol("COS_CLIENT_INIT", "无法初始化 COS HTTPS 客户端")
            })?;
        Ok(Self { client })
    }
}

impl CosTransport for ReqwestTransport {
    fn send(&self, request: CosRequest) -> ManagerResult<CosResponse> {
        let method = Method::from_bytes(request.method.as_bytes())
            .map_err(|_| ManagerError::protocol("COS_REQUEST", "COS 请求方法无效"))?;
        let mut headers = HeaderMap::new();
        for (name, value) in request.headers {
            let name = HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| ManagerError::protocol("COS_REQUEST", "COS 请求头名称无效"))?;
            let value = HeaderValue::from_str(&value)
                .map_err(|_| ManagerError::protocol("COS_REQUEST", "COS 请求头内容无效"))?;
            headers.insert(name, value);
        }
        let response = self
            .client
            .request(method, request.url)
            .headers(headers)
            .body(request.body)
            .send()
            .map_err(|_| {
                ManagerError::protocol(
                    "COS_NETWORK",
                    "无法连接腾讯云 COS，请检查公网、DNS 与 endpoint",
                )
            })?;
        let status = response.status().as_u16();
        let body = response
            .bytes()
            .map_err(|_| ManagerError::protocol("COS_NETWORK", "读取腾讯云 COS 响应失败"))?;
        Ok(CosResponse {
            status,
            body: body.to_vec(),
        })
    }
}

pub(crate) struct CosClient {
    config: ResolvedConfig,
    transport: Arc<dyn CosTransport>,
}

impl CosClient {
    pub fn new(config: ResolvedConfig, transport: Arc<dyn CosTransport>) -> Self {
        Self { config, transport }
    }

    pub fn prefix(&self) -> &str {
        &self.config.object_prefix
    }

    pub fn get(&self, object_key: &str) -> ManagerResult<Option<Vec<u8>>> {
        let response = self.request("GET", object_key, BTreeMap::new(), Vec::new())?;
        match response.status {
            200 => Ok(Some(response.body)),
            404 => Ok(None),
            status => Err(http_error(status)),
        }
    }

    pub fn put(&self, object_key: &str, payload: Vec<u8>) -> ManagerResult<()> {
        let response = self.request("PUT", object_key, BTreeMap::new(), payload)?;
        if matches!(response.status, 200 | 204) {
            Ok(())
        } else {
            Err(http_error(response.status))
        }
    }

    pub fn delete(&self, object_key: &str) -> ManagerResult<()> {
        let response = self.request("DELETE", object_key, BTreeMap::new(), Vec::new())?;
        if matches!(response.status, 200 | 204 | 404) {
            Ok(())
        } else {
            Err(http_error(response.status))
        }
    }

    pub fn list(&self, query: BTreeMap<String, String>) -> ManagerResult<Vec<u8>> {
        let response = self.request("GET", "", query, Vec::new())?;
        if response.status == 200 {
            Ok(response.body)
        } else {
            Err(http_error(response.status))
        }
    }

    fn request(
        &self,
        method: &str,
        object_key: &str,
        query: BTreeMap<String, String>,
        body: Vec<u8>,
    ) -> ManagerResult<CosResponse> {
        let host = self.config.host();
        let encoded_path = if object_key.is_empty() {
            String::new()
        } else {
            encode_path(object_key)
        };
        let uri_pathname = format!("/{encoded_path}");
        let query_string = query
            .iter()
            .map(|(key, value)| {
                format!(
                    "{}={}",
                    encode_component(&key.to_ascii_lowercase()),
                    encode_component(value)
                )
            })
            .collect::<Vec<_>>()
            .join("&");
        let mut url = format!("https://{host}{uri_pathname}");
        if !query_string.is_empty() {
            url.push('?');
            url.push_str(&query_string);
        }
        let headers = BTreeMap::from([("host".to_owned(), host.clone())]);
        let now = Utc::now().timestamp();
        let key_time = format!("{};{}", now - 60, now + 600);
        let authorization = authorization(
            method,
            &uri_pathname,
            &query,
            &headers,
            &self.config.secret_id,
            &self.config.secret_key,
            &key_time,
        )?;
        let request = CosRequest {
            method: method.to_owned(),
            url,
            object_key: object_key.to_owned(),
            query,
            headers: vec![
                (HOST.as_str().to_owned(), host),
                (AUTHORIZATION.as_str().to_owned(), authorization),
                (
                    CONTENT_TYPE.as_str().to_owned(),
                    "application/octet-stream".to_owned(),
                ),
            ],
            body,
        };
        self.transport.send(request)
    }
}

fn http_error(status: u16) -> ManagerError {
    ManagerError::protocol("COS_HTTP", format!("腾讯云 COS 请求失败（HTTP {status}）"))
}
