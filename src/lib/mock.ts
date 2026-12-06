import type { Alert, Device, Group, Settings, VeyonStatus } from "@/types";

/**
 * 开发用 Mock 数据 —— 仅用于无 Tauri/无 Veyon 时的 UI 预览。
 * 注意：这些不是真实设备状态，Rust 数据层与 Veyon 接入后将被真实数据取代。
 * 严禁在交付时把 mock 当作真实功能。
 */

export const mockGroups: Group[] = [
  { group_id: 1, name: "A 区直播间", remark: "主直播间" },
  { group_id: 2, name: "B 区直播间", remark: "副直播间" },
  { group_id: 3, name: "备用设备区", remark: "" },
  { group_id: 4, name: "测试设备区", remark: "调试用" },
];

const names = [
  ["直播机-A01", "PC-A01", "192.168.10.11"],
  ["直播机-A02", "PC-A02", "192.168.10.12"],
  ["直播机-A03", "PC-A03", "192.168.10.13"],
  ["直播机-B01", "PC-B01", "192.168.10.21"],
  ["直播机-B02", "PC-B02", "192.168.10.22"],
  ["直播机-B03", "PC-B03", "192.168.10.23"],
  ["备用-01", "PC-Spare01", "192.168.10.31"],
  ["备用-02", "PC-Spare02", "192.168.10.32"],
  ["测试机-01", "PC-Test01", "192.168.10.41"],
  ["测试机-02", "PC-Test02", "192.168.10.42"],
  ["测试机-03", "PC-Test03", "192.168.10.43"],
  ["测试机-04", "PC-Test04", "192.168.10.44"],
];

const statuses: Device["status"][] = [
  "online", "online", "online", "online", "online", "online",
  "online", "online", "connecting", "offline", "error", "online",
];

export function buildMockDevices(): Device[] {
  const now = new Date().toISOString();
  return names.map(([device_name, hostname, ip_address], i) => ({
    device_id: i + 1,
    device_name,
    hostname,
    ip_address,
    group_id: i < 3 ? 1 : i < 6 ? 2 : i < 8 ? 3 : 4,
    status: statuses[i] ?? "unknown",
    last_seen: statuses[i] === "offline" ? null : now,
    remark: i === 8 ? "画面获取异常，排查中" : "",
  }));
}

export const mockAlerts: Alert[] = [
  { alert_id: 1, device_id: 10, device_name: "测试机-02", type: "offline", message: "设备离线，无法连接", created_at: new Date(Date.now() - 1000 * 60 * 12).toISOString() },
  { alert_id: 2, device_id: 9, device_name: "测试机-01", type: "frame_failed", message: "桌面画面获取失败", created_at: new Date(Date.now() - 1000 * 60 * 3).toISOString() },
  { alert_id: 3, device_id: 11, device_name: "测试机-03", type: "connect_failed", message: "WebAPI 连接超时", created_at: new Date(Date.now() - 1000 * 60 * 1).toISOString() },
];

export const mockSettings: Settings = {
  veyon_path: "",
  webapi_port: 11080,
  refresh_interval: 5,
  frame_quality: 75,
  frame_width: 1920,
};

export const mockVeyonStatus: VeyonStatus = {
  installed: false,
  install_path: null,
  cli_available: false,
  service_running: null,
  webapi_enabled: null,
  webapi_port: null,
  plugin_installed: null,
};
