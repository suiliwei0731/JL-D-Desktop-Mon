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
  entity_version: number;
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
  entity_version: number;
}

export interface SyncStatus {
  server_version: number;
  last_sync_version: number;
  last_sync_at: string | null;
  last_error: string | null;
  running: boolean;
}

export interface ImportResult {
  imported_count: number;
  skipped_count: number;
  server_version: number;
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

export interface AuthClientConfig {
  server_id: string | null;
  server_addr: string | null;
}

export interface ManagerInfo {
  server_id: string;
  protocol_version: number;
  tcp_addr: string;
  nonce: string;
}

export interface AuthSessionInfo {
  username: string;
  server_id: string;
  server_addr: string;
  console_id: string;
}

export interface LoginInput {
  username: string;
  password: string;
}

export interface ChangeInitialPasswordInput {
  username: string;
  old_password: string;
  new_password: string;
}

export interface AuthLoginResult {
  password_change_required: boolean;
  session?: AuthSessionInfo;
}

export interface AdminAccount {
  username: string;
  enabled: boolean;
  must_change_password: boolean;
  online: boolean;
}

export interface InitialAdminAccount {
  username: string;
  password: string;
}

export interface AuthExpired {
  code: string;
  message: string;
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

/** 单机大屏推流：设备原始（多屏合并）分辨率 */
export interface StreamInfo {
  width: number;
  height: number;
}

export interface StreamStatus {
  running: boolean;
  error: string | null;
  width: number;
  height: number;
}

export interface ApiResult<T> {
  ok: boolean;
  data?: T;
  error?: { code: string; message: string };
}
