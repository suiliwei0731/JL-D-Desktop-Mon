// 数据库连接与 schema 初始化；连接以 Mutex 托管给 Tauri state
use std::sync::Mutex;

use rusqlite::Connection;

use crate::error::AppError;

pub mod repository;

pub struct Db(pub Mutex<Connection>);

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS groups (
  group_id INTEGER PRIMARY KEY AUTOINCREMENT,
  name     TEXT NOT NULL UNIQUE,
  remark   TEXT NOT NULL DEFAULT ''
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
    // WAL 提升并发读性能；外键约束开启
    conn.pragma_update(None, "journal_mode", "WAL").ok();
    conn.pragma_update(None, "foreign_keys", "ON").ok();
    conn.execute_batch(SCHEMA)?;
    repository::ensure_default_settings(&conn)?;
    tracing::info!("数据库已初始化: {}", path.display());
    Ok(Db(Mutex::new(conn)))
}
