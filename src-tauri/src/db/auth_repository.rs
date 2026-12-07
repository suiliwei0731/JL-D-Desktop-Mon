// 控制台只持久化管理机身份、地址和本机控制台标识；账号及会话令牌不落盘。
use base64::Engine as _;
use livemon_protocol::AuthClientConfig;
use rand::{rngs::OsRng, RngCore};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppError;

const CLIENT_CONFIG_KEY: &str = "auth.client.manager";
const CONSOLE_ID_KEY: &str = "auth.console_id";

pub fn client_config(conn: &Connection) -> Result<AuthClientConfig, AppError> {
    let value = get_value(conn, CLIENT_CONFIG_KEY)?;
    match value {
        Some(value) => serde_json::from_str(&value)
            .map_err(|e| AppError::Db(format!("解析管理机发现配置失败: {e}"))),
        None => Ok(AuthClientConfig::default()),
    }
}

pub fn save_client_config(conn: &Connection, config: &AuthClientConfig) -> Result<(), AppError> {
    let value = serde_json::to_string(config)
        .map_err(|e| AppError::Db(format!("序列化管理机发现配置失败: {e}")))?;
    set_value(conn, CLIENT_CONFIG_KEY, &value)
}

pub fn load_or_create_console_id(conn: &Connection) -> Result<String, AppError> {
    if let Some(id) = get_value(conn, CONSOLE_ID_KEY)? {
        if id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(id);
        }
    }
    let mut bytes = [0_u8; 16];
    OsRng.fill_bytes(&mut bytes);
    let id = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join("");
    set_value(conn, CONSOLE_ID_KEY, &id)?;
    Ok(id)
}

pub fn random_nonce() -> String {
    let mut bytes = [0_u8; 18];
    OsRng.fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn get_value(conn: &Connection, key: &str) -> Result<Option<String>, AppError> {
    conn.query_row(
        "SELECT value FROM settings WHERE key=?1",
        params![key],
        |row| row.get(0),
    )
    .optional()
    .map_err(AppError::from)
}

fn set_value(conn: &Connection, key: &str, value: &str) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO settings(key, value) VALUES(?1, ?2) \
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_identity_and_manager_config_are_persistent() {
        let conn = Connection::open_in_memory().expect("创建内存数据库");
        conn.execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL)")
            .expect("创建设置表");
        assert_eq!(
            client_config(&conn).expect("默认配置"),
            AuthClientConfig::default()
        );

        let first = load_or_create_console_id(&conn).expect("生成控制台标识");
        let second = load_or_create_console_id(&conn).expect("复用控制台标识");
        assert_eq!(first, second);
        assert_eq!(first.len(), 32);

        let config = AuthClientConfig {
            server_id: Some("test-server".into()),
            server_addr: Some("192.168.1.20:47650".into()),
        };
        save_client_config(&conn, &config).expect("保存管理机配置");
        assert_eq!(client_config(&conn).expect("读取管理机配置"), config);
    }
}
