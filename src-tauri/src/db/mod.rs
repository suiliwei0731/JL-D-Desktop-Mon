// 数据库连接与 schema 初始化；连接以 Mutex 托管给 Tauri state
use std::sync::Mutex;

use rusqlite::Connection;

use crate::error::AppError;

pub mod auth_repository;
pub mod repository;
pub mod sync_repository;

pub struct Db(pub Mutex<Connection>);

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS groups (
  group_id       INTEGER PRIMARY KEY AUTOINCREMENT,
  name           TEXT NOT NULL UNIQUE,
  remark         TEXT NOT NULL DEFAULT '',
  entity_version INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS devices (
  device_id   INTEGER PRIMARY KEY AUTOINCREMENT,
  device_name TEXT NOT NULL,
  hostname    TEXT NOT NULL DEFAULT '',
  ip_address  TEXT NOT NULL,
  group_id    INTEGER,
  status      TEXT NOT NULL DEFAULT 'unknown',
  last_seen   TEXT,
  remark      TEXT NOT NULL DEFAULT '',
  entity_version INTEGER NOT NULL DEFAULT 0,
  FOREIGN KEY (group_id) REFERENCES groups(group_id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS alerts (
  alert_id   INTEGER PRIMARY KEY AUTOINCREMENT,
  device_id  INTEGER,
  type       TEXT NOT NULL,
  message    TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_state (
  id                INTEGER PRIMARY KEY CHECK (id = 1),
  server_id         TEXT,
  last_sync_version INTEGER NOT NULL DEFAULT -1
);

CREATE INDEX IF NOT EXISTS idx_devices_group ON devices(group_id);
CREATE INDEX IF NOT EXISTS idx_devices_ip    ON devices(ip_address);
CREATE INDEX IF NOT EXISTS idx_alerts_device ON alerts(device_id);
"#;

/// 数据库文件位于 app_data_dir/livemon.db（Windows: %APPDATA%/io.livemon.workbench）
pub fn db_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, AppError> {
    Ok(crate::paths::data_dir(app)?.join("livemon.db"))
}

pub fn init(app: &tauri::AppHandle) -> Result<Db, AppError> {
    let path = db_path(app)?;
    let conn = Connection::open(&path)?;
    // WAL 提升并发读性能；外键约束开启。
    conn.pragma_update(None, "journal_mode", "WAL").ok();
    init_connection(&conn)?;
    tracing::info!("数据库已初始化: {}", path.display());
    Ok(Db(Mutex::new(conn)))
}

pub(crate) fn init_connection(conn: &Connection) -> Result<(), AppError> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.execute_batch(SCHEMA)?;
    ensure_entity_version(conn, "groups")?;
    ensure_entity_version(conn, "devices")?;
    // 早期草稿的控制台认证服务端已废弃，不能继续保留密码哈希或监听配置。
    conn.execute_batch(
        "DROP TABLE IF EXISTS admin_accounts;
         DELETE FROM settings WHERE key IN (
             'auth.server.enabled', 'auth.server.port', 'auth.client.server_addr'
         );",
    )?;
    repository::ensure_default_settings(conn)?;
    Ok(())
}

/// 旧版设备表无损补充实体版本；已有本地行随后会被管理机快照替换。
fn ensure_entity_version(conn: &Connection, table: &str) -> Result<(), AppError> {
    let sql = format!("PRAGMA table_info({table})");
    let mut stmt = conn.prepare(&sql)?;
    let columns = stmt.query_map([], |row| row.get::<_, String>(1))?;
    let mut found = false;
    for column in columns {
        if column? == "entity_version" {
            found = true;
            break;
        }
    }
    drop(stmt);
    if !found {
        conn.execute(
            &format!("ALTER TABLE {table} ADD COLUMN entity_version INTEGER NOT NULL DEFAULT 0"),
            [],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_tables_gain_entity_version_without_losing_rows() {
        let conn = Connection::open_in_memory().expect("创建内存数据库");
        conn.execute_batch(
            "CREATE TABLE groups(
                group_id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE,
                remark TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE devices(
                device_id INTEGER PRIMARY KEY AUTOINCREMENT,
                device_name TEXT NOT NULL,
                hostname TEXT NOT NULL DEFAULT '',
                ip_address TEXT NOT NULL,
                group_id INTEGER,
                status TEXT NOT NULL DEFAULT 'unknown',
                last_seen TEXT,
                remark TEXT NOT NULL DEFAULT '',
                FOREIGN KEY (group_id) REFERENCES groups(group_id) ON DELETE SET NULL
            );
            CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
            CREATE TABLE admin_accounts(username TEXT PRIMARY KEY, password_hash TEXT NOT NULL);
            INSERT INTO admin_accounts VALUES('old-admin', 'legacy-hash');
            INSERT INTO settings VALUES('auth.server.enabled', 'true');
            INSERT INTO settings VALUES('auth.server.port', '47650');
            INSERT INTO settings VALUES('auth.client.server_addr', '127.0.0.1:47650');
            INSERT INTO settings VALUES('auth.client.manager', '{}');
            INSERT INTO settings VALUES('auth.console_id', 'console-id');
            INSERT INTO groups(group_id, name, remark) VALUES(7, '旧分组', '保留');
            INSERT INTO devices(device_id, device_name, hostname, ip_address, group_id, status, remark)
            VALUES(9, '旧设备', 'old-host', '192.168.1.9', 7, 'online', '保留');",
        )
        .expect("建立旧版数据");

        init_connection(&conn).expect("执行无损迁移");

        let group_version: i64 = conn
            .query_row(
                "SELECT entity_version FROM groups WHERE group_id=7",
                [],
                |row| row.get(0),
            )
            .expect("读取分组版本");
        let device = repository::get_device(&conn, 9).expect("读取迁移后的设备");
        assert_eq!(group_version, 0);
        assert_eq!(device.device_name, "旧设备");
        assert_eq!(device.status, "online");
        assert_eq!(device.entity_version, 0);
        let legacy_tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='admin_accounts'",
                [],
                |row| row.get(0),
            )
            .expect("检查旧认证表");
        let legacy_settings: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM settings WHERE key IN (
                    'auth.server.enabled', 'auth.server.port', 'auth.client.server_addr'
                 )",
                [],
                |row| row.get(0),
            )
            .expect("检查旧认证配置");
        let retained_settings: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM settings WHERE key IN ('auth.client.manager', 'auth.console_id')",
                [],
                |row| row.get(0),
            )
            .expect("检查新认证配置");
        assert_eq!(legacy_tables, 0);
        assert_eq!(legacy_settings, 0);
        assert_eq!(retained_settings, 2);
        assert!(sync_repository::position(&conn)
            .expect("读取同步位置")
            .is_none());
    }
}
