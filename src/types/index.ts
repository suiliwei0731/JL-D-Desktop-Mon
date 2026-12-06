// 领域类型 —— 与 Rust 主进程结构体字段保持镜像，不同步不得合并

export type DeviceStatus = "online" | "offline" | "connecting" | "error" | "unknown";

export type AlertType =
  | "offline"
  | "connect_failed"
  | "frame_failed"
  | "service_error"
  | "remote_view"
  | "remote_control";

export interface Device {
  device_id: number;
  device_name: string;
  hostname: string;
  ip_address: string;
  group_id: number | null;
  status: DeviceStatus;
  last_seen: string | null;
  remark: string;
}

export interface DeviceInput {
  device_name: string;
  hostname: string;
  ip_address: string;
  group_id: number | null;
  remark: string;
}

export interface Group {
  group_id: number;
  name: string;
  remark: string;
}

export interface Alert {
  alert_id: number;
  device_id: number | null;
  device_name?: string;
  type: AlertType;
  message: string;
  created_at: string;
}

export interface Settings {
  veyon_path: string;
  webapi_port: number;
  refresh_interval: number; // 秒，当前页画面刷新间隔
  frame_quality: number; // 1-100
  frame_width: number;
}

export interface VeyonStatus {
  installed: boolean;
  install_path: string | null;
  cli_available: boolean;
  service_running: boolean | null;
  webapi_enabled: boolean | null;
  webapi_port: number | null;
  plugin_installed: boolean | null;
}

/** 单机监控会话状态（同一时间仅允许一个 Veyon 原生窗口） */
export interface SessionStatus {
  active: boolean;
  device_id: number | null;
}

export interface ApiResult<T> {
  ok: boolean;
  data?: T;
  error?: { code: string; message: string };
}
