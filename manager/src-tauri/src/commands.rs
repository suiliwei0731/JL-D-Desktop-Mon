use livemon_protocol::{AdminAccount, InitialAdminAccount};
use tauri::State;

use crate::error::{ipc_response, IpcResponse};
use crate::models::{
    CosArchiveStatus, CosConfigInput, CosConfigView, CosSnapshotInfo, CosTestResult, ManagerStatus,
    SyncOverview,
};
use crate::state::AppState;

#[tauri::command]
pub fn manager_status(state: State<'_, AppState>) -> IpcResponse<ManagerStatus> {
    ipc_response(state.status())
}

#[tauri::command]
pub fn manager_initial_accounts_take(
    state: State<'_, AppState>,
) -> IpcResponse<Vec<InitialAdminAccount>> {
    ipc_response(state.take_initial_accounts())
}

#[tauri::command]
pub fn manager_accounts_list(state: State<'_, AppState>) -> IpcResponse<Vec<AdminAccount>> {
    ipc_response(state.auth.accounts_snapshot())
}

#[tauri::command]
pub fn manager_account_reset(
    state: State<'_, AppState>,
    target_username: String,
) -> IpcResponse<InitialAdminAccount> {
    ipc_response(state.auth.reset_local(&target_username))
}

#[tauri::command]
pub fn manager_account_set_enabled(
    state: State<'_, AppState>,
    target_username: String,
    enabled: bool,
) -> IpcResponse<AdminAccount> {
    ipc_response(state.auth.set_enabled_local(&target_username, enabled))
}

#[tauri::command]
pub fn manager_sync_overview(state: State<'_, AppState>) -> IpcResponse<SyncOverview> {
    ipc_response(state.auth.sync_overview())
}

#[tauri::command]
pub fn cos_config(state: State<'_, AppState>) -> IpcResponse<CosConfigView> {
    ipc_response(state.cos.config())
}

#[tauri::command]
pub fn cos_config_save(
    state: State<'_, AppState>,
    input: CosConfigInput,
) -> IpcResponse<CosConfigView> {
    ipc_response(state.cos.save_config(input))
}

#[tauri::command]
pub fn cos_connection_test(
    state: State<'_, AppState>,
    input: CosConfigInput,
) -> IpcResponse<CosTestResult> {
    ipc_response(state.cos.test_connection(input))
}

#[tauri::command]
pub fn cos_archive_status(state: State<'_, AppState>) -> IpcResponse<CosArchiveStatus> {
    ipc_response(state.cos.status())
}

#[tauri::command]
pub fn cos_snapshot_enqueue(state: State<'_, AppState>) -> IpcResponse<i64> {
    ipc_response(state.cos.enqueue_manual_snapshot())
}

#[tauri::command]
pub fn cos_archive_retry(state: State<'_, AppState>) -> IpcResponse<CosArchiveStatus> {
    ipc_response(state.cos.retry())
}

#[tauri::command]
pub fn cos_snapshots_list(state: State<'_, AppState>) -> IpcResponse<Vec<CosSnapshotInfo>> {
    ipc_response(state.cos.snapshots())
}

#[tauri::command]
pub fn cos_snapshot_delete(state: State<'_, AppState>, object_key: String) -> IpcResponse<bool> {
    ipc_response(state.cos.delete_snapshot(&object_key).map(|()| true))
}

#[tauri::command]
pub fn cos_switch_begin(state: State<'_, AppState>) -> IpcResponse<CosArchiveStatus> {
    ipc_response(state.cos.begin_switch())
}

#[tauri::command]
pub fn cos_switch_cancel(state: State<'_, AppState>) -> IpcResponse<CosArchiveStatus> {
    ipc_response(state.cos.cancel_switch())
}

#[tauri::command]
pub fn cos_switch_complete(
    state: State<'_, AppState>,
    input: CosConfigInput,
    initialize_empty: bool,
) -> IpcResponse<CosConfigView> {
    ipc_response(state.cos.complete_switch(input, initialize_empty))
}
