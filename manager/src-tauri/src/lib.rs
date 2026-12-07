use std::sync::Arc;

use tauri::Manager;

pub mod auth;
mod commands;
pub mod cos;
mod credentials;
mod db;
pub mod discovery;
pub mod error;
pub mod models;
mod repository;
mod server;
mod state;
mod sync;

use auth::AuthService;
use cos::CosService;
use state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    let result = tauri::Builder::default()
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let database_path = data_dir.join("manager.db");
            let (auth, initial_accounts) = AuthService::initialize(&database_path)?;
            let auth = Arc::new(auth);
            let cos = Arc::new(CosService::new(auth.clone())?);
            if let Err(error) = cos.start_worker() {
                // 云归档线程失败不得阻断本机认证与同步服务。
                tracing::error!("COS 归档线程启动失败: {error}");
            }
            let state = AppState::new(auth.clone(), cos, initial_accounts);
            server::start(auth, state.status.clone());
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::manager_status,
            commands::manager_initial_accounts_take,
            commands::manager_accounts_list,
            commands::manager_account_reset,
            commands::manager_account_set_enabled,
            commands::manager_sync_overview,
            commands::cos_config,
            commands::cos_config_save,
            commands::cos_connection_test,
            commands::cos_archive_status,
            commands::cos_snapshot_enqueue,
            commands::cos_archive_retry,
            commands::cos_snapshots_list,
            commands::cos_snapshot_delete,
            commands::cos_switch_begin,
            commands::cos_switch_cancel,
            commands::cos_switch_complete,
        ])
        .run(tauri::generate_context!());

    if let Err(error) = result {
        tracing::error!("管理机应用运行失败: {error}");
    }
}
