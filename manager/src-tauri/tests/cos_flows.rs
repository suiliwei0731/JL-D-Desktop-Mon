use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use livemon_manager_lib::auth::AuthService;
use livemon_manager_lib::cos::{CosRequest, CosResponse, CosService, CosTransport};
use livemon_manager_lib::models::CosConfigInput;
use livemon_protocol::{
    Action, DeviceInput, IssuedSession, Request, ResponseBody, Snapshot, SnapshotPayload,
    SCHEMA_VERSION,
};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const PSEUDO_SECRET_ID: &str = "PSEUDO_COS_SECRET_ID";
const PSEUDO_SECRET_KEY: &str = "PSEUDO_COS_SECRET_KEY";
const TEST_PASSWORD: &str = "pseudo-task22-password";
const TEST_ADDR: &str = "127.0.0.1:47650";
const BUCKET: &str = "jl-d-1432296263";
const REGION: &str = "ap-shanghai";

#[derive(Default)]
struct MockState {
    buckets: BTreeMap<String, BTreeMap<String, Vec<u8>>>,
    calls: Vec<String>,
    fail_puts: usize,
    corrupt_once: Option<String>,
    corrupt_always: Option<String>,
}

#[derive(Default)]
struct MockTransport {
    state: Mutex<MockState>,
}

impl MockTransport {
    fn host(bucket: &str) -> String {
        format!("{bucket}.cos.{REGION}.myqcloud.com")
    }

    fn object(&self, host: &str, key: &str) -> Option<Vec<u8>> {
        self.state
            .lock()
            .expect("mock 状态")
            .buckets
            .get(host)
            .and_then(|objects| objects.get(key))
            .cloned()
    }

    fn insert(&self, host: &str, key: String, body: Vec<u8>) {
        self.state
            .lock()
            .expect("mock 状态")
            .buckets
            .entry(host.to_owned())
            .or_default()
            .insert(key, body);
    }

    fn copy_bucket(&self, source: &str, target: &str) {
        let mut state = self.state.lock().expect("mock 状态");
        let copied = state.buckets.get(source).cloned().unwrap_or_default();
        state.buckets.insert(target.to_owned(), copied);
    }

    fn calls(&self) -> Vec<String> {
        self.state.lock().expect("mock 状态").calls.clone()
    }
}

impl CosTransport for MockTransport {
    fn send(&self, request: CosRequest) -> livemon_manager_lib::error::ManagerResult<CosResponse> {
        let host = reqwest::Url::parse(&request.url)
            .expect("mock 请求 URL")
            .host_str()
            .expect("mock 请求 host")
            .to_owned();
        let mut state = self.state.lock().expect("mock 状态");
        state.calls.push(format!(
            "{} {} {}",
            request.method, host, request.object_key
        ));
        if request.method == "PUT" && state.fail_puts > 0 {
            state.fail_puts -= 1;
            return Err(livemon_manager_lib::error::ManagerError::protocol(
                "COS_NETWORK",
                "伪 COS 网络故障",
            ));
        }
        let corrupt_once = request.method == "GET"
            && state.corrupt_once.as_deref() == Some(request.object_key.as_str());
        let corrupt_always = request.method == "GET"
            && state.corrupt_always.as_deref() == Some(request.object_key.as_str());
        if corrupt_once {
            state.corrupt_once = None;
        }
        let objects = state.buckets.entry(host).or_default();
        match request.method.as_str() {
            "PUT" => {
                objects.insert(request.object_key, request.body);
                Ok(CosResponse {
                    status: 200,
                    body: Vec::new(),
                })
            }
            "DELETE" => {
                objects.remove(&request.object_key);
                Ok(CosResponse {
                    status: 204,
                    body: Vec::new(),
                })
            }
            "GET" if request.object_key.is_empty() => {
                let prefix = request.query.get("prefix").cloned().unwrap_or_default();
                let mut body = String::from("<?xml version=\"1.0\"?><ListBucketResult>");
                for (key, _) in objects.range(prefix.clone()..) {
                    if !key.starts_with(&prefix) {
                        break;
                    }
                    body.push_str(&format!(
                        "<Contents><Key>{key}</Key><LastModified>2026-12-07T00:00:00.000Z</LastModified></Contents>"
                    ));
                }
                body.push_str("<IsTruncated>false</IsTruncated></ListBucketResult>");
                Ok(CosResponse {
                    status: 200,
                    body: body.into_bytes(),
                })
            }
            "GET" => {
                let Some(mut body) = objects.get(&request.object_key).cloned() else {
                    return Ok(CosResponse {
                        status: 404,
                        body: Vec::new(),
                    });
                };
                if corrupt_always || corrupt_once {
                    body = corrupt_snapshot(body);
                }
                Ok(CosResponse { status: 200, body })
            }
            _ => Ok(CosResponse {
                status: 400,
                body: Vec::new(),
            }),
        }
    }
}

fn corrupt_snapshot(body: Vec<u8>) -> Vec<u8> {
    if let Ok(mut snapshot) = serde_json::from_slice::<Snapshot>(&body) {
        snapshot.payload.server_version += 1;
        return serde_json::to_vec(&snapshot).expect("构造损坏伪快照");
    }
    let mut body = body;
    if let Some(last) = body.last_mut() {
        *last = b'!';
    }
    body
}

fn setup() -> (TempDir, Arc<AuthService>, CosService, Arc<MockTransport>) {
    let directory = tempfile::tempdir().expect("创建 COS 测试目录");
    let (auth, _) = AuthService::initialize(&directory.path().join("manager.db"))
        .expect("初始化 COS 测试数据库");
    let auth = Arc::new(auth);
    let mock = Arc::new(MockTransport::default());
    let cos = CosService::with_transport(auth.clone(), mock.clone());
    (directory, auth, cos, mock)
}

fn input(bucket: &str) -> CosConfigInput {
    CosConfigInput {
        bucket: bucket.to_owned(),
        region: REGION.to_owned(),
        endpoint: None,
        object_prefix: "livemon".to_owned(),
        secret_id: PSEUDO_SECRET_ID.to_owned(),
        secret_key: PSEUDO_SECRET_KEY.to_owned(),
    }
}

fn save(cos: &CosService) {
    cos.save_config(input(BUCKET)).expect("保存伪 COS 配置");
}

fn setup_with_session() -> (
    TempDir,
    Arc<AuthService>,
    CosService,
    Arc<MockTransport>,
    IssuedSession,
) {
    let directory = tempfile::tempdir().expect("创建 COS 会话测试目录");
    let path = directory.path().join("manager.db");
    let (service, accounts) = AuthService::initialize(&path).expect("初始化 COS 会话数据库");
    let response = service.handle_request(
        Request::new(Action::ChangeInitialPassword {
            username: "admin01".to_owned(),
            old_password: accounts[0].password.clone(),
            new_password: TEST_PASSWORD.to_owned(),
            console_id: "pseudo-cos-console".to_owned(),
        }),
        TEST_ADDR.to_owned(),
    );
    let session = match response.body {
        ResponseBody::Session(session) => session,
        other => panic!("改密失败: {other:?}"),
    };
    let auth = Arc::new(service);
    let mock = Arc::new(MockTransport::default());
    let cos = CosService::with_transport(auth.clone(), mock.clone());
    (directory, auth, cos, mock, session)
}

fn seed_versions(path: &std::path::Path, last_version: i64) {
    let mut connection = Connection::open(path).expect("打开伪业务数据库");
    let transaction = connection.transaction().expect("开启伪业务事务");
    let current: i64 = transaction
        .query_row(
            "SELECT COALESCE(MAX(server_version), 0) FROM operation_log",
            [],
            |row| row.get(0),
        )
        .expect("读取伪业务版本");
    for version in (current + 1)..=last_version {
        transaction
            .execute(
                "INSERT INTO operation_log (
                    operation_id, server_version, actor_username, console_id, operation_type,
                    entity_id, before_json, after_json, changes_json, result_json, created_at
                 ) VALUES (?1, ?2, 'pseudo-admin', 'pseudo-console', 'device_update', ?3,
                    'null', 'null', ?4, 'null', '2026-12-07T00:00:00.000Z')",
                params![
                    format!("pseudo-operation-{version}"),
                    version,
                    version.to_string(),
                    r#"{"upsert_devices":[],"upsert_groups":[],"delete_device_ids":[],"delete_group_ids":[]}"#,
                ],
            )
            .expect("写入伪业务日志");
    }
    transaction
        .execute(
            "UPDATE sync_meta SET server_version = ?1 WHERE id = 1",
            [last_version],
        )
        .expect("推进伪业务版本");
    transaction.commit().expect("提交伪业务版本");
}

fn create_device(auth: &AuthService, session: &IssuedSession, operation_id: &str) -> i64 {
    let response = auth.handle_request(
        Request::new(Action::DeviceCreate {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id: operation_id.to_owned(),
            input: DeviceInput {
                device_name: "伪直播设备".to_owned(),
                hostname: format!("pseudo-{operation_id}"),
                ip_address: "192.0.2.80".to_owned(),
                group_id: None,
                remark: String::new(),
            },
        }),
        TEST_ADDR.to_owned(),
    );
    match response.body {
        ResponseBody::Write { result } => result.server_version,
        other => panic!("业务写入失败: {other:?}"),
    }
}

fn process_all(cos: &CosService) {
    for _ in 0..10 {
        if !cos.process_once().expect("处理 COS outbox") {
            return;
        }
    }
    panic!("outbox 未在预期轮次内清空");
}

fn put_verified_manifest(mock: &MockTransport, host: &str, version: i64) {
    let payload = SnapshotPayload {
        schema_version: SCHEMA_VERSION,
        server_version: version,
        generated_at: "2026-12-07T00:00:00.000Z".to_owned(),
        groups: Vec::new(),
        devices: Vec::new(),
    };
    let sha256 = Sha256::digest(serde_json::to_vec(&payload).expect("伪快照 JSON"))
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let snapshot = Snapshot {
        payload,
        sha256: sha256.clone(),
    };
    let key = format!("livemon/snapshots/{version}_pseudo.json");
    mock.insert(
        host,
        key.clone(),
        serde_json::to_vec(&snapshot).expect("伪快照字节"),
    );
    let manifest = serde_json::json!({
        "schema_version": SCHEMA_VERSION,
        "server_version": version,
        "snapshot_key": key,
        "sha256": sha256,
        "generated_at": "2026-12-07T00:00:00.000Z",
    });
    mock.insert(
        host,
        "livemon/manifest/latest.json".to_owned(),
        serde_json::to_vec(&manifest).expect("伪 manifest 字节"),
    );
}

#[cfg(windows)]
#[test]
fn dpapi_config_never_returns_or_persists_plain_secret_key() {
    let (_directory, _auth, cos, mock) = setup();
    let view = cos.save_config(input(BUCKET)).expect("保存 DPAPI 配置");
    assert!(view.configured);
    let serialized = serde_json::to_string(&view).expect("配置视图 JSON");
    assert!(!serialized.contains(PSEUDO_SECRET_ID));
    assert!(!serialized.contains(PSEUDO_SECRET_KEY));
    let connection = Connection::open(_directory.path().join("manager.db")).expect("打开配置库");
    let (legacy_id, encrypted_id, encrypted): (String, Vec<u8>, Vec<u8>) = connection
        .query_row(
            "SELECT secret_id, secret_id_dpapi, secret_key_dpapi FROM cos_config WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .expect("读取 DPAPI 密文");
    assert!(legacy_id.is_empty());
    assert_ne!(encrypted_id, PSEUDO_SECRET_ID.as_bytes());
    assert!(!String::from_utf8_lossy(&encrypted_id).contains(PSEUDO_SECRET_ID));
    assert_ne!(encrypted, PSEUDO_SECRET_KEY.as_bytes());
    assert!(!String::from_utf8_lossy(&encrypted).contains(PSEUDO_SECRET_KEY));
    let blank = CosConfigInput {
        secret_id: String::new(),
        secret_key: String::new(),
        ..input(BUCKET)
    };
    let result = cos
        .test_connection(blank)
        .expect("重启读取 DPAPI 并测试伪 COS");
    assert!(!result.manifest_validated);
    assert!(mock.calls().iter().any(|call| call.starts_with("PUT ")));
    assert!(!mock
        .calls()
        .iter()
        .any(|call| call.contains("manifest/latest.json") && call.starts_with("PUT")));
    assert!(cos
        .save_config(CosConfigInput {
            endpoint: Some("http://jl-d-1432296263.cos.ap-shanghai.myqcloud.com".to_owned()),
            ..input(BUCKET)
        })
        .is_err());
    assert!(cos
        .save_config(CosConfigInput {
            endpoint: Some("https://example.com".to_owned()),
            ..input(BUCKET)
        })
        .is_err());
}

#[test]
fn direct_save_cannot_bypass_precopied_bucket_switch_validation() {
    let (_directory, _auth, cos, _mock) = setup();
    save(&cos);
    let error = cos
        .save_config(CosConfigInput {
            bucket: "pseudo-unvalidated-target-123".to_owned(),
            secret_id: String::new(),
            secret_key: String::new(),
            ..input(BUCKET)
        })
        .expect_err("直接换桶必须被拒绝");
    assert_eq!(error.code(), "COS_SWITCH_REQUIRED");
    let error = cos
        .save_config(CosConfigInput {
            object_prefix: "unvalidated-prefix".to_owned(),
            secret_id: String::new(),
            secret_key: String::new(),
            ..input(BUCKET)
        })
        .expect_err("直接更换前缀必须被拒绝");
    assert_eq!(error.code(), "COS_SWITCH_REQUIRED");
    let current = cos.config().expect("原配置保持不变");
    assert_eq!(current.bucket, BUCKET);
    assert_eq!(current.object_prefix, "livemon");
    cos.save_config(CosConfigInput {
        secret_id: String::new(),
        secret_key: String::new(),
        ..input(BUCKET)
    })
    .expect("同位置更新凭证仍可使用普通保存");
}

#[test]
fn thousand_log_segment_outbox_survives_retry_restart_and_never_blocks_business() {
    let (directory, auth, cos, mock, session) = setup_with_session();
    save(&cos);
    seed_versions(&directory.path().join("manager.db"), 999);
    assert_eq!(create_device(&auth, &session, "pseudo-business-1000"), 1000);
    let connection = Connection::open(directory.path().join("manager.db")).expect("读取 outbox");
    let (log_payload, log_key): (Vec<u8>, String) = connection
        .query_row(
            "SELECT payload, object_key FROM cos_outbox WHERE object_type = 'log_segment'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("1000 条日志任务");
    assert_eq!(
        log_payload.iter().filter(|byte| **byte == b'\n').count(),
        1000
    );
    assert!(log_key.contains("logs/1-1000_"));
    assert_eq!(
        connection
            .query_row("SELECT COUNT(*) FROM cos_outbox", [], |row| row
                .get::<_, i64>(0))
            .expect("任务数"),
        2
    );
    drop(connection);

    mock.state.lock().expect("mock 状态").fail_puts = 1;
    assert!(cos.process_once().is_err());
    let connection = Connection::open(directory.path().join("manager.db")).expect("读取重试状态");
    assert_eq!(
        connection
            .query_row(
                "SELECT retry_count FROM cos_outbox ORDER BY outbox_id LIMIT 1",
                [],
                |row| row.get::<_, i64>(0)
            )
            .expect("重试次数"),
        1
    );
    drop(connection);
    assert_eq!(cos.status().expect("故障状态").pending, 2);

    drop(cos);
    drop(auth);
    let (reopened, _) =
        AuthService::initialize(&directory.path().join("manager.db")).expect("重启恢复同一数据库");
    let auth = Arc::new(reopened);
    let cos = CosService::with_transport(auth.clone(), mock.clone());
    assert_eq!(cos.status().expect("重启待传状态").pending, 2);
    assert_eq!(create_device(&auth, &session, "pseudo-business-1001"), 1001);
    cos.retry().expect("手动重试");
    process_all(&cos);
    assert_eq!(cos.status().expect("归档完成状态").pending, 0);
    assert_eq!(
        cos.status()
            .expect("最近 manifest 版本")
            .last_success_version,
        Some(1000)
    );
    assert_eq!(
        auth.sync_overview().expect("局域网业务版本").server_version,
        1001
    );
    let calls = mock.calls();
    let log_position = calls
        .iter()
        .position(|call| call.starts_with("PUT ") && call.contains("/logs/"))
        .expect("日志上传");
    let snapshot_position = calls
        .iter()
        .position(|call| call.starts_with("PUT ") && call.contains("/snapshots/"))
        .expect("快照上传");
    let manifest_position = calls
        .iter()
        .position(|call| call.starts_with("PUT ") && call.contains("manifest/latest.json"))
        .expect("manifest 上传");
    assert!(log_position < snapshot_position && snapshot_position < manifest_position);
}

#[test]
fn snapshot_is_read_back_before_manifest_and_corruption_leaves_pending_task() {
    let (directory, _auth, cos, mock) = setup();
    save(&cos);
    seed_versions(&directory.path().join("manager.db"), 1);
    cos.enqueue_manual_snapshot().expect("手动快照入队");
    let connection = Connection::open(directory.path().join("manager.db")).expect("读取快照键");
    let key: String = connection
        .query_row(
            "SELECT object_key FROM cos_outbox WHERE object_type = 'snapshot'",
            [],
            |row| row.get(0),
        )
        .expect("快照对象键");
    drop(connection);
    mock.state.lock().expect("mock 状态").corrupt_once = Some(key.clone());
    assert!(cos.process_once().is_err());
    assert!(mock
        .object(&MockTransport::host(BUCKET), "livemon/manifest/latest.json")
        .is_none());
    assert_eq!(cos.status().expect("损坏读回待传状态").pending, 1);
    cos.retry().expect("重试损坏读回");
    process_all(&cos);
    let manifest = mock
        .object(&MockTransport::host(BUCKET), "livemon/manifest/latest.json")
        .expect("校验后才写 manifest");
    let manifest: serde_json::Value = serde_json::from_slice(&manifest).expect("manifest JSON");
    assert_eq!(manifest["server_version"], 1);
    let tested = cos
        .test_connection(CosConfigInput {
            secret_id: String::new(),
            secret_key: String::new(),
            ..input(BUCKET)
        })
        .expect("测试已有 manifest");
    assert_eq!(tested.manifest_version, Some(1));
    assert!(tested.manifest_validated);
    assert!(!mock
        .calls()
        .iter()
        .any(|call| call.contains(".connection-test")
            && call.starts_with("PUT ")
            && mock
                .object(
                    &MockTransport::host(BUCKET),
                    call.split(' ').nth(2).unwrap_or_default()
                )
                .is_some()));
}

#[test]
fn worker_rejects_remote_version_regression() {
    let (directory, _auth, cos, mock) = setup();
    save(&cos);
    seed_versions(&directory.path().join("manager.db"), 1);
    cos.enqueue_manual_snapshot().expect("低版本快照入队");
    put_verified_manifest(&mock, &MockTransport::host(BUCKET), 2);
    let error = cos.process_once().expect_err("必须拒绝版本回退");
    assert_eq!(error.code(), "COS_VERSION_REGRESSION");
    let manifest = mock
        .object(&MockTransport::host(BUCKET), "livemon/manifest/latest.json")
        .expect("保留高版本 manifest");
    let manifest: serde_json::Value =
        serde_json::from_slice(&manifest).expect("高版本 manifest JSON");
    assert_eq!(manifest["server_version"], 2);
    assert_eq!(cos.status().expect("回退任务保留").pending, 1);
}

#[test]
fn switch_rejects_corrupt_snapshot_version_mismatch_and_unconfirmed_empty_prefix() {
    let (directory, _auth, cos, mock) = setup();
    save(&cos);
    seed_versions(&directory.path().join("manager.db"), 1);
    cos.enqueue_manual_snapshot().expect("基准快照");
    process_all(&cos);
    let source = MockTransport::host(BUCKET);

    let target_bucket = "pseudo-copy-target-123";
    let target = MockTransport::host(target_bucket);
    cos.begin_switch().expect("开始损坏快照换桶测试");
    mock.copy_bucket(&source, &target);
    let actual_key = mock
        .calls()
        .iter()
        .find_map(|call| {
            let key = call.split(' ').nth(2)?.to_owned();
            (call.starts_with("PUT ") && key.contains("/snapshots/")).then_some(key)
        })
        .expect("实际基准快照键");
    mock.state.lock().expect("mock 状态").corrupt_always = Some(actual_key);
    let error = cos
        .complete_switch(input(target_bucket), false)
        .expect_err("损坏预复制快照必须拒绝");
    assert_eq!(error.code(), "COS_SNAPSHOT_SHA256");
    assert_eq!(cos.config().expect("保留原配置").bucket, BUCKET);
    assert!(cos.status().expect("失败后暂停").paused);
    cos.cancel_switch().expect("取消损坏快照换桶");
    mock.state.lock().expect("mock 状态").corrupt_always = None;

    cos.begin_switch().expect("开始版本回退换桶测试");
    mock.copy_bucket(&source, &target);
    put_verified_manifest(&mock, &target, 0);
    let error = cos
        .complete_switch(input(target_bucket), false)
        .expect_err("版本不一致必须拒绝");
    assert_eq!(error.code(), "COS_SWITCH_VERSION_MISMATCH");
    assert_eq!(cos.config().expect("版本失败保留原配置").bucket, BUCKET);
    cos.cancel_switch().expect("取消版本回退换桶");

    cos.begin_switch().expect("开始空桶确认测试");
    let empty_bucket = "pseudo-empty-target-123";
    let error = cos
        .complete_switch(input(empty_bucket), false)
        .expect_err("空桶未确认必须拒绝");
    assert_eq!(error.code(), "COS_EMPTY_CONFIRM_REQUIRED");
    assert_eq!(cos.config().expect("空桶失败保留原配置").bucket, BUCKET);
    let accepted = cos
        .complete_switch(input(empty_bucket), true)
        .expect("明确确认后允许初始化空桶");
    assert_eq!(accepted.bucket, empty_bucket);
    assert!(!cos.status().expect("空桶切换后恢复").paused);
}

#[test]
fn precopied_switch_resumes_outbox_and_paused_period_does_not_block_lan_writes() {
    let (_directory, auth, cos, mock, session) = setup_with_session();
    save(&cos);
    assert_eq!(create_device(&auth, &session, "pseudo-switch-base"), 1);
    cos.enqueue_manual_snapshot().expect("基准快照入队");
    process_all(&cos);
    let source = MockTransport::host(BUCKET);
    cos.begin_switch().expect("暂停并记录基准");
    assert_eq!(
        cos.status().expect("换桶状态").switch_baseline_version,
        Some(1)
    );
    assert_eq!(
        create_device(&auth, &session, "pseudo-switch-during-pause"),
        2
    );
    cos.enqueue_manual_snapshot().expect("暂停期间新快照仍入队");
    assert_eq!(cos.status().expect("暂停保留任务").pending, 1);
    let target_bucket = "pseudo-valid-target-123";
    let target = MockTransport::host(target_bucket);
    // 仅由测试模拟用户预复制，程序本身没有跨桶复制调用。
    mock.copy_bucket(&source, &target);
    let view = cos
        .complete_switch(input(target_bucket), false)
        .expect("接受一致预复制目标");
    assert_eq!(view.bucket, target_bucket);
    assert!(!cos.status().expect("切换后恢复 worker").paused);
    process_all(&cos);
    assert_eq!(
        cos.status().expect("新桶续传完成").last_success_version,
        Some(2)
    );
    assert!(mock
        .object(&target, "livemon/manifest/latest.json")
        .is_some());
    assert!(mock
        .object(&source, "livemon/manifest/latest.json")
        .is_some());
}

#[test]
fn current_snapshot_delete_is_rejected_and_old_snapshot_can_be_deleted() {
    let (directory, _auth, cos, mock) = setup();
    save(&cos);
    seed_versions(&directory.path().join("manager.db"), 1);
    cos.enqueue_manual_snapshot().expect("旧快照入队");
    process_all(&cos);
    seed_versions(&directory.path().join("manager.db"), 2);
    cos.enqueue_manual_snapshot().expect("当前快照入队");
    process_all(&cos);
    let snapshots = cos.snapshots().expect("远端快照列表");
    assert_eq!(snapshots.len(), 2);
    let current = snapshots
        .iter()
        .find(|item| item.current)
        .expect("当前快照");
    let old = snapshots.iter().find(|item| !item.current).expect("旧快照");
    let error = cos
        .delete_snapshot(&current.object_key)
        .expect_err("当前快照删除保护");
    assert_eq!(error.code(), "COS_CURRENT_SNAPSHOT");
    assert!(mock
        .object(&MockTransport::host(BUCKET), &current.object_key)
        .is_some());
    cos.delete_snapshot(&old.object_key).expect("删除旧快照");
    assert!(mock
        .object(&MockTransport::host(BUCKET), &old.object_key)
        .is_none());
    assert!(mock
        .object(&MockTransport::host(BUCKET), "livemon/manifest/latest.json")
        .is_some());
}

#[test]
fn manual_snapshot_requires_business_changes_and_deduplicates_same_version() {
    let (directory, _auth, cos, _mock) = setup();
    save(&cos);
    assert_eq!(
        cos.enqueue_manual_snapshot()
            .expect_err("空库不快照")
            .code(),
        "NO_BUSINESS_CHANGES"
    );
    seed_versions(&directory.path().join("manager.db"), 1);
    cos.enqueue_manual_snapshot().expect("首个手动快照");
    assert_eq!(
        cos.enqueue_manual_snapshot()
            .expect_err("同版本去重")
            .code(),
        "SNAPSHOT_QUEUED"
    );
    assert_eq!(cos.status().expect("同版本仅一个任务").pending, 1);
}
