mod commands;
mod db;
mod error;
mod models;
mod paths;
mod veyon;

use tauri::Manager;

use veyon::poller;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 日志：RUST_LOG 环境变量控制级别，默认 info
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let db = db::init(&handle).unwrap_or_else(|e| panic!("数据库初始化失败: {e}"));
            app.manage(db);
            // 轮询控制句柄 + 启动后台轮询（Veyon 未安装时设备状态会稳定为 error，不影响 UI）
            app.manage(poller::PollControl::new());
            // 单机监控会话（同一时间仅允许一个 Veyon 原生窗口）
            app.manage(veyon::session::SessionState::new());
            let ctl = app.state::<poller::PollControl>();
            poller::start(handle, &ctl);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::device_list,
            commands::device_create,
            commands::device_update,
            commands::device_delete,
            commands::device_test_connection,
            commands::group_list,
            commands::group_create,
            commands::group_delete,
            commands::group_move_device,
            commands::settings_get,
            commands::settings_set,
            commands::alert_list,
            commands::veyon_detect,
            commands::veyon_authkey_status,
            commands::veyon_set_authkey,
            commands::veyon_clear_authkey,
            commands::device_open_session,
            commands::device_session_status,
            commands::veyon_start_polling,
            commands::veyon_stop_polling,
            commands::veyon_polling_status,
            commands::veyon_set_view,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
