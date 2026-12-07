use std::sync::{Mutex, MutexGuard};

use chrono::{SecondsFormat, Utc};
use livemon_protocol::{
    Action, AgentDeviceInput, ChangeSet, DeviceInput, DeviceRecord, GroupInput, GroupRecord,
    OperationRecord, ResponseBody, SyncBatch, WriteResult,
};
use rusqlite::{params, Connection, ErrorCode, Transaction, TransactionBehavior};
use serde::Serialize;

use crate::auth::validate_session;
use crate::cos::archive;
use crate::error::{ManagerError, ManagerResult};
use crate::models::SyncOverview;
use crate::repository;

const MAX_SYNC_LIMIT: usize = 500;
const MAX_AGENT_BATCH: usize = 1000;

struct SessionIdentity {
    username: String,
    console_id: String,
}

struct WriteDraft {
    operation_type: &'static str,
    entity_id: String,
    before_json: String,
    after_json: String,
    changes: ChangeSet,
    imported_count: usize,
    skipped_count: usize,
}

enum WriteOutcome {
    Committed(WriteDraft),
    Unchanged {
        imported_count: usize,
        skipped_count: usize,
    },
}

pub fn dispatch(connection: &Mutex<Connection>, action: Action) -> ManagerResult<ResponseBody> {
    match action {
        Action::SyncSnapshot { username, token } => snapshot(connection, &username, &token),
        Action::SyncSince {
            username,
            token,
            since_version,
            limit,
        } => sync_since(connection, &username, &token, since_version, limit),
        Action::DeviceCreate {
            username,
            token,
            operation_id,
            input,
        } => device_create(connection, &username, &token, &operation_id, input),
        Action::DeviceUpdate {
            username,
            token,
            operation_id,
            device_id,
            expected_version,
            input,
        } => device_update(
            connection,
            &username,
            &token,
            &operation_id,
            device_id,
            expected_version,
            input,
        ),
        Action::DeviceDelete {
            username,
            token,
            operation_id,
            device_id,
            expected_version,
        } => device_delete(
            connection,
            &username,
            &token,
            &operation_id,
            device_id,
            expected_version,
        ),
        Action::DeviceMove {
            username,
            token,
            operation_id,
            device_id,
            expected_version,
            group_id,
        } => device_move(
            connection,
            &username,
            &token,
            &operation_id,
            device_id,
            expected_version,
            group_id,
        ),
        Action::GroupCreate {
            username,
            token,
            operation_id,
            input,
        } => group_create(connection, &username, &token, &operation_id, input),
        Action::GroupUpdate {
            username,
            token,
            operation_id,
            group_id,
            expected_version,
            input,
        } => group_update(
            connection,
            &username,
            &token,
            &operation_id,
            group_id,
            expected_version,
            input,
        ),
        Action::GroupDelete {
            username,
            token,
            operation_id,
            group_id,
            expected_version,
        } => group_delete(
            connection,
            &username,
            &token,
            &operation_id,
            group_id,
            expected_version,
        ),
        Action::AgentImport {
            username,
            token,
            operation_id,
            devices,
        } => agent_import(connection, &username, &token, &operation_id, devices),
        _ => Err(ManagerError::protocol(
            "INVALID_ACTION",
            "该请求不是同步或业务写操作",
        )),
    }
}

fn run_write<F>(
    mutex: &Mutex<Connection>,
    username: &str,
    token: &str,
    operation_id: &str,
    write: F,
) -> ManagerResult<ResponseBody>
where
    F: FnOnce(&Transaction<'_>, &SessionIdentity) -> ManagerResult<WriteOutcome>,
{
    repository::validate_operation_id(operation_id)?;
    let mut connection = lock(mutex)?;
    // IMMEDIATE 在验证会话前取得写事务，避免版本检查与提交之间出现并发写入。
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let account = validate_session(&transaction, username, token, Utc::now().timestamp())?;
    let identity = SessionIdentity {
        username: account.username.clone(),
        console_id: account
            .session_console_id
            .clone()
            .ok_or_else(|| ManagerError::protocol("SESSION_REVOKED", "会话缺少有效的控制台标识"))?,
    };

    // 必须先鉴权再返回幂等结果，避免无会话客户端读取历史操作。
    if let Some(result_json) = repository::stored_result(&transaction, operation_id)? {
        let result = serde_json::from_str(&result_json)?;
        transaction.commit()?;
        return Ok(ResponseBody::Write { result });
    }

    let result = match write(&transaction, &identity)? {
        WriteOutcome::Unchanged {
            imported_count,
            skipped_count,
        } => WriteResult {
            server_version: repository::current_version(&transaction)?,
            operation: None,
            imported_count,
            skipped_count,
        },
        WriteOutcome::Committed(draft) => {
            commit_draft(&transaction, &identity, operation_id, draft)?
        }
    };
    transaction.commit()?;
    Ok(ResponseBody::Write { result })
}

fn commit_draft(
    transaction: &Transaction<'_>,
    identity: &SessionIdentity,
    operation_id: &str,
    draft: WriteDraft,
) -> ManagerResult<WriteResult> {
    let server_version = repository::current_version(transaction)?
        .checked_add(1)
        .ok_or_else(|| ManagerError::protocol("VERSION_OVERFLOW", "全局版本号已溢出"))?;
    let operation = OperationRecord {
        operation_id: operation_id.to_owned(),
        server_version,
        actor_username: identity.username.clone(),
        console_id: identity.console_id.clone(),
        operation_type: draft.operation_type.to_owned(),
        entity_id: draft.entity_id,
        before_json: draft.before_json,
        after_json: draft.after_json,
        created_at: utc_now(),
        changes: draft.changes,
    };
    let result = WriteResult {
        server_version,
        operation: Some(operation.clone()),
        imported_count: draft.imported_count,
        skipped_count: draft.skipped_count,
    };
    transaction.execute(
        "INSERT INTO operation_log (
            operation_id, server_version, actor_username, console_id, operation_type,
            entity_id, before_json, after_json, changes_json, result_json, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            operation.operation_id,
            operation.server_version,
            operation.actor_username,
            operation.console_id,
            operation.operation_type,
            operation.entity_id,
            operation.before_json,
            operation.after_json,
            serde_json::to_string(&operation.changes)?,
            serde_json::to_string(&result)?,
            operation.created_at,
        ],
    )?;
    let changed = transaction.execute(
        "UPDATE sync_meta SET server_version = ?1 WHERE id = 1 AND server_version = ?2",
        params![server_version, server_version - 1],
    )?;
    if changed != 1 {
        return Err(ManagerError::protocol(
            "VERSION_CONFLICT",
            "全局版本提交冲突，请重试",
        ));
    }
    // 归档任务与权威数据、日志和版本在同一事务提交，公网状态不参与判断。
    archive::after_business_write(transaction, server_version)?;
    Ok(result)
}

fn device_create(
    mutex: &Mutex<Connection>,
    username: &str,
    token: &str,
    operation_id: &str,
    input: DeviceInput,
) -> ManagerResult<ResponseBody> {
    run_write(mutex, username, token, operation_id, |transaction, _| {
        let input = repository::normalize_device(input)?;
        ensure_group(transaction, input.group_id)?;
        transaction.execute(
            "INSERT INTO devices (device_name, hostname, ip_address, group_id, remark, entity_version)
             VALUES (?1, ?2, ?3, ?4, ?5, 1)",
            params![
                input.device_name,
                input.hostname,
                input.ip_address,
                input.group_id,
                input.remark,
            ],
        )?;
        let record = DeviceRecord {
            device_id: transaction.last_insert_rowid(),
            device_name: input.device_name,
            hostname: input.hostname,
            ip_address: input.ip_address,
            group_id: input.group_id,
            remark: input.remark,
            entity_version: 1,
        };
        Ok(WriteOutcome::Committed(simple_draft(
            "device_create",
            record.device_id.to_string(),
            "null".to_owned(),
            to_json(&record)?,
            ChangeSet {
                upsert_devices: vec![record],
                ..ChangeSet::default()
            },
        )))
    })
}

fn device_update(
    mutex: &Mutex<Connection>,
    username: &str,
    token: &str,
    operation_id: &str,
    device_id: i64,
    expected_version: i64,
    input: DeviceInput,
) -> ManagerResult<ResponseBody> {
    run_write(mutex, username, token, operation_id, |transaction, _| {
        let before = require_device(transaction, device_id)?;
        ensure_expected(before.entity_version, expected_version)?;
        let input = repository::normalize_device(input)?;
        ensure_group(transaction, input.group_id)?;
        let after = DeviceRecord {
            device_id,
            device_name: input.device_name,
            hostname: input.hostname,
            ip_address: input.ip_address,
            group_id: input.group_id,
            remark: input.remark,
            entity_version: next_entity_version(before.entity_version)?,
        };
        update_device(transaction, &after)?;
        Ok(WriteOutcome::Committed(simple_draft(
            "device_update",
            device_id.to_string(),
            to_json(&before)?,
            to_json(&after)?,
            ChangeSet {
                upsert_devices: vec![after],
                ..ChangeSet::default()
            },
        )))
    })
}

fn device_delete(
    mutex: &Mutex<Connection>,
    username: &str,
    token: &str,
    operation_id: &str,
    device_id: i64,
    expected_version: i64,
) -> ManagerResult<ResponseBody> {
    run_write(mutex, username, token, operation_id, |transaction, _| {
        let before = require_device(transaction, device_id)?;
        ensure_expected(before.entity_version, expected_version)?;
        transaction.execute("DELETE FROM devices WHERE device_id = ?1", [device_id])?;
        Ok(WriteOutcome::Committed(simple_draft(
            "device_delete",
            device_id.to_string(),
            to_json(&before)?,
            "null".to_owned(),
            ChangeSet {
                delete_device_ids: vec![device_id],
                ..ChangeSet::default()
            },
        )))
    })
}

fn device_move(
    mutex: &Mutex<Connection>,
    username: &str,
    token: &str,
    operation_id: &str,
    device_id: i64,
    expected_version: i64,
    group_id: Option<i64>,
) -> ManagerResult<ResponseBody> {
    run_write(mutex, username, token, operation_id, |transaction, _| {
        let before = require_device(transaction, device_id)?;
        ensure_expected(before.entity_version, expected_version)?;
        ensure_group(transaction, group_id)?;
        let after = DeviceRecord {
            group_id,
            entity_version: next_entity_version(before.entity_version)?,
            ..before.clone()
        };
        update_device(transaction, &after)?;
        Ok(WriteOutcome::Committed(simple_draft(
            "device_move",
            device_id.to_string(),
            to_json(&before)?,
            to_json(&after)?,
            ChangeSet {
                upsert_devices: vec![after],
                ..ChangeSet::default()
            },
        )))
    })
}

fn group_create(
    mutex: &Mutex<Connection>,
    username: &str,
    token: &str,
    operation_id: &str,
    input: GroupInput,
) -> ManagerResult<ResponseBody> {
    run_write(mutex, username, token, operation_id, |transaction, _| {
        let input = repository::normalize_group(input)?;
        transaction
            .execute(
                "INSERT INTO groups (name, remark, entity_version) VALUES (?1, ?2, 1)",
                params![input.name, input.remark],
            )
            .map_err(group_write_error)?;
        let record = GroupRecord {
            group_id: transaction.last_insert_rowid(),
            name: input.name,
            remark: input.remark,
            entity_version: 1,
        };
        Ok(WriteOutcome::Committed(simple_draft(
            "group_create",
            record.group_id.to_string(),
            "null".to_owned(),
            to_json(&record)?,
            ChangeSet {
                upsert_groups: vec![record],
                ..ChangeSet::default()
            },
        )))
    })
}

fn group_update(
    mutex: &Mutex<Connection>,
    username: &str,
    token: &str,
    operation_id: &str,
    group_id: i64,
    expected_version: i64,
    input: GroupInput,
) -> ManagerResult<ResponseBody> {
    run_write(mutex, username, token, operation_id, |transaction, _| {
        let before = require_group(transaction, group_id)?;
        ensure_expected(before.entity_version, expected_version)?;
        let input = repository::normalize_group(input)?;
        let after = GroupRecord {
            group_id,
            name: input.name,
            remark: input.remark,
            entity_version: next_entity_version(before.entity_version)?,
        };
        transaction
            .execute(
                "UPDATE groups SET name = ?2, remark = ?3, entity_version = ?4 WHERE group_id = ?1",
                params![group_id, after.name, after.remark, after.entity_version],
            )
            .map_err(group_write_error)?;
        Ok(WriteOutcome::Committed(simple_draft(
            "group_update",
            group_id.to_string(),
            to_json(&before)?,
            to_json(&after)?,
            ChangeSet {
                upsert_groups: vec![after],
                ..ChangeSet::default()
            },
        )))
    })
}

fn group_delete(
    mutex: &Mutex<Connection>,
    username: &str,
    token: &str,
    operation_id: &str,
    group_id: i64,
    expected_version: i64,
) -> ManagerResult<ResponseBody> {
    run_write(mutex, username, token, operation_id, |transaction, _| {
        let before = require_group(transaction, group_id)?;
        ensure_expected(before.entity_version, expected_version)?;
        let affected: Vec<DeviceRecord> = repository::list_devices(transaction)?
            .into_iter()
            .filter(|device| device.group_id == Some(group_id))
            .collect();
        let mut changes = ChangeSet {
            delete_group_ids: vec![group_id],
            ..ChangeSet::default()
        };
        for device_before in affected {
            let device_after = DeviceRecord {
                group_id: None,
                entity_version: next_entity_version(device_before.entity_version)?,
                ..device_before
            };
            update_device(transaction, &device_after)?;
            changes.upsert_devices.push(device_after);
        }
        transaction.execute("DELETE FROM groups WHERE group_id = ?1", [group_id])?;
        Ok(WriteOutcome::Committed(simple_draft(
            "group_delete",
            group_id.to_string(),
            to_json(&before)?,
            "null".to_owned(),
            changes,
        )))
    })
}

fn agent_import(
    mutex: &Mutex<Connection>,
    username: &str,
    token: &str,
    operation_id: &str,
    devices: Vec<AgentDeviceInput>,
) -> ManagerResult<ResponseBody> {
    run_write(mutex, username, token, operation_id, |transaction, _| {
        if devices.len() > MAX_AGENT_BATCH {
            return Err(ManagerError::protocol(
                "INVALID_BATCH",
                "单次 Agent 导入不能超过 1000 台设备",
            ));
        }
        let total = devices.len();
        let mut imported = Vec::new();
        for input in devices {
            let input = repository::normalize_agent(input)?;
            if repository::duplicate_device_exists(transaction, &input.ip_address, &input.hostname)?
            {
                continue;
            }
            let group_id = repository::group_id_by_name(transaction, &input.group_name)?;
            transaction.execute(
                "INSERT INTO devices (
                    device_name, hostname, ip_address, group_id, remark, entity_version
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 1)",
                params![
                    input.device_name,
                    input.hostname,
                    input.ip_address,
                    group_id,
                    input.remark,
                ],
            )?;
            imported.push(DeviceRecord {
                device_id: transaction.last_insert_rowid(),
                device_name: input.device_name,
                hostname: input.hostname,
                ip_address: input.ip_address,
                group_id,
                remark: input.remark,
                entity_version: 1,
            });
        }
        if imported.is_empty() {
            return Ok(WriteOutcome::Unchanged {
                imported_count: 0,
                skipped_count: total,
            });
        }
        let imported_count = imported.len();
        let entity_id = imported
            .iter()
            .map(|device| device.device_id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let after_json = to_json(&imported)?;
        Ok(WriteOutcome::Committed(WriteDraft {
            operation_type: "agent_import",
            entity_id,
            before_json: "[]".to_owned(),
            after_json,
            changes: ChangeSet {
                upsert_devices: imported,
                ..ChangeSet::default()
            },
            imported_count,
            skipped_count: total - imported_count,
        }))
    })
}

fn snapshot(mutex: &Mutex<Connection>, username: &str, token: &str) -> ManagerResult<ResponseBody> {
    let connection = lock(mutex)?;
    validate_session(&connection, username, token, Utc::now().timestamp())?;
    let server_version = repository::current_version(&connection)?;
    let snapshot = archive::make_snapshot(&connection, server_version)?;
    Ok(ResponseBody::Snapshot { snapshot })
}

fn sync_since(
    mutex: &Mutex<Connection>,
    username: &str,
    token: &str,
    since_version: i64,
    limit: usize,
) -> ManagerResult<ResponseBody> {
    let connection = lock(mutex)?;
    validate_session(&connection, username, token, Utc::now().timestamp())?;
    let server_version = repository::current_version(&connection)?;
    if since_version < 0 || since_version > server_version {
        return Err(snapshot_required("本地版本与管理机不衔接，请获取完整快照"));
    }
    if since_version == server_version {
        return Ok(ResponseBody::Sync {
            batch: SyncBatch {
                server_version,
                operations: Vec::new(),
                has_more: false,
            },
        });
    }

    let safe_limit = limit.clamp(1, MAX_SYNC_LIMIT);
    let query_limit = i64::try_from(safe_limit + 1)
        .map_err(|_| ManagerError::protocol("INVALID_LIMIT", "同步数量限制无效"))?;
    let mut operations = repository::operations_since(&connection, since_version, query_limit)?;
    if operations.is_empty() {
        return Err(snapshot_required("增量日志存在缺口，请获取完整快照"));
    }
    for (index, operation) in operations.iter().enumerate() {
        let offset = i64::try_from(index + 1).map_err(|_| snapshot_required("增量版本范围无效"))?;
        let expected = since_version
            .checked_add(offset)
            .ok_or_else(|| snapshot_required("增量版本范围无效"))?;
        if operation.server_version != expected {
            return Err(snapshot_required("检测到版本空洞，请获取完整快照"));
        }
    }
    let has_more = operations.len() > safe_limit;
    operations.truncate(safe_limit);
    Ok(ResponseBody::Sync {
        batch: SyncBatch {
            server_version,
            operations,
            has_more,
        },
    })
}

pub fn overview(mutex: &Mutex<Connection>) -> ManagerResult<SyncOverview> {
    let connection = lock(mutex)?;
    Ok(SyncOverview {
        server_version: repository::current_version(&connection)?,
        device_count: connection.query_row("SELECT COUNT(*) FROM devices", [], |row| row.get(0))?,
        group_count: connection.query_row("SELECT COUNT(*) FROM groups", [], |row| row.get(0))?,
        recent_operations: repository::recent_operations(&connection, 20)?,
    })
}

fn simple_draft(
    operation_type: &'static str,
    entity_id: String,
    before_json: String,
    after_json: String,
    changes: ChangeSet,
) -> WriteDraft {
    WriteDraft {
        operation_type,
        entity_id,
        before_json,
        after_json,
        changes,
        imported_count: 0,
        skipped_count: 0,
    }
}

fn group_write_error(error: rusqlite::Error) -> ManagerError {
    match &error {
        rusqlite::Error::SqliteFailure(inner, _)
            if inner.code == ErrorCode::ConstraintViolation =>
        {
            ManagerError::protocol(
                "GROUP_NAME_CONFLICT",
                "分组名称已存在（不区分大小写），请使用其他名称",
            )
        }
        _ => ManagerError::Database(error),
    }
}

fn require_device(transaction: &Transaction<'_>, device_id: i64) -> ManagerResult<DeviceRecord> {
    repository::device(transaction, device_id)?
        .ok_or_else(|| ManagerError::protocol("DEVICE_NOT_FOUND", "设备不存在"))
}

fn require_group(transaction: &Transaction<'_>, group_id: i64) -> ManagerResult<GroupRecord> {
    repository::group(transaction, group_id)?
        .ok_or_else(|| ManagerError::protocol("GROUP_NOT_FOUND", "分组不存在"))
}

fn ensure_group(transaction: &Transaction<'_>, group_id: Option<i64>) -> ManagerResult<()> {
    if let Some(group_id) = group_id {
        require_group(transaction, group_id)?;
    }
    Ok(())
}

fn ensure_expected(actual: i64, expected: i64) -> ManagerResult<()> {
    if actual != expected {
        return Err(ManagerError::protocol(
            "VERSION_CONFLICT",
            "记录已被其他操作修改，请刷新后重试",
        ));
    }
    Ok(())
}

fn next_entity_version(version: i64) -> ManagerResult<i64> {
    version
        .checked_add(1)
        .ok_or_else(|| ManagerError::protocol("VERSION_CONFLICT", "实体版本号已溢出"))
}

fn update_device(transaction: &Transaction<'_>, record: &DeviceRecord) -> ManagerResult<()> {
    transaction.execute(
        "UPDATE devices SET device_name = ?2, hostname = ?3, ip_address = ?4,
            group_id = ?5, remark = ?6, entity_version = ?7 WHERE device_id = ?1",
        params![
            record.device_id,
            record.device_name,
            record.hostname,
            record.ip_address,
            record.group_id,
            record.remark,
            record.entity_version,
        ],
    )?;
    Ok(())
}

fn to_json<T: Serialize>(value: &T) -> ManagerResult<String> {
    Ok(serde_json::to_string(value)?)
}

fn utc_now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn snapshot_required(message: &'static str) -> ManagerError {
    ManagerError::protocol("SNAPSHOT_REQUIRED", message)
}

fn lock(mutex: &Mutex<Connection>) -> ManagerResult<MutexGuard<'_, Connection>> {
    mutex.lock().map_err(|_| ManagerError::State)
}
