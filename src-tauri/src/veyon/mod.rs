// Veyon 适配层：环境检测、CLI、WebAPI、凭证、轮询、单机推流
pub mod cli;
pub mod detect;
pub mod poller;
pub mod rfb;
pub mod secret;
pub mod stream;
pub mod webapi;

#[cfg(test)]
mod webapi_tests;

use serde::{Deserialize, Serialize};

/// AuthKeys 认证方式 UUID（Veyon 全版本支持）
pub const AUTHKEYS_METHOD_UUID: &str = "0c69b301-81b4-42d6-8fae-128cdd113314";

/// 管理端持有的 AuthKeys 凭据；私钥仅存于主进程内存与 DPAPI 加密文件
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VeyonAuthKey {
    pub keyname: String,
    pub private_key_pem: String,
}
