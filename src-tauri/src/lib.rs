mod auth;
mod commands;
mod db;
mod error;
mod media;
mod models;
mod paths;
mod sync;
mod veyon;

use tauri::Manager;

use veyon::poller;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let db = db::init(&handle)?;
            let console_id = {
                let conn =
                    db.0.lock()
                        .map_err(|_| std::io::Error::other("数据库锁失败"))?;
                db::auth_repository::load_or_create_console_id(&conn)?
            };
            app.manage(db);
            app.manage(auth::AuthState::new(console_id));
            app.manage(sync::SyncState::new());
            app.manage(poller::PollControl::new());
            app.manage(veyon::stream::StreamState::new());
            // 未登录不得启动 Veyon 轮询；登录成功后由 AuthState 显式启动。
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::auth::auth_client_config_get,
            commands::auth::auth_client_config_set,
            commands::auth::auth_discover,
            commands::auth::auth_login,
            commands::auth::auth_change_initial_password,
            commands::auth::auth_session_get,
            commands::auth::auth_logout,
            commands::auth::auth_accounts_list,
            commands::auth::auth_account_reset_password,
            commands::auth::auth_account_set_enabled,
            commands::device_list,
            commands::device_create,
            commands::device_update,
            commands::device_delete,
            commands::group_list,
            commands::group_create,
            commands::group_update,
            commands::group_delete,
            commands::group_move_device,
            commands::sync_status_get,
            commands::sync_now,
            commands::device_import_agent,
            commands::settings_get,
            commands::settings_set,
            commands::alert_list,
            commands::veyon_detect,
            commands::veyon_authkey_status,
            commands::veyon_set_authkey,
            commands::veyon_clear_authkey,
            commands::veyon_stream_start,
            commands::veyon_stream_stop,
            commands::veyon_stream_poll,
            commands::veyon_stream_status,
            commands::media_save_png,
            commands::media_save_mp4,
            commands::veyon_start_polling,
            commands::veyon_stop_polling,
            commands::veyon_polling_status,
            commands::veyon_set_view,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
