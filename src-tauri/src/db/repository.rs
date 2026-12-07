// SQLite 仓库层：纯同步 CRUD，不感知 Tauri；由 commands 层调用
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppError;
use crate::models::{Alert, Device, Group, Settings};

fn row_to_device(r: &rusqlite::Row<'_>) -> rusqlite::Result<Device> {
    Ok(Device {
        device_id: r.get(0)?,
        device_name: r.get(1)?,
        hostname: r.get(2)?,
        ip_address: r.get(3)?,
        group_id: r.get(4)?,
        status: r.get(5)?,
        last_seen: r.get(6)?,
        remark: r.get(7)?,
        entity_version: r.get(8)?,
    })
}

const DEVICE_COLS: &str = "device_id, device_name, hostname, ip_address, group_id, status, last_seen, remark, entity_version";

pub fn list_devices(conn: &Connection) -> Result<Vec<Device>, AppError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {DEVICE_COLS} FROM devices ORDER BY device_id DESC"
    ))?;
    let rows = stmt.query_map([], row_to_device)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_device(conn: &Connection, id: i64) -> Result<Device, AppError> {
    conn.query_row(
        &format!("SELECT {DEVICE_COLS} FROM devices WHERE device_id = ?1"),
        params![id],
        row_to_device,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("设备 {id}")))
}

fn row_to_group(row: &rusqlite::Row<'_>) -> rusqlite::Result<Group> {
    Ok(Group {
        group_id: row.get(0)?,
        name: row.get(1)?,
        remark: row.get(2)?,
        entity_version: row.get(3)?,
    })
}

pub fn list_groups(conn: &Connection) -> Result<Vec<Group>, AppError> {
    let mut stmt = conn.prepare(
        "SELECT group_id, name, remark, entity_version FROM groups ORDER BY group_id ASC",
    )?;
    let rows = stmt.query_map([], row_to_group)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn get_group(conn: &Connection, id: i64) -> Result<Group, AppError> {
    conn.query_row(
        "SELECT group_id, name, remark, entity_version FROM groups WHERE group_id=?1",
        params![id],
        row_to_group,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("分组 {id}")))
}

pub fn list_alerts(conn: &Connection) -> Result<Vec<Alert>, AppError> {
    let mut stmt = conn.prepare(
        "SELECT a.alert_id, a.device_id, d.device_name, a.type, a.message, a.created_at \
         FROM alerts a LEFT JOIN devices d ON d.device_id = a.device_id \
         ORDER BY a.alert_id DESC LIMIT 200",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Alert {
            alert_id: r.get(0)?,
            device_id: r.get(1)?,
            device_name: r.get(2)?,
            alert_type: r.get(3)?,
            message: r.get(4)?,
            created_at: r.get(5)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn create_alert(
    conn: &Connection,
    device_id: Option<i64>,
    alert_type: &str,
    message: &str,
) -> Result<Alert, AppError> {
    let created_at = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO alerts(device_id, type, message, created_at) VALUES(?1, ?2, ?3, ?4)",
        params![device_id, alert_type, message, created_at],
    )?;
    let id = conn.last_insert_rowid();
    conn.query_row(
        "SELECT a.alert_id, a.device_id, d.device_name, a.type, a.message, a.created_at \
         FROM alerts a LEFT JOIN devices d ON d.device_id = a.device_id WHERE a.alert_id=?1",
        params![id],
        |r| {
            Ok(Alert {
                alert_id: r.get(0)?,
                device_id: r.get(1)?,
                device_name: r.get(2)?,
                alert_type: r.get(3)?,
                message: r.get(4)?,
                created_at: r.get(5)?,
            })
        },
    )
    .map_err(AppError::from)
}

pub fn ensure_default_settings(conn: &Connection) -> Result<(), AppError> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM settings WHERE key='main'", [], |r| {
        r.get(0)
    })?;
    if count == 0 {
        let json = serde_json::to_string(&Settings::default())
            .map_err(|e| AppError::Db(format!("序列化默认配置失败: {e}")))?;
        conn.execute(
            "INSERT INTO settings(key, value) VALUES('main', ?1)",
            params![json],
        )?;
    }
    Ok(())
}

pub fn get_settings(conn: &Connection) -> Result<Settings, AppError> {
    let val: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key='main'", [], |r| {
            r.get(0)
        })
        .optional()?;
    match val {
        Some(s) => serde_json::from_str(&s).map_err(|e| AppError::Db(format!("解析配置失败: {e}"))),
        None => {
            ensure_default_settings(conn)?;
            get_settings(conn)
        }
    }
}

pub fn set_settings(conn: &Connection, s: &Settings) -> Result<Settings, AppError> {
    let json =
        serde_json::to_string(s).map_err(|e| AppError::Db(format!("序列化配置失败: {e}")))?;
    conn.execute(
        "INSERT INTO settings(key, value) VALUES('main', ?1) \
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![json],
    )?;
    Ok(s.clone())
}
