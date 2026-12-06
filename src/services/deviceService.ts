import { call } from "@/lib/ipc";
import { buildMockDevices, mockAlerts, mockGroups, mockSettings, mockVeyonStatus } from "@/lib/mock";
import type { Alert, Device, DeviceInput, Group, SessionStatus, Settings, VeyonStatus } from "@/types";

/**
 * 读接口：优先走 Tauri IPC，失败（非 Tauri / Rust 未就绪）时回退 mock。
 * 写接口：返回 ApiResult，由 store 在非 Tauri 模式下做本地模拟。
 *
 * 命令名为 snake_case，与 Rust `#[tauri::command]` 函数名一致；
 * 参数键名用 camelCase，Tauri 会自动映射到 Rust 的 snake_case 形参。
 */

export async function listDevices(): Promise<Device[]> {
  const r = await call<Device[]>("device_list");
  if (r.ok && r.data) return r.data;
  return buildMockDevices();
}

export async function listGroups(): Promise<Group[]> {
  const r = await call<Group[]>("group_list");
  if (r.ok && r.data) return r.data;
  return mockGroups;
}

export async function listAlerts(): Promise<Alert[]> {
  const r = await call<Alert[]>("alert_list");
  if (r.ok && r.data) return r.data;
  return mockAlerts;
}

export async function getSettings(): Promise<Settings> {
  const r = await call<Settings>("settings_get");
  if (r.ok && r.data) return r.data;
  return mockSettings;
}

export async function detectVeyon(): Promise<VeyonStatus> {
  const r = await call<VeyonStatus>("veyon_detect");
  if (r.ok && r.data) return r.data;
  return mockVeyonStatus;
}

export async function createDevice(input: DeviceInput) {
  return call<Device>("device_create", { input });
}

export async function updateDevice(id: number, input: DeviceInput) {
  return call<Device>("device_update", { id, input });
}

export async function deleteDevice(id: number) {
  return call<boolean>("device_delete", { id });
}

export async function createGroup(name: string, remark: string) {
  return call<Group>("group_create", { input: { name, remark } });
}

export async function deleteGroup(id: number) {
  return call<boolean>("group_delete", { id });
}

export async function moveDevice(deviceId: number, groupId: number | null) {
  return call<boolean>("group_move_device", { deviceId, groupId });
}

export async function testConnection(id: number) {
  return call<{ ok: boolean; message: string }>("device_test_connection", { id });
}

export async function saveSettings(s: Settings) {
  return call<Settings>("settings_set", { settings: s });
}

// ---------- Veyon ----------

export async function authKeyStatus(): Promise<boolean> {
  const r = await call<boolean>("veyon_authkey_status");
  return r.ok ? !!r.data : false;
}

export async function setAuthKey(keyname: string, privateKeyPem: string) {
  return call<boolean>("veyon_set_authkey", { keyname, privateKeyPem });
}

export async function clearAuthKey() {
  return call<boolean>("veyon_clear_authkey");
}

export async function openSession(deviceId: number) {
  return call<boolean>("device_open_session", { deviceId });
}

export async function sessionStatus(): Promise<SessionStatus> {
  const r = await call<SessionStatus>("device_session_status");
  return r.ok && r.data ? r.data : { active: false, device_id: null };
}

/**
 * 上报当前页设备与状态轮询间隔：只有当前页设备抓画面，其余设备只做状态查询。
 * statusInterval：总览 10 秒，其他页面 30 秒。
 */
export async function setView(deviceIds: number[], statusInterval: number) {
  return call<boolean>("veyon_set_view", { deviceIds, statusInterval });
}
