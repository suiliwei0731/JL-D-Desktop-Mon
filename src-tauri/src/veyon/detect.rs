// 环境检测：安装路径、CLI 可用性、Service 状态、WebAPI 插件与端口
use crate::models::VeyonStatus;

use super::cli;

pub fn detect(explicit_path: &str) -> VeyonStatus {
    let Some(exe) = cli::locate(explicit_path) else {
        return VeyonStatus {
            installed: false,
            install_path: None,
            cli_available: false,
            service_running: None,
            webapi_enabled: None,
            webapi_port: None,
            plugin_installed: None,
        };
    };

    let install_path = exe.parent().map(|p| p.display().to_string());

    // service status 输出形如 "Veyon Service is running" / "not running"
    let service_running = cli::run(&exe, &["service", "status"]).ok().map(|s| {
        let l = s.to_lowercase();
        l.contains("running") && !l.contains("not running") && !l.contains("stopped")
    });

    let webapi_enabled = cli::run(&exe, &["config", "get", "WebAPI/HttpServerEnabled"])
        .ok()
        .map(|s| s.trim().eq_ignore_ascii_case("true"));

    let webapi_port = cli::run(&exe, &["config", "get", "WebAPI/HttpServerPort"])
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok());

    let plugin_installed = cli::run(&exe, &["plugin", "list"])
        .ok()
        .map(|s| s.to_lowercase().contains("webapi"));

    VeyonStatus {
        installed: true,
        install_path,
        cli_available: true,
        service_running,
        webapi_enabled,
        webapi_port,
        plugin_installed,
    }
}
