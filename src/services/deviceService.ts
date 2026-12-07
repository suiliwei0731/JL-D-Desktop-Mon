import { invoke } from "@tauri-apps/api/core";
import { call } from "@/lib/ipc";
import type { Alert, ApiResult, Device, DeviceInput, Group, ImportResult, Settings, StreamInfo, StreamStatus, SyncStatus, VeyonStatus } from "@/types";

/** 读取真实主进程数据；IPC 失败必须显式报错，不能用模拟数据掩盖。 */
function unwrap<T>(result: ApiResult<T>, fallback: string): T {
  if (!result.ok || result.data === undefined) {
    throw new Error(result.error?.message ?? fallback);
  }
  return result.data;
}

export async function listDevices(): Promise<Device[]> {
  return unwrap(await call<Device[]>("device_list"), "读取设备列表失败");
}

export async function listGroups(): Promise<Group[]> {
  return unwrap(await call<Group[]>("group_list"), "读取分组列表失败");
}

export async function listAlerts(): Promise<Alert[]> {
  return unwrap(await call<Alert[]>("alert_list"), "读取告警列表失败");
}

export async function getSettings(): Promise<Settings> {
  return unwrap(await call<Settings>("settings_get"), "读取系统设置失败");
}

export async function detectVeyon(): Promise<VeyonStatus> {
  return unwrap(await call<VeyonStatus>("veyon_detect"), "检测 Veyon 环境失败");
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

export async function updateGroup(id: number, name: string, remark: string) {
  return call<Group>("group_update", { id, input: { name, remark } });
}

export async function deleteGroup(id: number) {
  return call<boolean>("group_delete", { id });
}

export async function moveDevice(deviceId: number, groupId: number | null) {
  return call<boolean>("group_move_device", { deviceId, groupId });
}

export async function saveSettings(s: Settings) {
  return call<Settings>("settings_set", { settings: s });
}

export async function getSyncStatus(): Promise<SyncStatus> {
  return unwrap(await call<SyncStatus>("sync_status_get"), "读取同步状态失败");
}

export async function syncNow(): Promise<SyncStatus> {
  return unwrap(await call<SyncStatus>("sync_now"), "同步设备配置失败");
}

export async function importAgentDevice(path: string) {
  return call<ImportResult>("device_import_agent", { path });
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

/**
 * 上报当前页设备与状态轮询间隔：只有当前页设备抓画面，其余设备只做状态查询。
 * statusInterval：总览 10 秒，其他页面 30 秒。
 */
export async function setView(deviceIds: number[], statusInterval: number) {
  return call<boolean>("veyon_set_view", { deviceIds, statusInterval });
}

// ---------- 单机大屏推流（VNC/RFB） ----------

/**
 * 推流指令必须串行执行：React StrictMode 会「挂载→清理→再挂载」，
 * 并发 IPC 可能让 stop 排在 start 之前，导致第二个实例误以为推流已建立。
 */
let streamChain: Promise<unknown> = Promise.resolve();
function enqueueStream<T>(op: () => Promise<T>): Promise<T> {
  const run = streamChain.then(op);
  streamChain = run.catch(() => undefined);
  return run;
}

/** 进入大屏：建立推流并暂停总览抓帧，返回设备原始分辨率 */
export async function streamStart(deviceId: number) {
  return enqueueStream(() => call<StreamInfo>("veyon_stream_start", { deviceId }));
}

/** 退出大屏：停止推流并恢复总览抓帧与状态扫描 */
export async function streamStop() {
  return enqueueStream(() => call<boolean>("veyon_stream_stop"));
}

/** 查询推流线程状态（异常退出时用于提示与恢复总览） */
export async function streamStatus() {
  return call<StreamStatus>("veyon_stream_status");
}

/** 拉取最新脏区帧，二进制头见 Rust 侧 veyon_stream_poll 注释 */
export async function streamPoll(): Promise<ArrayBuffer> {
  return invoke<ArrayBuffer>("veyon_stream_poll");
}

// ---------- 媒体保存（截图 / 录屏 → 桌面） ----------

export async function savePng(name: string, bytes: Uint8Array) {
  return call<string>("media_save_png", { name, bytes });
}

export async function saveMp4(name: string, bytes: Uint8Array) {
  return call<string>("media_save_mp4", { name, bytes });
}
