use std::net::IpAddr;

use livemon_protocol::{
    AgentDeviceInput, DeviceInput, DeviceRecord, GroupInput, GroupRecord, OperationRecord,
};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::error::{ManagerError, ManagerResult};

pub const OPERATION_COLUMNS: &str = "operation_id, server_version, actor_username, console_id,
    operation_type, entity_id, before_json, after_json, created_at, changes_json";

pub fn validate_operation_id(operation_id: &str) -> ManagerResult<()> {
    let length = operation_id.chars().count();
    if operation_id.trim().is_empty() || operation_id.trim() != operation_id || length > 128 {
        return Err(ManagerError::protocol(
            "INVALID_OPERATION_ID",
            "operation_id 须为 1–128 个字符，且首尾不能含空白",
        ));
    }
    Ok(())
}

pub fn normalize_device(input: DeviceInput) -> ManagerResult<DeviceInput> {
    let ip = input
        .ip_address
        .trim()
        .parse::<IpAddr>()
        .map_err(|_| ManagerError::protocol("INVALID_IP", "IP 地址格式无效"))?;
    Ok(DeviceInput {
        device_name: required_text(
            &input.device_name,
            100,
            "INVALID_DEVICE_NAME",
            "设备名称须为 1–100 个字符",
        )?,
        hostname: required_text(
            &input.hostname,
            255,
            "INVALID_HOSTNAME",
            "主机名须为 1–255 个字符",
        )?,
        ip_address: ip.to_string(),
        group_id: input.group_id,
        remark: optional_text(&input.remark, 500)?,
    })
}

pub fn normalize_group(input: GroupInput) -> ManagerResult<GroupInput> {
    Ok(GroupInput {
        name: required_text(
            &input.name,
            100,
            "INVALID_GROUP_NAME",
            "分组名称须为 1–100 个字符",
        )?,
        remark: optional_text(&input.remark, 500)?,
    })
}

pub fn normalize_agent(input: AgentDeviceInput) -> ManagerResult<AgentDeviceInput> {
    let device = normalize_device(DeviceInput {
        device_name: input.device_name,
        hostname: input.hostname,
        ip_address: input.ip_address,
        group_id: None,
        remark: input.remark,
    })?;
    let group_name = input.group_name.trim().to_owned();
    if group_name.chars().count() > 100 {
        return Err(ManagerError::protocol(
            "INVALID_GROUP_NAME",
            "Agent 分组名称不能超过 100 个字符",
        ));
    }
    Ok(AgentDeviceInput {
        device_name: device.device_name,
        hostname: device.hostname,
        ip_address: device.ip_address,
        group_name,
        remark: device.remark,
    })
}

fn required_text(
    value: &str,
    maximum: usize,
    code: &'static str,
    message: &'static str,
) -> ManagerResult<String> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > maximum {
        return Err(ManagerError::protocol(code, message));
    }
    Ok(value.to_owned())
}

fn optional_text(value: &str, maximum: usize) -> ManagerResult<String> {
    let value = value.trim();
    if value.chars().count() > maximum {
        return Err(ManagerError::protocol(
            "INVALID_REMARK",
            "备注不能超过 500 个字符",
        ));
    }
    Ok(value.to_owned())
}

pub fn current_version(connection: &Connection) -> ManagerResult<i64> {
    Ok(connection.query_row(
        "SELECT server_version FROM sync_meta WHERE id = 1",
        [],
        |row| row.get(0),
    )?)
}

pub fn device(connection: &Connection, device_id: i64) -> ManagerResult<Option<DeviceRecord>> {
    Ok(connection
        .query_row(
            "SELECT device_id, device_name, hostname, ip_address, group_id, remark, entity_version
             FROM devices WHERE device_id = ?1",
            [device_id],
            device_from_row,
        )
        .optional()?)
}

pub fn group(connection: &Connection, group_id: i64) -> ManagerResult<Option<GroupRecord>> {
    Ok(connection
        .query_row(
            "SELECT group_id, name, remark, entity_version FROM groups WHERE group_id = ?1",
            [group_id],
            group_from_row,
        )
        .optional()?)
}

pub fn group_id_by_name(connection: &Connection, name: &str) -> ManagerResult<Option<i64>> {
    if name.is_empty() {
        return Ok(None);
    }
    Ok(connection
        .query_row(
            "SELECT group_id FROM groups WHERE name = ?1 COLLATE NOCASE
             ORDER BY group_id LIMIT 1",
            [name],
            |row| row.get(0),
        )
        .optional()?)
}

pub fn duplicate_device_exists(
    connection: &Connection,
    ip_address: &str,
    hostname: &str,
) -> ManagerResult<bool> {
    let exists: Option<i64> = connection
        .query_row(
            "SELECT device_id FROM devices
             WHERE ip_address = ?1 OR hostname = ?2 COLLATE NOCASE LIMIT 1",
            params![ip_address, hostname],
            |row| row.get(0),
        )
        .optional()?;
    Ok(exists.is_some())
}

pub fn list_devices(connection: &Connection) -> ManagerResult<Vec<DeviceRecord>> {
    let mut statement = connection.prepare(
        "SELECT device_id, device_name, hostname, ip_address, group_id, remark, entity_version
         FROM devices ORDER BY device_id",
    )?;
    let rows = statement.query_map([], device_from_row)?;
    collect_rows(rows)
}

pub fn list_groups(connection: &Connection) -> ManagerResult<Vec<GroupRecord>> {
    let mut statement = connection
        .prepare("SELECT group_id, name, remark, entity_version FROM groups ORDER BY group_id")?;
    let rows = statement.query_map([], group_from_row)?;
    collect_rows(rows)
}

fn collect_rows<T>(rows: impl Iterator<Item = rusqlite::Result<T>>) -> ManagerResult<Vec<T>> {
    let mut records = Vec::new();
    for row in rows {
        records.push(row?);
    }
    Ok(records)
}

pub fn stored_result(connection: &Connection, operation_id: &str) -> ManagerResult<Option<String>> {
    Ok(connection
        .query_row(
            "SELECT result_json FROM operation_log WHERE operation_id = ?1",
            [operation_id],
            |row| row.get(0),
        )
        .optional()?)
}

pub fn operations_since(
    connection: &Connection,
    since_version: i64,
    limit: i64,
) -> ManagerResult<Vec<OperationRecord>> {
    let sql = format!(
        "SELECT {OPERATION_COLUMNS} FROM operation_log
         WHERE server_version > ?1 ORDER BY server_version LIMIT ?2"
    );
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map(params![since_version, limit], operation_from_row)?;
    collect_rows(rows)
}

pub fn recent_operations(
    connection: &Connection,
    limit: i64,
) -> ManagerResult<Vec<OperationRecord>> {
    let sql = format!(
        "SELECT {OPERATION_COLUMNS} FROM operation_log
         ORDER BY server_version DESC LIMIT ?1"
    );
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map([limit], operation_from_row)?;
    collect_rows(rows)
}

pub fn operation_from_row(row: &Row<'_>) -> rusqlite::Result<OperationRecord> {
    let changes_json: String = row.get(9)?;
    let changes = serde_json::from_str(&changes_json).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(9, rusqlite::types::Type::Text, Box::new(error))
    })?;
    Ok(OperationRecord {
        operation_id: row.get(0)?,
        server_version: row.get(1)?,
        actor_username: row.get(2)?,
        console_id: row.get(3)?,
        operation_type: row.get(4)?,
        entity_id: row.get(5)?,
        before_json: row.get(6)?,
        after_json: row.get(7)?,
        created_at: row.get(8)?,
        changes,
    })
}

fn device_from_row(row: &Row<'_>) -> rusqlite::Result<DeviceRecord> {
    Ok(DeviceRecord {
        device_id: row.get(0)?,
        device_name: row.get(1)?,
        hostname: row.get(2)?,
        ip_address: row.get(3)?,
        group_id: row.get(4)?,
        remark: row.get(5)?,
        entity_version: row.get(6)?,
    })
}

fn group_from_row(row: &Row<'_>) -> rusqlite::Result<GroupRecord> {
    Ok(GroupRecord {
        group_id: row.get(0)?,
        name: row.get(1)?,
        remark: row.get(2)?,
        entity_version: row.get(3)?,
    })
}
