use std::collections::BTreeMap;

use chrono::{DateTime, SecondsFormat, Utc};
use livemon_protocol::{OperationRecord, Snapshot, SnapshotPayload, SCHEMA_VERSION};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::cos::config::join_key;
use crate::cos::transport::CosClient;
use crate::credentials::{random_hex, sha256_hex};
use crate::error::{ManagerError, ManagerResult};
use crate::models::{CosArchiveStatus, CosSnapshotInfo, CosTestResult};
use crate::repository;

pub const LOG_SEGMENT_SIZE: i64 = 1000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct CosManifest {
    pub schema_version: u16,
    pub server_version: i64,
    pub snapshot_key: String,
    pub sha256: String,
    pub generated_at: String,
}

pub(crate) struct VerifiedManifest {
    pub manifest: CosManifest,
}

#[derive(Debug)]
pub(crate) struct OutboxTask {
    pub id: i64,
    pub object_type: String,
    pub first_version: i64,
    pub last_version: i64,
    pub object_key: String,
    pub payload: Vec<u8>,
    pub retry_count: i64,
    pub next_retry_at: i64,
}

impl OutboxTask {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            object_type: row.get(1)?,
            first_version: row.get(2)?,
            last_version: row.get(3)?,
            object_key: row.get(4)?,
            payload: row.get(5)?,
            retry_count: row.get(6)?,
            next_retry_at: row.get(7)?,
        })
    }
}

#[derive(Debug, Default)]
pub(crate) struct PersistentState {
    pub paused: bool,
    pub switch_active: bool,
    pub switch_baseline_version: Option<i64>,
    pub switch_manifest_json: Option<String>,
    pub last_success_version: Option<i64>,
    pub last_success_at: Option<String>,
    pub last_error: Option<String>,
}

impl PersistentState {
    fn from_row(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            paused: row.get::<_, i64>(0)? != 0,
            switch_active: row.get::<_, i64>(1)? != 0,
            switch_baseline_version: row.get(2)?,
            switch_manifest_json: row.get(3)?,
            last_success_version: row.get(4)?,
            last_success_at: row.get(5)?,
            last_error: row.get(6)?,
        })
    }
}

pub(crate) struct ListedObject {
    pub key: String,
    pub last_modified: String,
}

pub fn state(connection: &Connection) -> ManagerResult<PersistentState> {
    Ok(connection.query_row(
        "SELECT worker_paused, switch_active, switch_baseline_version, switch_manifest_json,
            last_success_version, last_success_at, last_error FROM cos_state WHERE id = 1",
        [],
        PersistentState::from_row,
    )?)
}

pub fn status(connection: &Connection, running: bool) -> ManagerResult<CosArchiveStatus> {
    let state = state(connection)?;
    let pending = connection.query_row("SELECT COUNT(*) FROM cos_outbox", [], |row| row.get(0))?;
    let configured = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM cos_config WHERE id = 1)",
        [],
        |row| row.get::<_, i64>(0),
    )? != 0;
    Ok(CosArchiveStatus {
        pending,
        last_success_version: state.last_success_version,
        last_success_at: state.last_success_at,
        last_error: state.last_error,
        running,
        paused: state.paused,
        configured,
        switch_active: state.switch_active,
        switch_baseline_version: state.switch_baseline_version,
    })
}

pub fn after_business_write(
    transaction: &Transaction<'_>,
    server_version: i64,
) -> ManagerResult<()> {
    if server_version % LOG_SEGMENT_SIZE != 0 {
        return Ok(());
    }
    let first_version = server_version - LOG_SEGMENT_SIZE + 1;
    let operations =
        repository::operations_since(transaction, first_version - 1, LOG_SEGMENT_SIZE)?;
    if operations.len() != LOG_SEGMENT_SIZE as usize
        || operations.first().map(|item| item.server_version) != Some(first_version)
        || operations.last().map(|item| item.server_version) != Some(server_version)
    {
        return Err(ManagerError::protocol(
            "ARCHIVE_LOG_GAP",
            "日志归档段存在版本缺口，业务事务已取消",
        ));
    }
    let mut payload = Vec::new();
    for operation in operations {
        serde_json::to_writer(&mut payload, &operation)?;
        payload.push(b'\n');
    }
    let created_at = file_timestamp();
    let object_key = join_key(
        &archive_prefix(transaction)?,
        &format!("logs/{first_version}-{server_version}_{created_at}.jsonl"),
    );
    insert_task(
        transaction,
        "log_segment",
        first_version,
        server_version,
        object_key,
        payload,
    )?;
    enqueue_snapshot(transaction, server_version)
}

pub fn make_snapshot(connection: &Connection, server_version: i64) -> ManagerResult<Snapshot> {
    let payload = SnapshotPayload {
        schema_version: SCHEMA_VERSION,
        server_version,
        generated_at: utc_now(),
        groups: repository::list_groups(connection)?,
        devices: repository::list_devices(connection)?,
    };
    let sha256 = sha256_hex(&serde_json::to_vec(&payload)?);
    Ok(Snapshot { payload, sha256 })
}

pub fn enqueue_manual_snapshot(connection: &mut Connection) -> ManagerResult<i64> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version = repository::current_version(&transaction)?;
    if version == 0 {
        return Err(ManagerError::protocol(
            "NO_BUSINESS_CHANGES",
            "尚无业务更新，不生成空快照",
        ));
    }
    let state = state(&transaction)?;
    if state.last_success_version == Some(version) {
        return Err(ManagerError::protocol(
            "SNAPSHOT_EXISTS",
            "当前业务版本已经归档，无需重复生成快照",
        ));
    }
    let queued: i64 = transaction.query_row(
        "SELECT COUNT(*) FROM cos_outbox WHERE object_type = 'snapshot' AND last_version = ?1",
        [version],
        |row| row.get(0),
    )?;
    if queued > 0 {
        return Err(ManagerError::protocol(
            "SNAPSHOT_QUEUED",
            "当前业务版本的快照已在归档队列中",
        ));
    }
    enqueue_snapshot(&transaction, version)?;
    transaction.commit()?;
    Ok(version)
}

fn enqueue_snapshot(transaction: &Transaction<'_>, version: i64) -> ManagerResult<()> {
    let snapshot = make_snapshot(transaction, version)?;
    let object_key = join_key(
        &archive_prefix(transaction)?,
        &format!("snapshots/{version}_{}.json", file_timestamp()),
    );
    insert_task(
        transaction,
        "snapshot",
        version,
        version,
        object_key,
        serde_json::to_vec(&snapshot)?,
    )
}

fn insert_task(
    transaction: &Transaction<'_>,
    object_type: &str,
    first_version: i64,
    last_version: i64,
    object_key: String,
    payload: Vec<u8>,
) -> ManagerResult<()> {
    transaction.execute(
        "INSERT INTO cos_outbox (
            object_type, first_version, last_version, object_key, payload, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            object_type,
            first_version,
            last_version,
            object_key,
            payload,
            utc_now(),
        ],
    )?;
    Ok(())
}

fn archive_prefix(connection: &Connection) -> ManagerResult<String> {
    Ok(connection
        .query_row(
            "SELECT object_prefix FROM cos_config WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or_else(|| crate::cos::config::DEFAULT_PREFIX.to_owned()))
}

pub fn next_task(connection: &Connection) -> ManagerResult<Option<OutboxTask>> {
    let task = connection
        .query_row(
            "SELECT outbox_id, object_type, first_version, last_version, object_key, payload,
                retry_count, next_retry_at FROM cos_outbox ORDER BY outbox_id LIMIT 1",
            [],
            OutboxTask::from_row,
        )
        .optional()?;
    Ok(task.filter(|task| task.next_retry_at <= Utc::now().timestamp()))
}

pub fn upload_task(client: &CosClient, task: &OutboxTask) -> ManagerResult<Option<CosManifest>> {
    match task.object_type.as_str() {
        "log_segment" => {
            verify_log_segment(task)?;
            client.put(&task.object_key, task.payload.clone())?;
            Ok(None)
        }
        "snapshot" => upload_snapshot(client, task).map(Some),
        _ => Err(ManagerError::protocol(
            "ARCHIVE_OBJECT_TYPE",
            "归档队列包含未知对象类型",
        )),
    }
}

fn verify_log_segment(task: &OutboxTask) -> ManagerResult<()> {
    let expected_count = task.last_version - task.first_version + 1;
    let mut actual_count = 0_i64;
    for (index, line) in task
        .payload
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .enumerate()
    {
        let operation: OperationRecord = serde_json::from_slice(line).map_err(|_| {
            ManagerError::protocol("ARCHIVE_LOG_SCHEMA", "日志归档段包含无效 JSONL")
        })?;
        let expected_version = task.first_version + index as i64;
        if operation.server_version != expected_version {
            return Err(ManagerError::protocol(
                "ARCHIVE_LOG_GAP",
                "日志归档段版本不连续",
            ));
        }
        actual_count += 1;
    }
    if actual_count != expected_count || expected_count <= 0 {
        return Err(ManagerError::protocol(
            "ARCHIVE_LOG_RANGE",
            "日志归档段版本范围与内容行数不一致",
        ));
    }
    Ok(())
}

pub fn rebase_outbox_keys(
    transaction: &Transaction<'_>,
    old_prefix: &str,
    new_prefix: &str,
) -> ManagerResult<()> {
    if old_prefix == new_prefix {
        return Ok(());
    }
    let mut statement = transaction.prepare("SELECT outbox_id, object_key FROM cos_outbox")?;
    let tasks = statement
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(statement);
    for (task_id, object_key) in tasks {
        let old_root = if old_prefix.is_empty() {
            String::new()
        } else {
            format!("{old_prefix}/")
        };
        let suffix = object_key.strip_prefix(&old_root).ok_or_else(|| {
            ManagerError::protocol("COS_PREFIX_CONFLICT", "归档队列对象键不属于原对象前缀")
        })?;
        let rebased = join_key(new_prefix, suffix);
        transaction.execute(
            "UPDATE cos_outbox SET object_key = ?2 WHERE outbox_id = ?1",
            params![task_id, rebased],
        )?;
    }
    Ok(())
}

fn upload_snapshot(client: &CosClient, task: &OutboxTask) -> ManagerResult<CosManifest> {
    let snapshot = verify_snapshot(&task.payload, None)?;
    if snapshot.payload.server_version != task.last_version {
        return Err(ManagerError::protocol(
            "ARCHIVE_VERSION",
            "快照任务版本与内容不一致",
        ));
    }
    client.put(&task.object_key, task.payload.clone())?;
    let readback = client.get(&task.object_key)?.ok_or_else(|| {
        ManagerError::protocol("COS_READBACK_MISSING", "快照 PUT 后 GET 未找到对象")
    })?;
    if readback != task.payload {
        return Err(ManagerError::protocol(
            "COS_READBACK_CORRUPT",
            "快照 PUT 后 GET 读回内容不一致",
        ));
    }
    let verified = verify_snapshot(&readback, Some(&snapshot.sha256))?;
    if let Some(existing) = read_manifest(client)? {
        if existing.manifest.server_version > snapshot.payload.server_version {
            return Err(ManagerError::protocol(
                "COS_VERSION_REGRESSION",
                "远端 manifest 版本高于待归档快照，已阻止版本回退",
            ));
        }
        if existing.manifest.server_version == snapshot.payload.server_version
            && (existing.manifest.snapshot_key != task.object_key
                || existing.manifest.sha256 != verified.sha256)
        {
            return Err(ManagerError::protocol(
                "COS_MANIFEST_CONFLICT",
                "远端同版本 manifest 指向其他快照",
            ));
        }
    }
    Ok(CosManifest {
        schema_version: SCHEMA_VERSION,
        server_version: snapshot.payload.server_version,
        snapshot_key: task.object_key.clone(),
        sha256: verified.sha256,
        generated_at: snapshot.payload.generated_at,
    })
}

pub fn complete_task(
    connection: &mut Connection,
    task: &OutboxTask,
    manifest: Option<CosManifest>,
) -> ManagerResult<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(ref manifest) = manifest {
        let client_key = manifest.snapshot_key.clone();
        transaction.execute(
            "INSERT INTO cos_snapshots (object_key, server_version, created_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(object_key) DO UPDATE SET
                server_version = excluded.server_version, created_at = excluded.created_at",
            params![client_key, manifest.server_version, utc_now()],
        )?;
    }
    let changed = transaction.execute("DELETE FROM cos_outbox WHERE outbox_id = ?1", [task.id])?;
    if changed != 1 {
        return Err(ManagerError::protocol(
            "ARCHIVE_TASK_CHANGED",
            "归档任务已被其他操作变更",
        ));
    }
    if let Some(ref manifest) = manifest {
        // 只有远端 manifest 写入成功后，服务层才会提交这里的本地完成状态。
        transaction.execute(
            "UPDATE cos_state SET last_success_version = ?1, last_success_at = ?2,
                last_error = NULL WHERE id = 1",
            params![manifest.server_version, utc_now()],
        )?;
    } else {
        transaction.execute("UPDATE cos_state SET last_error = NULL WHERE id = 1", [])?;
    }
    transaction.commit()?;
    Ok(())
}

pub fn record_failure(
    connection: &Connection,
    task: Option<&OutboxTask>,
    error: &ManagerError,
) -> ManagerResult<()> {
    let message = error.to_string();
    if let Some(task) = task {
        let shift = task.retry_count.clamp(0, 8) as u32;
        let delay = 2_i64.pow(shift).min(300);
        transaction_execute_failure(connection, task.id, delay, &message)?;
    }
    connection.execute(
        "UPDATE cos_state SET last_error = ?1 WHERE id = 1",
        [message],
    )?;
    Ok(())
}

fn transaction_execute_failure(
    connection: &Connection,
    task_id: i64,
    delay: i64,
    message: &str,
) -> ManagerResult<()> {
    connection.execute(
        "UPDATE cos_outbox SET retry_count = retry_count + 1,
            next_retry_at = ?2, last_error = ?3 WHERE outbox_id = ?1",
        params![task_id, Utc::now().timestamp() + delay, message],
    )?;
    Ok(())
}

pub fn test_client(client: &CosClient) -> ManagerResult<CosTestResult> {
    let probe_key = join_key(
        client.prefix(),
        &format!(".connection-test/{}.txt", random_hex(12)?),
    );
    let probe_body = b"livemon-cos-local-connection-probe".to_vec();
    client.put(&probe_key, probe_body.clone())?;
    let read_result = client.get(&probe_key).and_then(|value| {
        if value.as_deref() == Some(probe_body.as_slice()) {
            Ok(())
        } else {
            Err(ManagerError::protocol(
                "COS_PROBE_CORRUPT",
                "COS 连接测试临时对象读回内容不一致",
            ))
        }
    });
    let delete_result = client.delete(&probe_key);
    read_result?;
    delete_result?;
    let manifest = read_manifest(client)?;
    Ok(CosTestResult {
        manifest_version: manifest.as_ref().map(|item| item.manifest.server_version),
        manifest_validated: manifest.is_some(),
    })
}

pub fn read_manifest(client: &CosClient) -> ManagerResult<Option<VerifiedManifest>> {
    let manifest_key = join_key(client.prefix(), "manifest/latest.json");
    let Some(bytes) = client.get(&manifest_key)? else {
        return Ok(None);
    };
    let manifest: CosManifest = serde_json::from_slice(&bytes).map_err(|_| {
        ManagerError::protocol("COS_MANIFEST_SCHEMA", "manifest/latest.json schema 无效")
    })?;
    validate_manifest_shape(client.prefix(), &manifest)?;
    let snapshot_key = manifest.snapshot_key.clone();
    let snapshot_bytes = client.get(&snapshot_key)?.ok_or_else(|| {
        ManagerError::protocol("COS_SNAPSHOT_MISSING", "manifest 引用的快照不存在")
    })?;
    let snapshot = verify_snapshot(&snapshot_bytes, Some(&manifest.sha256))?;
    if snapshot.payload.schema_version != manifest.schema_version
        || snapshot.payload.server_version != manifest.server_version
    {
        return Err(ManagerError::protocol(
            "COS_MANIFEST_VERSION",
            "manifest 与快照的 schema_version 或 server_version 不一致",
        ));
    }
    Ok(Some(VerifiedManifest { manifest }))
}

fn validate_manifest_shape(prefix: &str, manifest: &CosManifest) -> ManagerResult<()> {
    let snapshot_root = join_key(prefix, "snapshots/");
    let valid_key = manifest.snapshot_key.starts_with(&snapshot_root)
        && !manifest.snapshot_key.contains("..")
        && !manifest.snapshot_key.contains('\\');
    let valid_sha = manifest.sha256.len() == 64
        && manifest
            .sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if manifest.schema_version != SCHEMA_VERSION
        || manifest.server_version < 0
        || !valid_key
        || !valid_sha
        || DateTime::parse_from_rfc3339(&manifest.generated_at).is_err()
    {
        return Err(ManagerError::protocol(
            "COS_MANIFEST_SCHEMA",
            "manifest schema、对象键、SHA-256 或版本格式无效",
        ));
    }
    Ok(())
}

fn verify_snapshot(bytes: &[u8], expected_sha: Option<&str>) -> ManagerResult<Snapshot> {
    let snapshot: Snapshot = serde_json::from_slice(bytes)
        .map_err(|_| ManagerError::protocol("COS_SNAPSHOT_SCHEMA", "快照 JSON schema 无效"))?;
    let actual_sha = sha256_hex(&serde_json::to_vec(&snapshot.payload)?);
    if snapshot.payload.schema_version != SCHEMA_VERSION
        || snapshot.payload.server_version < 0
        || DateTime::parse_from_rfc3339(&snapshot.payload.generated_at).is_err()
        || snapshot.sha256 != actual_sha
        || expected_sha.is_some_and(|expected| expected != actual_sha)
    {
        return Err(ManagerError::protocol(
            "COS_SNAPSHOT_SHA256",
            "快照 SHA-256、schema 或版本校验失败",
        ));
    }
    Ok(snapshot)
}

pub fn prefix_has_objects(client: &CosClient) -> ManagerResult<bool> {
    let prefix = if client.prefix().is_empty() {
        String::new()
    } else {
        format!("{}/", client.prefix())
    };
    let query = BTreeMap::from([
        ("list-type".to_owned(), "2".to_owned()),
        ("max-keys".to_owned(), "1".to_owned()),
        ("prefix".to_owned(), prefix),
    ]);
    Ok(!list_page(client, query)?.0.is_empty())
}

pub fn list_snapshots(client: &CosClient) -> ManagerResult<Vec<CosSnapshotInfo>> {
    let current = read_manifest(client)?.map(|item| item.manifest.snapshot_key);
    let snapshot_prefix = join_key(client.prefix(), "snapshots/");
    let mut token = None;
    let mut output = Vec::new();
    loop {
        let mut query = BTreeMap::from([
            ("list-type".to_owned(), "2".to_owned()),
            ("max-keys".to_owned(), "1000".to_owned()),
            ("prefix".to_owned(), snapshot_prefix.clone()),
        ]);
        if let Some(token) = token {
            query.insert("continuation-token".to_owned(), token);
        }
        let (objects, next_token) = list_page(client, query)?;
        for object in objects {
            let version = object
                .key
                .rsplit('/')
                .next()
                .and_then(|name| name.split('_').next())
                .and_then(|version| version.parse::<i64>().ok())
                .unwrap_or(-1);
            output.push(CosSnapshotInfo {
                current: current.as_deref() == Some(object.key.as_str()),
                object_key: object.key,
                server_version: version,
                last_modified: object.last_modified,
            });
        }
        match next_token {
            Some(next) => token = Some(next),
            None => break,
        }
    }
    output.sort_by_key(|item| std::cmp::Reverse(item.server_version));
    Ok(output)
}

fn list_page(
    client: &CosClient,
    query: BTreeMap<String, String>,
) -> ManagerResult<(Vec<ListedObject>, Option<String>)> {
    let bytes = client.list(query)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| {
        ManagerError::protocol("COS_LIST_SCHEMA", "COS List Objects 响应不是 UTF-8")
    })?;
    let document = roxmltree::Document::parse(text)
        .map_err(|_| ManagerError::protocol("COS_LIST_SCHEMA", "COS List Objects XML 无效"))?;
    let root = document.root_element();
    let mut objects = Vec::new();
    for node in root
        .children()
        .filter(|node| node.tag_name().name() == "Contents")
    {
        let key = child_text(node, "Key")
            .ok_or_else(|| ManagerError::protocol("COS_LIST_SCHEMA", "COS 对象列表缺少 Key"))?;
        objects.push(ListedObject {
            key: key.to_owned(),
            last_modified: child_text(node, "LastModified")
                .unwrap_or_default()
                .to_owned(),
        });
    }
    let truncated = child_text(root, "IsTruncated")
        .map(|value| value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let next_token = if truncated {
        Some(
            child_text(root, "NextContinuationToken")
                .ok_or_else(|| {
                    ManagerError::protocol("COS_LIST_SCHEMA", "COS 分页列表缺少继续令牌")
                })?
                .to_owned(),
        )
    } else {
        None
    };
    Ok((objects, next_token))
}

fn child_text<'a>(node: roxmltree::Node<'a, 'a>, name: &str) -> Option<&'a str> {
    node.children()
        .find(|child| child.tag_name().name() == name)
        .and_then(|child| child.text())
}

pub fn utc_now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn file_timestamp() -> String {
    Utc::now().format("%Y%m%dT%H%M%S%3fZ").to_string()
}
