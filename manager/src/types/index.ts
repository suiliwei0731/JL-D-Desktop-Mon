export interface IpcError {
  code: string;
  message: string;
}

export interface IpcResponse<T> {
  ok: boolean;
  data: T | null;
  error: IpcError | null;
}

export interface ManagerStatus {
  server_id: string;
  tcp_addr: string;
  udp_addr: string;
  tcp_running: boolean;
  udp_running: boolean;
  tcp_error: string | null;
  udp_error: string | null;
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

export interface DeviceRecord {
  device_id: number;
  device_name: string;
  hostname: string;
  ip_address: string;
  group_id: number | null;
  remark: string;
  entity_version: number;
}

export interface GroupRecord {
  group_id: number;
  name: string;
  remark: string;
  entity_version: number;
}

export interface ChangeSet {
  upsert_devices: DeviceRecord[];
  upsert_groups: GroupRecord[];
  delete_device_ids: number[];
  delete_group_ids: number[];
}

export interface OperationRecord {
  operation_id: string;
  server_version: number;
  actor_username: string;
  console_id: string;
  operation_type: string;
  entity_id: string;
  before_json: string;
  after_json: string;
  created_at: string;
  changes: ChangeSet;
}

export interface SyncOverview {
  server_version: number;
  device_count: number;
  group_count: number;
  recent_operations: OperationRecord[];
}

export interface CosConfigInput {
  bucket: string;
  region: string;
  endpoint: string | null;
  object_prefix: string;
  secret_id: string;
  secret_key: string;
}

export interface CosConfigView {
  bucket: string;
  region: string;
  endpoint: string | null;
  object_prefix: string;
  configured: boolean;
}

export interface CosTestResult {
  manifest_version: number | null;
  manifest_validated: boolean;
}

export interface CosArchiveStatus {
  pending: number;
  last_success_version: number | null;
  last_success_at: string | null;
  last_error: string | null;
  running: boolean;
  paused: boolean;
  configured: boolean;
  switch_active: boolean;
  switch_baseline_version: number | null;
}

export interface CosSnapshotInfo {
  object_key: string;
  server_version: number;
  last_modified: string;
  current: boolean;
}
