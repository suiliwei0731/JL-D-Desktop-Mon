// 同步数据校验与本地事务入口；损坏或不完整的响应不得改变缓存。
use livemon_protocol::{Snapshot, SyncBatch, SCHEMA_VERSION};
use rusqlite::Connection;
use sha2::{Digest, Sha256};

use crate::db::sync_repository;
use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CachePosition {
    SnapshotRequired,
    Since(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppliedBatch {
    pub target_version: i64,
    pub changed: bool,
}

pub fn position(conn: &Connection, server_id: &str) -> Result<CachePosition, AppError> {
    let position = sync_repository::position(conn)?;
    match position {
        Some(position)
            if position.server_id.as_deref() == Some(server_id)
                && position.last_sync_version >= 0 =>
        {
            Ok(CachePosition::Since(position.last_sync_version))
        }
        _ => Ok(CachePosition::SnapshotRequired),
    }
}

pub fn apply_snapshot(
    conn: &mut Connection,
    server_id: &str,
    snapshot: &Snapshot,
) -> Result<i64, AppError> {
    if snapshot.payload.schema_version != SCHEMA_VERSION {
        return Err(AppError::auth(
            "PROTOCOL_INCOMPATIBLE",
            "管理机快照结构与当前控制台不兼容",
        ));
    }
    if snapshot.payload.server_version < 0 {
        return Err(protocol_error("管理机快照版本无效"));
    }
    let actual = snapshot_sha256(snapshot)?;
    if actual != snapshot.sha256 {
        return Err(AppError::auth(
            "SNAPSHOT_INVALID",
            "管理机快照 SHA-256 校验失败，已拒绝应用",
        ));
    }
    sync_repository::apply_snapshot(conn, server_id, &snapshot.payload)?;
    Ok(snapshot.payload.server_version)
}

/// 返回 None 表示空增量；此分支不会开启事务或写入 SQLite。
pub fn apply_batch(
    conn: &mut Connection,
    server_id: &str,
    since_version: i64,
    batch: &SyncBatch,
) -> Result<Option<AppliedBatch>, AppError> {
    if batch.operations.is_empty() {
        if batch.has_more || batch.server_version != since_version {
            return Err(protocol_error("管理机返回了不完整的空增量"));
        }
        return Ok(None);
    }

    let mut expected = since_version
        .checked_add(1)
        .ok_or_else(|| protocol_error("本地同步版本溢出"))?;
    let mut changed = false;
    for operation in &batch.operations {
        if operation.server_version != expected {
            return Err(protocol_error("管理机增量版本不连续，已拒绝应用"));
        }
        expected = expected
            .checked_add(1)
            .ok_or_else(|| protocol_error("管理机同步版本溢出"))?;
        let changes = &operation.changes;
        changed |= !changes.upsert_devices.is_empty()
            || !changes.upsert_groups.is_empty()
            || !changes.delete_device_ids.is_empty()
            || !changes.delete_group_ids.is_empty();
    }
    let target_version = batch
        .operations
        .last()
        .map(|operation| operation.server_version)
        .ok_or_else(|| protocol_error("管理机增量缺少操作"))?;
    if batch.server_version < target_version
        || (!batch.has_more && batch.server_version != target_version)
        || (batch.has_more && batch.server_version <= target_version)
    {
        return Err(protocol_error("管理机增量响应不完整，已拒绝应用"));
    }

    sync_repository::apply_batch(conn, server_id, &batch.operations, target_version)?;
    Ok(Some(AppliedBatch {
        target_version,
        changed,
    }))
}

fn snapshot_sha256(snapshot: &Snapshot) -> Result<String, AppError> {
    let bytes = serde_json::to_vec(&snapshot.payload)
        .map_err(|error| AppError::auth("PROTOCOL_ERROR", format!("快照序列化失败: {error}")))?;
    let digest = Sha256::digest(bytes);
    Ok(digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(""))
}

fn protocol_error(message: &str) -> AppError {
    AppError::auth("PROTOCOL_ERROR", message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use livemon_protocol::{
        ChangeSet, DeviceRecord, GroupRecord, OperationRecord, SnapshotPayload,
    };

    use crate::db::{init_connection, repository};

    const SERVER_ID: &str = "server-test";

    fn connection() -> Connection {
        let conn = Connection::open_in_memory().expect("创建内存数据库");
        init_connection(&conn).expect("初始化测试数据库");
        conn
    }

    fn group(id: i64, name: &str, version: i64) -> GroupRecord {
        GroupRecord {
            group_id: id,
            name: name.into(),
            remark: format!("分组 {name}"),
            entity_version: version,
        }
    }

    fn device(id: i64, group_id: Option<i64>, version: i64) -> DeviceRecord {
        DeviceRecord {
            device_id: id,
            device_name: format!("设备 {id}"),
            hostname: format!("host-{id}"),
            ip_address: format!("192.168.1.{id}"),
            group_id,
            remark: "测试设备".into(),
            entity_version: version,
        }
    }

    fn snapshot(
        server_version: i64,
        groups: Vec<GroupRecord>,
        devices: Vec<DeviceRecord>,
    ) -> Snapshot {
        let mut snapshot = Snapshot {
            payload: SnapshotPayload {
                schema_version: SCHEMA_VERSION,
                server_version,
                generated_at: "2026-12-07T00:00:00Z".into(),
                groups,
                devices,
            },
            sha256: String::new(),
        };
        snapshot.sha256 = snapshot_sha256(&snapshot).expect("计算测试快照摘要");
        snapshot
    }

    fn operation(version: i64, changes: ChangeSet) -> OperationRecord {
        OperationRecord {
            operation_id: format!("operation-{version}"),
            server_version: version,
            actor_username: "admin01".into(),
            console_id: "console-test".into(),
            operation_type: "test".into(),
            entity_id: version.to_string(),
            before_json: String::new(),
            after_json: String::new(),
            created_at: "2026-12-07T00:00:00Z".into(),
            changes,
        }
    }

    fn apply_test_snapshot(
        conn: &mut Connection,
        server_version: i64,
        groups: Vec<GroupRecord>,
        devices: Vec<DeviceRecord>,
    ) {
        apply_snapshot(conn, SERVER_ID, &snapshot(server_version, groups, devices))
            .expect("应用测试快照");
    }

    #[test]
    fn bad_snapshot_checksum_is_rejected_without_writing() {
        let mut conn = connection();
        let mut snapshot = snapshot(3, vec![group(1, "一组", 1)], Vec::new());
        snapshot.sha256 = "0".repeat(64);

        let error =
            apply_snapshot(&mut conn, SERVER_ID, &snapshot).expect_err("损坏快照必须被拒绝");

        assert_eq!(error.code(), "SNAPSHOT_INVALID");
        assert!(repository::list_groups(&conn).expect("读取分组").is_empty());
        assert!(sync_repository::position(&conn)
            .expect("读取版本")
            .is_none());
    }

    #[test]
    fn snapshot_replaces_cache_and_preserves_local_device_status() {
        let mut conn = connection();
        apply_test_snapshot(
            &mut conn,
            1,
            vec![group(1, "旧组", 1)],
            vec![device(1, Some(1), 1), device(2, Some(1), 1)],
        );
        conn.execute(
            "UPDATE devices SET status='online', last_seen='2026-12-07T01:00:00Z' WHERE device_id=1",
            [],
        )
        .expect("写入本机状态");

        apply_test_snapshot(
            &mut conn,
            5,
            vec![group(2, "新组", 4)],
            vec![device(1, Some(2), 5), device(3, None, 5)],
        );

        let groups = repository::list_groups(&conn).expect("读取新分组");
        let first = repository::get_device(&conn, 1).expect("读取保留设备");
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].group_id, 2);
        assert_eq!(first.group_id, Some(2));
        assert_eq!(first.entity_version, 5);
        assert_eq!(first.status, "online");
        assert_eq!(first.last_seen.as_deref(), Some("2026-12-07T01:00:00Z"));
        assert!(repository::get_device(&conn, 2).is_err());
        assert_eq!(
            position(&conn, SERVER_ID).expect("读取位置"),
            CachePosition::Since(5)
        );
    }

    #[test]
    fn batches_are_contiguous_and_failed_batch_does_not_advance() {
        let mut conn = connection();
        apply_test_snapshot(&mut conn, 0, Vec::new(), Vec::new());
        let initial = SyncBatch {
            server_version: 2,
            operations: vec![
                operation(
                    1,
                    ChangeSet {
                        upsert_groups: vec![group(1, "一组", 1)],
                        ..ChangeSet::default()
                    },
                ),
                operation(
                    2,
                    ChangeSet {
                        upsert_devices: vec![device(1, Some(1), 2)],
                        ..ChangeSet::default()
                    },
                ),
            ],
            has_more: false,
        };
        apply_batch(&mut conn, SERVER_ID, 0, &initial).expect("应用连续增量");
        assert_eq!(
            position(&conn, SERVER_ID).expect("读取位置"),
            CachePosition::Since(2)
        );

        let gap = SyncBatch {
            server_version: 3,
            operations: vec![operation(4, ChangeSet::default())],
            has_more: false,
        };
        assert!(apply_batch(&mut conn, SERVER_ID, 2, &gap).is_err());
        assert_eq!(
            position(&conn, SERVER_ID).expect("读取位置"),
            CachePosition::Since(2)
        );

        let failing = SyncBatch {
            server_version: 4,
            operations: vec![
                operation(
                    3,
                    ChangeSet {
                        upsert_groups: vec![group(2, "将回滚", 3)],
                        ..ChangeSet::default()
                    },
                ),
                operation(
                    4,
                    ChangeSet {
                        upsert_devices: vec![device(2, Some(999), 4)],
                        ..ChangeSet::default()
                    },
                ),
            ],
            has_more: false,
        };
        assert!(apply_batch(&mut conn, SERVER_ID, 2, &failing).is_err());
        assert_eq!(
            position(&conn, SERVER_ID).expect("读取位置"),
            CachePosition::Since(2)
        );
        assert!(repository::get_group(&conn, 2).is_err());
    }

    #[test]
    fn empty_batch_performs_no_database_write() {
        let mut conn = connection();
        apply_test_snapshot(&mut conn, 8, Vec::new(), Vec::new());
        let before = conn.total_changes();
        let batch = SyncBatch {
            server_version: 8,
            operations: Vec::new(),
            has_more: false,
        };

        assert_eq!(
            apply_batch(&mut conn, SERVER_ID, 8, &batch).expect("应用空增量"),
            None
        );
        assert_eq!(conn.total_changes(), before);
        assert_eq!(
            position(&conn, SERVER_ID).expect("读取位置"),
            CachePosition::Since(8)
        );
    }

    #[test]
    fn group_delete_applies_affected_device_changes() {
        let mut conn = connection();
        apply_test_snapshot(
            &mut conn,
            0,
            vec![group(1, "一组", 1)],
            vec![device(1, Some(1), 1)],
        );
        let batch = SyncBatch {
            server_version: 1,
            operations: vec![operation(
                1,
                ChangeSet {
                    upsert_devices: vec![device(1, None, 2)],
                    delete_group_ids: vec![1],
                    ..ChangeSet::default()
                },
            )],
            has_more: false,
        };

        apply_batch(&mut conn, SERVER_ID, 0, &batch).expect("应用组删除");

        assert!(repository::list_groups(&conn).expect("读取分组").is_empty());
        let device = repository::get_device(&conn, 1).expect("读取受影响设备");
        assert_eq!(device.group_id, None);
        assert_eq!(device.entity_version, 2);
    }
}
