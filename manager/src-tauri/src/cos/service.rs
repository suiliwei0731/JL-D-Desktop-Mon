use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use rusqlite::TransactionBehavior;

use crate::auth::AuthService;
use crate::cos::archive::{self, OutboxTask, VerifiedManifest};
use crate::cos::config::{self, ResolvedConfig};
use crate::cos::transport::{CosClient, CosTransport, ReqwestTransport};
use crate::error::{ManagerError, ManagerResult};
use crate::models::{
    CosArchiveStatus, CosConfigInput, CosConfigView, CosSnapshotInfo, CosTestResult,
};

pub struct CosService {
    auth: Arc<AuthService>,
    transport: Arc<dyn CosTransport>,
    operation: Mutex<()>,
    running: AtomicBool,
    signal_lock: Mutex<()>,
    signal: Condvar,
}

impl CosService {
    pub fn new(auth: Arc<AuthService>) -> ManagerResult<Self> {
        Ok(Self::with_transport(
            auth,
            Arc::new(ReqwestTransport::new()?),
        ))
    }

    pub fn with_transport(auth: Arc<AuthService>, transport: Arc<dyn CosTransport>) -> Self {
        Self {
            auth,
            transport,
            operation: Mutex::new(()),
            running: AtomicBool::new(false),
            signal_lock: Mutex::new(()),
            signal: Condvar::new(),
        }
    }

    pub fn start_worker(self: &Arc<Self>) -> ManagerResult<()> {
        if self.running.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let service = self.clone();
        if let Err(error) = thread::Builder::new()
            .name("manager-cos-archive".to_owned())
            .spawn(move || service.worker_loop())
        {
            self.running.store(false, Ordering::SeqCst);
            return Err(error.into());
        }
        Ok(())
    }

    fn worker_loop(self: Arc<Self>) {
        loop {
            match self.process_once() {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => {
                    // 错误文本不包含 Authorization 或凭证，公网故障只留在归档状态。
                    tracing::warn!("COS 归档暂未成功: {error}");
                }
            }
            let guard = match self.signal_lock.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            let _ = self.signal.wait_timeout(guard, Duration::from_secs(1));
        }
    }

    pub fn config(&self) -> ManagerResult<CosConfigView> {
        let connection = self.auth.lock()?;
        config::public_config(&connection)
    }

    pub fn save_config(&self, input: CosConfigInput) -> ManagerResult<CosConfigView> {
        let _operation = self.lock_operation()?;
        let mut connection = self.auth.lock()?;
        if archive::state(&connection)?.switch_active {
            return Err(ManagerError::protocol(
                "COS_SWITCH_ACTIVE",
                "换桶校验期间不能直接保存配置，请完成或取消换桶",
            ));
        }
        let current = config::public_config(&connection)?;
        let resolved = config::resolve_input(&connection, input)?;
        if current.configured
            && (current.bucket != resolved.bucket
                || current.region != resolved.region
                || current.endpoint != resolved.endpoint
                || current.object_prefix != resolved.object_prefix)
        {
            return Err(ManagerError::protocol(
                "COS_SWITCH_REQUIRED",
                "更换 bucket、region、endpoint 或对象前缀必须使用预复制换桶向导",
            ));
        }
        let view = resolved.public_view();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        config::save_resolved(&transaction, &resolved)?;
        archive::rebase_outbox_keys(
            &transaction,
            &current.object_prefix,
            &resolved.object_prefix,
        )?;
        transaction.execute("UPDATE cos_outbox SET next_retry_at = 0", [])?;
        transaction.execute("UPDATE cos_state SET last_error = NULL WHERE id = 1", [])?;
        transaction.commit()?;
        drop(connection);
        self.wake();
        Ok(view)
    }

    pub fn test_connection(&self, input: CosConfigInput) -> ManagerResult<CosTestResult> {
        let _operation = self.lock_operation()?;
        let resolved = {
            let connection = self.auth.lock()?;
            config::resolve_input(&connection, input)?
        };
        archive::test_client(&self.client(resolved))
    }

    pub fn status(&self) -> ManagerResult<CosArchiveStatus> {
        let connection = self.auth.lock()?;
        archive::status(&connection, self.running.load(Ordering::SeqCst))
    }

    pub fn enqueue_manual_snapshot(&self) -> ManagerResult<i64> {
        let _operation = self.lock_operation()?;
        let mut connection = self.auth.lock()?;
        let version = archive::enqueue_manual_snapshot(&mut connection)?;
        drop(connection);
        self.wake();
        Ok(version)
    }

    pub fn retry(&self) -> ManagerResult<CosArchiveStatus> {
        let connection = self.auth.lock()?;
        connection.execute("UPDATE cos_outbox SET next_retry_at = 0", [])?;
        drop(connection);
        self.wake();
        self.status()
    }

    pub fn process_once(&self) -> ManagerResult<bool> {
        let _operation = self.lock_operation()?;
        let (resolved, task) = {
            let connection = self.auth.lock()?;
            if archive::state(&connection)?.paused {
                return Ok(false);
            }
            let Some(resolved) = config::load_resolved(&connection)? else {
                return Ok(false);
            };
            let Some(task) = archive::next_task(&connection)? else {
                return Ok(false);
            };
            (resolved, task)
        };
        let result = self.upload(resolved, &task);
        match result {
            Ok(()) => Ok(true),
            Err(error) => {
                let connection = self.auth.lock()?;
                archive::record_failure(&connection, Some(&task), &error)?;
                Err(error)
            }
        }
    }

    fn upload(&self, resolved: ResolvedConfig, task: &OutboxTask) -> ManagerResult<()> {
        let prefix = resolved.object_prefix.clone();
        let client = self.client(resolved);
        let manifest = archive::upload_task(&client, task)?;
        if let Some(manifest) = &manifest {
            let manifest_key = config::join_key(&prefix, "manifest/latest.json");
            client.put(&manifest_key, serde_json::to_vec(manifest)?)?;
        }
        let mut connection = self.auth.lock()?;
        // 远端可能已成功而本地完成写入失败；重启后以相同对象键幂等重试。
        let configured_prefix: Option<String> = connection.query_row(
            "SELECT object_prefix FROM cos_config WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        if configured_prefix.as_deref() != Some(prefix.as_str()) {
            return Err(ManagerError::protocol(
                "COS_CONFIG_CHANGED",
                "归档期间 COS 配置发生变化，请重试",
            ));
        }
        archive::complete_task(&mut connection, task, manifest)
    }

    pub fn begin_switch(&self) -> ManagerResult<CosArchiveStatus> {
        let _operation = self.lock_operation()?;
        let resolved = {
            let connection = self.auth.lock()?;
            if archive::state(&connection)?.switch_active {
                return Err(ManagerError::protocol(
                    "COS_SWITCH_ACTIVE",
                    "换桶流程已经开始",
                ));
            }
            let resolved = config::load_resolved(&connection)?.ok_or_else(|| {
                ManagerError::protocol("COS_NOT_CONFIGURED", "请先保存当前 COS 配置")
            })?;
            connection.execute(
                "UPDATE cos_state SET worker_paused = 1, switch_active = 1,
                    switch_baseline_version = NULL, switch_manifest_json = NULL WHERE id = 1",
                [],
            )?;
            resolved
        };
        let manifest = match archive::read_manifest(&self.client(resolved)) {
            Ok(manifest) => manifest,
            Err(error) => {
                self.record_switch_error(&error)?;
                return Err(error);
            }
        };
        let connection = self.auth.lock()?;
        let state = archive::state(&connection)?;
        let baseline = manifest
            .as_ref()
            .map(|item| item.manifest.server_version)
            .or(state.last_success_version)
            .unwrap_or(0);
        let manifest_json = manifest
            .as_ref()
            .map(|item| serde_json::to_string(&item.manifest))
            .transpose()?;
        connection.execute(
            "UPDATE cos_state SET switch_baseline_version = ?1, switch_manifest_json = ?2,
                last_error = NULL WHERE id = 1",
            rusqlite::params![baseline, manifest_json],
        )?;
        drop(connection);
        self.status()
    }

    pub fn cancel_switch(&self) -> ManagerResult<CosArchiveStatus> {
        let _operation = self.lock_operation()?;
        let connection = self.auth.lock()?;
        connection.execute(
            "UPDATE cos_state SET worker_paused = 0, switch_active = 0,
                switch_baseline_version = NULL, switch_manifest_json = NULL, last_error = NULL
             WHERE id = 1",
            [],
        )?;
        drop(connection);
        self.wake();
        self.status()
    }

    pub fn complete_switch(
        &self,
        input: CosConfigInput,
        initialize_empty: bool,
    ) -> ManagerResult<CosConfigView> {
        let _operation = self.lock_operation()?;
        let (resolved, baseline, expected_manifest) = {
            let connection = self.auth.lock()?;
            let state = archive::state(&connection)?;
            if !state.switch_active || state.switch_baseline_version.is_none() {
                return Err(ManagerError::protocol(
                    "COS_SWITCH_NOT_ACTIVE",
                    "请先执行换桶开始步骤并记录基准版本",
                ));
            }
            (
                config::resolve_input(&connection, input)?,
                state.switch_baseline_version.unwrap_or(0),
                state.switch_manifest_json,
            )
        };
        let validation = self.validate_switch_target(&resolved, baseline, initialize_empty);
        let target = match validation {
            Ok(target) => target,
            Err(error) => {
                self.record_switch_error(&error)?;
                return Err(error);
            }
        };
        if let (Some(expected), Some(target)) = (&expected_manifest, &target) {
            let expected: archive::CosManifest = serde_json::from_str(expected)?;
            if expected != target.manifest {
                let error = ManagerError::protocol(
                    "COS_SWITCH_MANIFEST_CHANGED",
                    "目标 manifest 与开始换桶时记录的 manifest 不一致",
                );
                self.record_switch_error(&error)?;
                return Err(error);
            }
        }
        let view = resolved.public_view();
        let mut connection = self.auth.lock()?;
        let old_prefix = config::public_config(&connection)?.object_prefix;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        config::save_resolved(&transaction, &resolved)?;
        archive::rebase_outbox_keys(&transaction, &old_prefix, &resolved.object_prefix)?;
        transaction.execute("UPDATE cos_outbox SET next_retry_at = 0", [])?;
        if let Some(target) = target {
            transaction.execute(
                "UPDATE cos_state SET worker_paused = 0, switch_active = 0,
                    switch_baseline_version = NULL, switch_manifest_json = NULL,
                    last_success_version = ?1, last_error = NULL WHERE id = 1",
                [target.manifest.server_version],
            )?;
        } else {
            transaction.execute(
                "UPDATE cos_state SET worker_paused = 0, switch_active = 0,
                    switch_baseline_version = NULL, switch_manifest_json = NULL,
                    last_success_version = NULL, last_success_at = NULL, last_error = NULL
                 WHERE id = 1",
                [],
            )?;
        }
        transaction.commit()?;
        drop(connection);
        self.wake();
        Ok(view)
    }

    fn validate_switch_target(
        &self,
        resolved: &ResolvedConfig,
        baseline: i64,
        initialize_empty: bool,
    ) -> ManagerResult<Option<VerifiedManifest>> {
        let client = CosClient::new(
            ResolvedConfig {
                secret_id: resolved.secret_id.clone(),
                secret_key: resolved.secret_key.clone(),
                bucket: resolved.bucket.clone(),
                region: resolved.region.clone(),
                endpoint: resolved.endpoint.clone(),
                object_prefix: resolved.object_prefix.clone(),
            },
            self.transport.clone(),
        );
        archive::test_client(&client)?;
        match archive::read_manifest(&client)? {
            Some(manifest) => {
                if manifest.manifest.server_version != baseline {
                    return Err(ManagerError::protocol(
                        "COS_SWITCH_VERSION_MISMATCH",
                        "目标 manifest 版本与换桶基准不一致，拒绝版本回退或分叉",
                    ));
                }
                Ok(Some(manifest))
            }
            None => {
                if archive::prefix_has_objects(&client)? {
                    return Err(ManagerError::protocol(
                        "COS_TARGET_NOT_EMPTY",
                        "目标前缀已有对象但缺少有效 manifest，拒绝切换",
                    ));
                }
                if !initialize_empty {
                    return Err(ManagerError::protocol(
                        "COS_EMPTY_CONFIRM_REQUIRED",
                        "目标前缀为空，必须明确确认 initialize_empty 才能切换",
                    ));
                }
                Ok(None)
            }
        }
    }

    pub fn snapshots(&self) -> ManagerResult<Vec<CosSnapshotInfo>> {
        let _operation = self.lock_operation()?;
        let resolved = {
            let connection = self.auth.lock()?;
            config::load_resolved(&connection)?
                .ok_or_else(|| ManagerError::protocol("COS_NOT_CONFIGURED", "请先配置 COS"))?
        };
        archive::list_snapshots(&self.client(resolved))
    }

    pub fn delete_snapshot(&self, object_key: &str) -> ManagerResult<()> {
        let _operation = self.lock_operation()?;
        let resolved = {
            let connection = self.auth.lock()?;
            config::load_resolved(&connection)?
                .ok_or_else(|| ManagerError::protocol("COS_NOT_CONFIGURED", "请先配置 COS"))?
        };
        let client = self.client(resolved);
        if let Some(manifest) = archive::read_manifest(&client)? {
            if manifest.manifest.snapshot_key == object_key {
                return Err(ManagerError::protocol(
                    "COS_CURRENT_SNAPSHOT",
                    "禁止删除 manifest/latest.json 当前引用的快照",
                ));
            }
        }
        let known = archive::list_snapshots(&client)?
            .into_iter()
            .any(|item| item.object_key == object_key);
        if !known {
            return Err(ManagerError::protocol(
                "COS_SNAPSHOT_NOT_FOUND",
                "待删除对象不在当前前缀的快照列表中",
            ));
        }
        client.delete(object_key)?;
        let connection = self.auth.lock()?;
        connection.execute(
            "DELETE FROM cos_snapshots WHERE object_key = ?1",
            [object_key],
        )?;
        Ok(())
    }

    fn record_switch_error(&self, error: &ManagerError) -> ManagerResult<()> {
        let connection = self.auth.lock()?;
        archive::record_failure(&connection, None, error)
    }

    fn client(&self, resolved: ResolvedConfig) -> CosClient {
        CosClient::new(resolved, self.transport.clone())
    }

    fn wake(&self) {
        self.signal.notify_one();
    }

    fn lock_operation(&self) -> ManagerResult<MutexGuard<'_, ()>> {
        self.operation.lock().map_err(|_| ManagerError::State)
    }
}
