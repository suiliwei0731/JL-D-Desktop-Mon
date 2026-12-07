// 管理机设备缓存的事务写入；本机实时状态不进入同步协议。
use std::collections::HashMap;

use livemon_protocol::{DeviceRecord, GroupRecord, OperationRecord, SnapshotPayload};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPosition {
    pub server_id: Option<String>,
    pub last_sync_version: i64,
}

pub fn position(conn: &Connection) -> Result<Option<StoredPosition>, AppError> {
    conn.query_row(
        "SELECT server_id, last_sync_version FROM sync_state WHERE id=1",
        [],
        |row| {
            Ok(StoredPosition {
                server_id: row.get(0)?,
                last_sync_version: row.get(1)?,
            })
        },
    )
    .optional()
    .map_err(AppError::from)
}

/// 快照替换与版本推进必须同时成功；相同设备 ID 的本机状态尽量保留。
pub fn apply_snapshot(
    conn: &mut Connection,
    server_id: &str,
    payload: &SnapshotPayload,
) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    let local_states = {
        let mut stmt = tx.prepare("SELECT device_id, status, last_seen FROM devices")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                (row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?),
            ))
        })?;
        let mut states = HashMap::new();
        for row in rows {
            let (id, state) = row?;
            states.insert(id, state);
        }
        states
    };

    tx.execute("DELETE FROM devices", [])?;
    tx.execute("DELETE FROM groups", [])?;
    for group in &payload.groups {
        insert_group(&tx, group)?;
    }
    for device in &payload.devices {
        let (status, last_seen) = local_states
            .get(&device.device_id)
            .cloned()
            .unwrap_or_else(|| ("unknown".into(), None));
        tx.execute(
            "INSERT INTO devices(
                device_id, device_name, hostname, ip_address, group_id,
                status, last_seen, remark, entity_version
            ) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                device.device_id,
                device.device_name,
                device.hostname,
                device.ip_address,
                device.group_id,
                status,
                last_seen,
                device.remark,
                device.entity_version
            ],
        )?;
    }
    save_position(&tx, server_id, payload.server_version)?;
    tx.commit()?;
    Ok(())
}

/// 一个增量批次只使用一个事务；任意操作失败都会回滚整批及同步位置。
pub fn apply_batch(
    conn: &mut Connection,
    server_id: &str,
    operations: &[OperationRecord],
    target_version: i64,
) -> Result<(), AppError> {
    let tx = conn.transaction()?;
    for operation in operations {
        let changes = &operation.changes;
        // 先建立引用目标，再更新设备，最后处理删除，组内设备由外键置空。
        for group in &changes.upsert_groups {
            upsert_group(&tx, group)?;
        }
        for device in &changes.upsert_devices {
            upsert_device(&tx, device)?;
        }
        for device_id in &changes.delete_device_ids {
            tx.execute("DELETE FROM devices WHERE device_id=?1", params![device_id])?;
        }
        for group_id in &changes.delete_group_ids {
            tx.execute("DELETE FROM groups WHERE group_id=?1", params![group_id])?;
        }
    }
    save_position(&tx, server_id, target_version)?;
    tx.commit()?;
    Ok(())
}

fn insert_group(conn: &Connection, group: &GroupRecord) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO groups(group_id, name, remark, entity_version) VALUES(?1, ?2, ?3, ?4)",
        params![
            group.group_id,
            group.name,
            group.remark,
            group.entity_version
        ],
    )?;
    Ok(())
}

fn upsert_group(conn: &Connection, group: &GroupRecord) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO groups(group_id, name, remark, entity_version) VALUES(?1, ?2, ?3, ?4)
         ON CONFLICT(group_id) DO UPDATE SET
             name=excluded.name, remark=excluded.remark, entity_version=excluded.entity_version",
        params![
            group.group_id,
            group.name,
            group.remark,
            group.entity_version
        ],
    )?;
    Ok(())
}

fn upsert_device(conn: &Connection, device: &DeviceRecord) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO devices(
            device_id, device_name, hostname, ip_address, group_id,
            status, last_seen, remark, entity_version
        ) VALUES(?1, ?2, ?3, ?4, ?5, 'unknown', NULL, ?6, ?7)
         ON CONFLICT(device_id) DO UPDATE SET
             device_name=excluded.device_name,
             hostname=excluded.hostname,
             ip_address=excluded.ip_address,
             group_id=excluded.group_id,
             remark=excluded.remark,
             entity_version=excluded.entity_version",
        params![
            device.device_id,
            device.device_name,
            device.hostname,
            device.ip_address,
            device.group_id,
            device.remark,
            device.entity_version
        ],
    )?;
    Ok(())
}

fn save_position(conn: &Connection, server_id: &str, version: i64) -> Result<(), AppError> {
    conn.execute(
        "INSERT INTO sync_state(id, server_id, last_sync_version) VALUES(1, ?1, ?2)
         ON CONFLICT(id) DO UPDATE SET
             server_id=excluded.server_id, last_sync_version=excluded.last_sync_version",
        params![server_id, version],
    )?;
    Ok(())
}
