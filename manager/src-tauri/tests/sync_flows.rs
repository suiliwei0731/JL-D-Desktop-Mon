use livemon_manager_lib::auth::AuthService;
use livemon_protocol::{
    Action, AgentDeviceInput, DeviceInput, DeviceRecord, GroupInput, GroupRecord, IssuedSession,
    Request, Response, ResponseBody, Snapshot, SyncBatch, WriteResult, SCHEMA_VERSION,
};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const TEST_PASSWORD: &str = "pseudo-task21-password";
const TEST_ADDR: &str = "127.0.0.1:47650";

fn setup() -> (TempDir, AuthService, IssuedSession) {
    let directory = tempfile::tempdir().expect("创建同步测试目录");
    let (service, accounts) = AuthService::initialize(&directory.path().join("manager.db"))
        .expect("初始化同步测试数据库");
    let response = dispatch(
        &service,
        Action::ChangeInitialPassword {
            username: "admin01".to_owned(),
            old_password: accounts[0].password.clone(),
            new_password: TEST_PASSWORD.to_owned(),
            console_id: "pseudo-console-01".to_owned(),
        },
    );
    let session = match body(response) {
        ResponseBody::Session(session) => session,
        _ => panic!("测试改密应返回会话"),
    };
    (directory, service, session)
}

fn dispatch(service: &AuthService, action: Action) -> Response {
    service.handle_request(Request::new(action), TEST_ADDR.to_owned())
}

fn body(response: Response) -> ResponseBody {
    match response.body {
        ResponseBody::Error { code, message } => panic!("测试请求失败: {code} {message}"),
        body => body,
    }
}

fn error_code(response: Response) -> String {
    match response.body {
        ResponseBody::Error { code, .. } => code,
        _ => panic!("测试预期协议错误"),
    }
}

fn write_result(response: Response) -> WriteResult {
    match body(response) {
        ResponseBody::Write { result } => result,
        _ => panic!("测试预期写入结果"),
    }
}

fn sync_batch(response: Response) -> SyncBatch {
    match body(response) {
        ResponseBody::Sync { batch } => batch,
        _ => panic!("测试预期增量结果"),
    }
}

fn get_snapshot(service: &AuthService, session: &IssuedSession) -> Snapshot {
    match body(dispatch(
        service,
        Action::SyncSnapshot {
            username: session.info.username.clone(),
            token: session.token.clone(),
        },
    )) {
        ResponseBody::Snapshot { snapshot } => snapshot,
        _ => panic!("测试预期快照"),
    }
}

fn since(service: &AuthService, session: &IssuedSession, version: i64, limit: usize) -> Response {
    dispatch(
        service,
        Action::SyncSince {
            username: session.info.username.clone(),
            token: session.token.clone(),
            since_version: version,
            limit,
        },
    )
}

fn input(name: &str, hostname: &str, ip: &str, group_id: Option<i64>) -> DeviceInput {
    DeviceInput {
        device_name: name.to_owned(),
        hostname: hostname.to_owned(),
        ip_address: ip.to_owned(),
        group_id,
        remark: "伪设备备注".to_owned(),
    }
}

fn create_device(
    service: &AuthService,
    session: &IssuedSession,
    operation_id: &str,
    name: &str,
    hostname: &str,
    ip: &str,
    group_id: Option<i64>,
) -> DeviceRecord {
    let result = write_result(dispatch(
        service,
        Action::DeviceCreate {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id: operation_id.to_owned(),
            input: input(name, hostname, ip, group_id),
        },
    ));
    result
        .operation
        .expect("新增应写入审计")
        .changes
        .upsert_devices
        .first()
        .expect("新增应包含设备变更")
        .clone()
}

fn create_group(
    service: &AuthService,
    session: &IssuedSession,
    operation_id: &str,
    name: &str,
) -> GroupRecord {
    let result = write_result(dispatch(
        service,
        Action::GroupCreate {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id: operation_id.to_owned(),
            input: GroupInput {
                name: name.to_owned(),
                remark: "伪分组备注".to_owned(),
            },
        },
    ));
    result
        .operation
        .expect("新增分组应写入审计")
        .changes
        .upsert_groups
        .first()
        .expect("新增应包含分组变更")
        .clone()
}

fn update_action(
    session: &IssuedSession,
    operation_id: &str,
    device: &DeviceRecord,
    expected_version: i64,
    name: &str,
) -> Action {
    Action::DeviceUpdate {
        username: session.info.username.clone(),
        token: session.token.clone(),
        operation_id: operation_id.to_owned(),
        device_id: device.device_id,
        expected_version,
        input: input(name, &device.hostname, &device.ip_address, device.group_id),
    }
}

fn agent(name: &str, hostname: &str, ip: &str, group: &str) -> AgentDeviceInput {
    AgentDeviceInput {
        device_name: name.to_owned(),
        hostname: hostname.to_owned(),
        ip_address: ip.to_owned(),
        group_name: group.to_owned(),
        remark: "伪 Agent 备注".to_owned(),
    }
}

#[test]
fn group_names_are_unique_case_insensitively_without_generating_versions() {
    let (_directory, service, session) = setup();
    let first = create_group(&service, &session, "pseudo-group-unique-1", "直播一组");
    let second = create_group(&service, &session, "pseudo-group-unique-2", "直播二组");
    assert_eq!(
        error_code(dispatch(
            &service,
            Action::GroupCreate {
                username: session.info.username.clone(),
                token: session.token.clone(),
                operation_id: "pseudo-group-duplicate-create".to_owned(),
                input: GroupInput {
                    name: "直播一组".to_owned(),
                    remark: String::new(),
                },
            },
        )),
        "GROUP_NAME_CONFLICT"
    );
    assert_eq!(
        error_code(dispatch(
            &service,
            Action::GroupUpdate {
                username: session.info.username.clone(),
                token: session.token.clone(),
                operation_id: "pseudo-group-duplicate-update".to_owned(),
                group_id: second.group_id,
                expected_version: second.entity_version,
                input: GroupInput {
                    name: "直播一组".to_owned(),
                    remark: "不允许覆盖".to_owned(),
                },
            },
        )),
        "GROUP_NAME_CONFLICT"
    );
    assert_eq!(first.name, "直播一组");
    assert_eq!(
        service
            .sync_overview()
            .expect("重名失败后的版本")
            .server_version,
        2
    );
    let snapshot = get_snapshot(&service, &session);
    assert_eq!(snapshot.payload.groups.len(), 2);
    assert!(snapshot
        .payload
        .groups
        .iter()
        .any(|group| group.name == "直播二组"));
}

#[test]
fn existing_normal_group_table_gains_case_insensitive_unique_index() {
    let directory = tempfile::tempdir().expect("创建既有分组库测试目录");
    let path = directory.path().join("manager.db");
    let connection = Connection::open(&path).expect("创建既有分组表");
    connection
        .execute_batch(
            "CREATE TABLE groups (
                group_id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                remark TEXT NOT NULL,
                entity_version INTEGER NOT NULL DEFAULT 1
            );
            INSERT INTO groups (name, remark, entity_version) VALUES ('ExistingGroup', '', 1);",
        )
        .expect("写入既有正常分组");
    drop(connection);
    let (_service, _) = AuthService::initialize(&path).expect("迁移既有正常分组库");
    let connection = Connection::open(&path).expect("检查迁移后的唯一索引");
    assert!(connection
        .execute(
            "INSERT INTO groups (name, remark, entity_version) VALUES ('existinggroup', '', 1)",
            [],
        )
        .is_err());
    let names: Vec<String> = connection
        .prepare("SELECT name FROM groups")
        .expect("读取既有分组")
        .query_map([], |row| row.get(0))
        .expect("查询既有分组")
        .collect::<Result<_, _>>()
        .expect("收集既有分组");
    assert_eq!(names, vec!["ExistingGroup"]);
}

#[test]
fn device_create_update_delete_have_continuous_versions_and_full_audit() {
    let (_directory, service, session) = setup();
    let created = write_result(dispatch(
        &service,
        Action::DeviceCreate {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id: "pseudo-device-create".to_owned(),
            input: input("设备一", "pseudo-host-1", "192.0.2.11", None),
        },
    ));
    assert_eq!(created.server_version, 1);
    let create_operation = created.operation.expect("新增审计");
    assert_eq!(create_operation.actor_username, "admin01");
    assert_eq!(create_operation.console_id, "pseudo-console-01");
    assert_eq!(create_operation.before_json, "null");
    let device: DeviceRecord =
        serde_json::from_str(&create_operation.after_json).expect("新增后记录");
    assert_eq!(device.entity_version, 1);

    let updated = write_result(dispatch(
        &service,
        update_action(&session, "pseudo-device-update", &device, 1, "设备一改名"),
    ));
    assert_eq!(updated.server_version, 2);
    let update_operation = updated.operation.expect("修改审计");
    let before: DeviceRecord =
        serde_json::from_str(&update_operation.before_json).expect("修改前记录");
    let after: DeviceRecord =
        serde_json::from_str(&update_operation.after_json).expect("修改后记录");
    assert_eq!(before.device_name, "设备一");
    assert_eq!(after.device_name, "设备一改名");
    assert_eq!(after.entity_version, 2);

    let deleted = write_result(dispatch(
        &service,
        Action::DeviceDelete {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id: "pseudo-device-delete".to_owned(),
            device_id: device.device_id,
            expected_version: 2,
        },
    ));
    assert_eq!(deleted.server_version, 3);
    let delete_operation = deleted.operation.expect("删除审计");
    let deleted_before: DeviceRecord =
        serde_json::from_str(&delete_operation.before_json).expect("删除前完整记录");
    assert_eq!(deleted_before.device_name, "设备一改名");
    assert_eq!(delete_operation.after_json, "null");
    assert_eq!(
        delete_operation.changes.delete_device_ids,
        vec![device.device_id]
    );

    let batch = sync_batch(since(&service, &session, 0, 10));
    let versions: Vec<i64> = batch
        .operations
        .iter()
        .map(|operation| operation.server_version)
        .collect();
    assert_eq!(versions, vec![1, 2, 3]);
    assert!(!batch.has_more);
}

#[test]
fn repeated_operation_id_returns_original_result_without_new_version() {
    let (_directory, service, session) = setup();
    let first = write_result(dispatch(
        &service,
        Action::DeviceCreate {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id: "pseudo-idempotent-operation".to_owned(),
            input: input("设备一", "pseudo-host-1", "192.0.2.11", None),
        },
    ));
    let repeated = write_result(dispatch(
        &service,
        Action::DeviceCreate {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id: "pseudo-idempotent-operation".to_owned(),
            input: input("被忽略", "pseudo-host-2", "192.0.2.12", None),
        },
    ));
    assert_eq!(first, repeated);
    assert_eq!(service.sync_overview().expect("统计").server_version, 1);
    assert_eq!(get_snapshot(&service, &session).payload.devices.len(), 1);
    assert_eq!(
        sync_batch(since(&service, &session, 0, 10))
            .operations
            .len(),
        1
    );
}

#[test]
fn stale_entity_conflicts_but_another_entity_can_advance() {
    let (_directory, service, session) = setup();
    let first = create_device(
        &service,
        &session,
        "pseudo-create-1",
        "设备一",
        "pseudo-host-1",
        "192.0.2.11",
        None,
    );
    let second = create_device(
        &service,
        &session,
        "pseudo-create-2",
        "设备二",
        "pseudo-host-2",
        "192.0.2.12",
        None,
    );
    let updated = write_result(dispatch(
        &service,
        update_action(&session, "pseudo-update-1", &first, 1, "设备一新名"),
    ));
    assert_eq!(updated.server_version, 3);
    assert_eq!(
        error_code(dispatch(
            &service,
            update_action(&session, "pseudo-stale-update", &first, 1, "冲突覆盖"),
        )),
        "VERSION_CONFLICT"
    );
    assert_eq!(service.sync_overview().expect("统计").server_version, 3);
    let independent = write_result(dispatch(
        &service,
        update_action(&session, "pseudo-update-2", &second, 1, "设备二新名"),
    ));
    assert_eq!(independent.server_version, 4);
}

#[test]
fn empty_polling_and_snapshot_do_not_generate_versions() {
    let (_directory, service, session) = setup();
    for _ in 0..2 {
        let batch = sync_batch(since(&service, &session, 0, 100));
        assert_eq!(batch.server_version, 0);
        assert!(batch.operations.is_empty());
        assert!(!batch.has_more);
        assert_eq!(get_snapshot(&service, &session).payload.server_version, 0);
    }
    let overview = service.sync_overview().expect("空统计");
    assert_eq!(overview.server_version, 0);
    assert_eq!(overview.device_count, 0);
    assert_eq!(overview.group_count, 0);
    assert!(overview.recent_operations.is_empty());
}

#[test]
fn snapshot_checksum_and_logical_contents_are_verifiable() {
    let (_directory, service, session) = setup();
    let group = create_group(&service, &session, "pseudo-group-snapshot", "直播一组");
    let device = create_device(
        &service,
        &session,
        "pseudo-device-snapshot",
        "快照设备",
        "pseudo-snapshot-host",
        "192.0.2.21",
        Some(group.group_id),
    );
    let snapshot = get_snapshot(&service, &session);
    assert_eq!(snapshot.payload.schema_version, SCHEMA_VERSION);
    assert_eq!(snapshot.payload.server_version, 2);
    assert_eq!(snapshot.payload.groups, vec![group]);
    assert_eq!(snapshot.payload.devices, vec![device]);
    let digest = Sha256::digest(serde_json::to_vec(&snapshot.payload).expect("快照规范 JSON"));
    let expected = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    assert_eq!(snapshot.sha256, expected);
    let value = serde_json::to_value(&snapshot.payload).expect("快照值");
    let object = value.as_object().expect("快照对象");
    assert_eq!(object.len(), 5);
    assert!(!object.contains_key("accounts"));
}

#[test]
fn deleting_group_emits_all_device_changes_with_one_global_version() {
    let (_directory, service, session) = setup();
    let group = create_group(&service, &session, "pseudo-group-delete", "待删除组");
    let first = create_device(
        &service,
        &session,
        "pseudo-group-device-1",
        "组内一",
        "pseudo-group-host-1",
        "192.0.2.31",
        Some(group.group_id),
    );
    let second = create_device(
        &service,
        &session,
        "pseudo-group-device-2",
        "组内二",
        "pseudo-group-host-2",
        "192.0.2.32",
        Some(group.group_id),
    );
    let deleted = write_result(dispatch(
        &service,
        Action::GroupDelete {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id: "pseudo-delete-whole-group".to_owned(),
            group_id: group.group_id,
            expected_version: group.entity_version,
        },
    ));
    assert_eq!(deleted.server_version, 4);
    let operation = deleted.operation.expect("删组审计");
    assert_eq!(operation.changes.delete_group_ids, vec![group.group_id]);
    assert_eq!(operation.changes.upsert_devices.len(), 2);
    assert!(operation
        .changes
        .upsert_devices
        .iter()
        .all(|device| device.group_id.is_none() && device.entity_version == 2));
    let before: GroupRecord = serde_json::from_str(&operation.before_json).expect("删除前分组");
    assert_eq!(before.name, "待删除组");
    let incremental = sync_batch(since(&service, &session, 3, 10));
    assert_eq!(incremental.operations.len(), 1);
    assert_eq!(incremental.operations[0], operation);
    let snapshot = get_snapshot(&service, &session);
    assert!(snapshot.payload.groups.is_empty());
    assert_eq!(snapshot.payload.devices.len(), 2);
    assert!(snapshot.payload.devices.iter().all(|device| {
        device.device_id == first.device_id || device.device_id == second.device_id
    }));
}

#[test]
fn agent_import_deduplicates_and_all_duplicate_batch_is_unchanged() {
    let (_directory, service, session) = setup();
    let group = create_group(&service, &session, "pseudo-agent-group", "直播A");
    create_device(
        &service,
        &session,
        "pseudo-existing-device",
        "已有设备",
        "pseudo-existing-host",
        "192.0.2.40",
        None,
    );
    let devices = vec![
        agent("新设备一", "pseudo-agent-1", "192.0.2.41", "直播A"),
        agent("重复 IP", "pseudo-other-host", "192.0.2.40", ""),
        agent("重复主机", "PSEUDO-EXISTING-HOST", "192.0.2.42", ""),
        agent("新设备二", "pseudo-agent-2", "192.0.2.43", "不存在组"),
        agent("批内重复", "PSEUDO-AGENT-1", "192.0.2.44", ""),
    ];
    let imported = write_result(dispatch(
        &service,
        Action::AgentImport {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id: "pseudo-agent-import".to_owned(),
            devices: devices.clone(),
        },
    ));
    assert_eq!(imported.server_version, 3);
    assert_eq!(imported.imported_count, 2);
    assert_eq!(imported.skipped_count, 3);
    let operation = imported.operation.clone().expect("导入审计");
    assert_eq!(operation.changes.upsert_devices.len(), 2);
    assert_eq!(
        operation.changes.upsert_devices[0].group_id,
        Some(group.group_id)
    );
    assert_eq!(operation.changes.upsert_devices[1].group_id, None);
    let after: Vec<DeviceRecord> =
        serde_json::from_str(&operation.after_json).expect("导入完整记录");
    assert_eq!(after.len(), 2);

    let repeated = write_result(dispatch(
        &service,
        Action::AgentImport {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id: "pseudo-agent-import".to_owned(),
            devices,
        },
    ));
    assert_eq!(repeated, imported);
    let duplicates = write_result(dispatch(
        &service,
        Action::AgentImport {
            username: session.info.username.clone(),
            token: session.token.clone(),
            operation_id: "pseudo-agent-all-duplicates".to_owned(),
            devices: vec![
                agent("重复一", "pseudo-agent-1", "192.0.2.41", ""),
                agent("重复二", "pseudo-agent-2", "192.0.2.43", ""),
            ],
        },
    ));
    assert_eq!(duplicates.server_version, 3);
    assert!(duplicates.operation.is_none());
    assert_eq!(duplicates.imported_count, 0);
    assert_eq!(duplicates.skipped_count, 2);
    let overview = service.sync_overview().expect("导入统计");
    assert_eq!(overview.server_version, 3);
    assert_eq!(overview.device_count, 3);
    assert_eq!(overview.recent_operations.len(), 3);
}

#[test]
fn sync_limit_truncates_safely_and_detects_version_holes() {
    let (_directory, service, session) = setup();
    for index in 1..=3 {
        create_device(
            &service,
            &session,
            &format!("pseudo-limit-create-{index}"),
            &format!("设备{index}"),
            &format!("pseudo-limit-host-{index}"),
            &format!("192.0.2.{index}"),
            None,
        );
    }
    let limited = sync_batch(since(&service, &session, 0, 2));
    assert_eq!(limited.server_version, 3);
    assert_eq!(limited.operations.len(), 2);
    assert!(limited.has_more);
    assert_eq!(limited.operations[1].server_version, 2);
    let zero_limit = sync_batch(since(&service, &session, 2, 0));
    assert_eq!(zero_limit.operations.len(), 1);
    assert!(!zero_limit.has_more);
    assert_eq!(
        error_code(since(&service, &session, 4, 10)),
        "SNAPSHOT_REQUIRED"
    );
    assert_eq!(
        error_code(since(&service, &session, -1, 10)),
        "SNAPSHOT_REQUIRED"
    );

    let connection =
        Connection::open(_directory.path().join("manager.db")).expect("打开缺口测试库");
    connection
        .execute("DELETE FROM operation_log WHERE server_version = 2", [])
        .expect("制造伪版本空洞");
    assert_eq!(
        error_code(since(&service, &session, 0, 10)),
        "SNAPSHOT_REQUIRED"
    );
    assert_eq!(
        error_code(since(&service, &session, 1, 10)),
        "SNAPSHOT_REQUIRED"
    );
}

#[test]
fn sync_and_writes_require_valid_session_and_valid_input() {
    let (_directory, service, session) = setup();
    assert_eq!(
        error_code(dispatch(
            &service,
            Action::SyncSnapshot {
                username: "admin01".to_owned(),
                token: "pseudo-invalid-token".to_owned(),
            },
        )),
        "SESSION_REPLACED"
    );
    assert_eq!(
        error_code(dispatch(
            &service,
            Action::DeviceCreate {
                username: session.info.username.clone(),
                token: session.token.clone(),
                operation_id: " pseudo-invalid-id ".to_owned(),
                input: input("设备", "pseudo-host", "192.0.2.50", None),
            },
        )),
        "INVALID_OPERATION_ID"
    );
    assert_eq!(
        error_code(dispatch(
            &service,
            Action::DeviceCreate {
                username: session.info.username.clone(),
                token: session.token.clone(),
                operation_id: "pseudo-invalid-ip".to_owned(),
                input: input("设备", "pseudo-host", "not-an-ip", None),
            },
        )),
        "INVALID_IP"
    );
    assert_eq!(service.sync_overview().expect("统计").server_version, 0);
}
