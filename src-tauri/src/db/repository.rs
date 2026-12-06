// SQLite 仓库层：纯同步 CRUD，不感知 Tauri；由 commands 层调用
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppError;
use crate::models::{Alert, Device, DeviceInput, Group, GroupInput, Settings};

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
    })
}

const DEVICE_COLS: &str =
    "device_id, device_name, hostname, ip_address, group_id, status, last_seen, remark";

pub fn list_devices(conn: &Connection) -> Result<Vec<Device>, AppError> {
    let mut stmt = conn.prepare(&format!("SELECT {DEVICE_COLS} FROM devices ORDER BY device_id DESC"))?;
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

pub fn create_device(conn: &Connection, input: &DeviceInput) -> Result<Device, AppError> {
    conn.execute(
        "INSERT INTO devices(device_name, hostname, ip_address, group_id, status, last_seen, remark) \
         VALUES(?1, ?2, ?3, ?4, 'unknown', NULL, ?5)",
        params![
            input.device_name,
            input.hostname,
            input.ip_address,
            input.group_id,
            input.remark
        ],
    )?;
    get_device(conn, conn.last_insert_rowid())
}

pub fn update_device(conn: &Connection, id: i64, input: &DeviceInput) -> Result<Device, AppError> {
    let n = conn.execute(
        "UPDATE devices SET device_name=?1, hostname=?2, ip_address=?3, group_id=?4, remark=?5 WHERE device_id=?6",
        params![
            input.device_name,
            input.hostname,
            input.ip_address,
            input.group_id,
            input.remark,
            id
        ],
    )?;
    if n == 0 {
        return Err(AppError::NotFound(format!("设备 {id}")));
    }
    get_device(conn, id)
}

pub fn delete_device(conn: &Connection, id: i64) -> Result<bool, AppError> {
    let n = conn.execute("DELETE FROM devices WHERE device_id=?1", params![id])?;
    Ok(n > 0)
}

pub fn list_groups(conn: &Connection) -> Result<Vec<Group>, AppError> {
    let mut stmt = conn.prepare("SELECT group_id, name, remark FROM groups ORDER BY group_id ASC")?;
    let rows = stmt.query_map([], |r| {
        Ok(Group { group_id: r.get(0)?, name: r.get(1)?, remark: r.get(2)? })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn create_group(conn: &Connection, input: &GroupInput) -> Result<Group, AppError> {
    conn.execute(
        "INSERT INTO groups(name, remark) VALUES(?1, ?2)",
        params![input.name, input.remark],
    )?;
    let id = conn.last_insert_rowid();
    conn.query_row("SELECT group_id, name, remark FROM groups WHERE group_id=?1", params![id], |r| {
        Ok(Group { group_id: r.get(0)?, name: r.get(1)?, remark: r.get(2)? })
    })
    .map_err(AppError::from)
}

pub fn delete_group(conn: &Connection, id: i64) -> Result<bool, AppError> {
    let n = conn.execute("DELETE FROM groups WHERE group_id=?1", params![id])?;
    Ok(n > 0)
}

pub fn move_device(conn: &Connection, device_id: i64, group_id: Option<i64>) -> Result<bool, AppError> {
    let n = conn.execute(
        "UPDATE devices SET group_id=?1 WHERE device_id=?2",
        params![group_id, device_id],
    )?;
    Ok(n > 0)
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
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM settings WHERE key='main'", [], |r| r.get(0))?;
    if count == 0 {
        let json = serde_json::to_string(&Settings::default())
            .map_err(|e| AppError::Db(format!("序列化默认配置失败: {e}")))?;
        conn.execute("INSERT INTO settings(key, value) VALUES('main', ?1)", params![json])?;
    }
    Ok(())
}

pub fn get_settings(conn: &Connection) -> Result<Settings, AppError> {
    let val: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key='main'", [], |r| r.get(0))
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
