use std::path::Path;
use std::time::Duration;

use livemon_protocol::{InitialAdminAccount, SCHEMA_VERSION};
use rusqlite::{Connection, OptionalExtension};

use crate::credentials::{generate_initial_password, generate_server_id, hash_password};
use crate::error::ManagerResult;

pub struct InitializedDatabase {
    pub connection: Connection,
    pub server_id: String,
    pub initial_accounts: Vec<InitialAdminAccount>,
}

pub fn initialize(path: &Path) -> ManagerResult<InitializedDatabase> {
    let mut connection = Connection::open(path)?;
    connection.busy_timeout(Duration::from_secs(3))?;
    connection.execute_batch(
        "PRAGMA foreign_keys = ON;
        CREATE TABLE IF NOT EXISTS manager_meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS admin_accounts (
            username TEXT PRIMARY KEY,
            password_hash TEXT NOT NULL,
            must_change_password INTEGER NOT NULL DEFAULT 1,
            enabled INTEGER NOT NULL DEFAULT 1,
            session_token_hash TEXT,
            session_console_id TEXT,
            session_expires_at INTEGER
        );
        CREATE TABLE IF NOT EXISTS groups (
            group_id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            remark TEXT NOT NULL,
            entity_version INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS devices (
            device_id INTEGER PRIMARY KEY AUTOINCREMENT,
            device_name TEXT NOT NULL,
            hostname TEXT NOT NULL,
            ip_address TEXT NOT NULL,
            group_id INTEGER REFERENCES groups(group_id),
            remark TEXT NOT NULL,
            entity_version INTEGER NOT NULL DEFAULT 1
        );
        CREATE TABLE IF NOT EXISTS sync_meta (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            server_version INTEGER NOT NULL,
            schema_version INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS operation_log (
            operation_id TEXT NOT NULL UNIQUE,
            server_version INTEGER NOT NULL UNIQUE,
            actor_username TEXT NOT NULL,
            console_id TEXT NOT NULL,
            operation_type TEXT NOT NULL,
            entity_id TEXT NOT NULL,
            before_json TEXT NOT NULL,
            after_json TEXT NOT NULL,
            changes_json TEXT NOT NULL,
            result_json TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_devices_group ON devices(group_id);
        CREATE UNIQUE INDEX IF NOT EXISTS idx_groups_name_nocase
            ON groups(name COLLATE NOCASE);
        CREATE TABLE IF NOT EXISTS cos_config (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            secret_id TEXT NOT NULL,
            secret_id_dpapi BLOB,
            secret_key_dpapi BLOB NOT NULL,
            bucket TEXT NOT NULL,
            region TEXT NOT NULL,
            endpoint TEXT,
            object_prefix TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS cos_state (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            worker_paused INTEGER NOT NULL DEFAULT 0,
            switch_active INTEGER NOT NULL DEFAULT 0,
            switch_baseline_version INTEGER,
            switch_manifest_json TEXT,
            last_success_version INTEGER,
            last_success_at TEXT,
            last_error TEXT
        );
        CREATE TABLE IF NOT EXISTS cos_outbox (
            outbox_id INTEGER PRIMARY KEY AUTOINCREMENT,
            object_type TEXT NOT NULL CHECK (object_type IN ('log_segment', 'snapshot')),
            first_version INTEGER NOT NULL,
            last_version INTEGER NOT NULL,
            object_key TEXT NOT NULL UNIQUE,
            payload BLOB NOT NULL,
            retry_count INTEGER NOT NULL DEFAULT 0,
            next_retry_at INTEGER NOT NULL DEFAULT 0,
            last_error TEXT,
            created_at TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_cos_outbox_order
            ON cos_outbox(outbox_id, next_retry_at);
        CREATE TABLE IF NOT EXISTS cos_snapshots (
            object_key TEXT PRIMARY KEY,
            server_version INTEGER NOT NULL,
            created_at TEXT NOT NULL
        );",
    )?;

    let has_secret_id_dpapi = connection.query_row(
        "SELECT EXISTS(
            SELECT 1 FROM pragma_table_info('cos_config') WHERE name = 'secret_id_dpapi'
        )",
        [],
        |row| row.get::<_, i64>(0),
    )? != 0;
    if !has_secret_id_dpapi {
        connection.execute("ALTER TABLE cos_config ADD COLUMN secret_id_dpapi BLOB", [])?;
    }

    // 标识与预置账号在同一事务提交，避免中途失败造成半初始化状态。
    let transaction = connection.transaction()?;
    let existing_id: Option<String> = transaction
        .query_row(
            "SELECT value FROM manager_meta WHERE key = 'server_id'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let server_id = match existing_id {
        Some(value) if !value.is_empty() => value,
        _ => {
            let value = generate_server_id()?;
            transaction.execute(
                "INSERT INTO manager_meta (key, value) VALUES ('server_id', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [&value],
            )?;
            value
        }
    };

    let account_count: i64 =
        transaction.query_row("SELECT COUNT(*) FROM admin_accounts", [], |row| row.get(0))?;
    let mut initial_accounts = Vec::new();
    if account_count == 0 {
        for index in 1..=10 {
            let username = format!("admin{index:02}");
            let password = generate_initial_password()?;
            let password_hash = hash_password(&password)?;
            transaction.execute(
                "INSERT INTO admin_accounts (
                    username, password_hash, must_change_password, enabled
                 ) VALUES (?1, ?2, 1, 1)",
                [&username, &password_hash],
            )?;
            initial_accounts.push(InitialAdminAccount { username, password });
        }
    }
    transaction.execute(
        "INSERT OR IGNORE INTO sync_meta (id, server_version, schema_version)
         VALUES (1, 0, ?1)",
        [i64::from(SCHEMA_VERSION)],
    )?;
    transaction.execute(
        "INSERT OR IGNORE INTO cos_state (id, worker_paused, switch_active)
         VALUES (1, 0, 0)",
        [],
    )?;
    transaction.commit()?;

    Ok(InitializedDatabase {
        connection,
        server_id,
        initial_accounts,
    })
}
