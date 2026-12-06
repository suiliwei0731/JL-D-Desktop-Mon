import { create } from "zustand";
import { isTauri } from "@/lib/ipc";
import { mockSettings, mockVeyonStatus } from "@/lib/mock";
import * as svc from "@/services/deviceService";
import type { Alert, Device, DeviceInput, Group, SessionStatus, Settings, VeyonStatus } from "@/types";

interface WorkbenchState {
  devices: Device[];
  groups: Group[];
  alerts: Alert[];
  settings: Settings;
  veyon: VeyonStatus;
  session: SessionStatus;
  /** 当前页设备的最新画面（只保留当前页，切页即清空释放） */
  frames: Record<number, string>;
  /** 当前页设备 ID，用于丢弃非当前页迟到的帧 */
  activePageIds: number[];
  loading: boolean;
  search: string;
  filterGroupId: number | null;
  lastRefreshedAt: string | null;
  loadAll: () => Promise<void>;
  reloadDevices: () => Promise<void>;
  setSearch: (s: string) => void;
  setFilterGroup: (id: number | null) => void;
  setActivePage: (ids: number[]) => void;
  addDevice: (input: DeviceInput) => Promise<Device>;
  updateDevice: (id: number, input: DeviceInput) => Promise<void>;
  removeDevice: (id: number) => Promise<void>;
  addGroup: (name: string, remark: string) => Promise<Group>;
  removeGroup: (id: number) => Promise<void>;
  moveDevice: (deviceId: number, groupId: number | null) => Promise<void>;
  updateSettings: (patch: Partial<Settings>) => Promise<void>;
  detectVeyon: () => Promise<void>;
  /** 打开单机监控；返回错误文案，成功返回 null */
  openSession: (deviceId: number) => Promise<string | null>;
  /** 订阅主进程轮询事件，返回取消订阅函数 */
  attachEvents: () => Promise<() => void>;
  applyStatus: (deviceId: number, status: string) => void;
  applyFrame: (deviceId: number, dataUrl: string) => void;
}

const STATUSES: Device["status"][] = ["online", "offline", "connecting", "error", "unknown"];
const toStatus = (s: string): Device["status"] =>
  STATUSES.includes(s as Device["status"]) ? (s as Device["status"]) : "unknown";

const nextId = (items: { device_id: number }[] | { group_id: number }[]): number =>
  items.reduce((m, x) => Math.max(m, "device_id" in x ? x.device_id : x.group_id), 0) + 1;

export const useWorkbenchStore = create<WorkbenchState>((set, get) => ({
  devices: [],
  groups: [],
  alerts: [],
  settings: mockSettings,
  veyon: mockVeyonStatus,
  session: { active: false, device_id: null },
  frames: {},
  activePageIds: [],
  loading: false,
  search: "",
  filterGroupId: null,
  lastRefreshedAt: null,

  loadAll: async () => {
    set({ loading: true });
    const [devices, groups, alerts, settings, session] = await Promise.all([
      svc.listDevices(),
      svc.listGroups(),
      svc.listAlerts(),
      svc.getSettings(),
      svc.sessionStatus(),
    ]);
    set({ devices, groups, alerts, settings, session, loading: false, lastRefreshedAt: new Date().toISOString() });
  },

  reloadDevices: async () => {
    const devices = await svc.listDevices();
    set({ devices, lastRefreshedAt: new Date().toISOString() });
  },

  setSearch: (s) => set({ search: s }),
  setFilterGroup: (id) => set({ filterGroupId: id }),
  // 切页：先清空旧页帧（释放位图），再记录新页设备
  setActivePage: (ids) => set({ activePageIds: ids, frames: {} }),

  addDevice: async (input) => {
    if (isTauri()) {
      const r = await svc.createDevice(input);
      if (r.ok && r.data) {
        await get().reloadDevices();
        return r.data;
      }
    }
    // 非 Tauri：本地模拟
    const d: Device = {
      device_id: nextId(get().devices) as number,
      ...input,
      status: "unknown",
      last_seen: null,
    };
    set({ devices: [d, ...get().devices] });
    return d;
  },

  updateDevice: async (id, input) => {
    if (isTauri()) {
      await svc.updateDevice(id, input);
      await get().reloadDevices();
      return;
    }
    set({ devices: get().devices.map((d) => (d.device_id === id ? { ...d, ...input } : d)) });
  },

  removeDevice: async (id) => {
    if (isTauri()) {
      await svc.deleteDevice(id);
      await get().reloadDevices();
      return;
    }
    set({ devices: get().devices.filter((d) => d.device_id !== id) });
  },

  addGroup: async (name, remark) => {
    if (isTauri()) {
      const r = await svc.createGroup(name, remark);
      if (r.ok && r.data) return r.data;
    }
    const g: Group = { group_id: nextId(get().groups) as number, name, remark };
    set({ groups: [...get().groups, g] });
    return g;
  },

  removeGroup: async (id) => {
    if (isTauri()) {
      await svc.deleteGroup(id);
    }
    set({ groups: get().groups.filter((g) => g.group_id !== id) });
  },

  moveDevice: async (deviceId, groupId) => {
    if (isTauri()) {
      await svc.moveDevice(deviceId, groupId);
      await get().reloadDevices();
      return;
    }
    set({ devices: get().devices.map((d) => (d.device_id === deviceId ? { ...d, group_id: groupId } : d)) });
  },

  updateSettings: async (patch) => {
    const next = { ...get().settings, ...patch };
    if (isTauri()) {
      await svc.saveSettings(next);
    }
    set({ settings: next });
  },

  detectVeyon: async () => {
    const veyon = await svc.detectVeyon();
    set({ veyon });
  },

  openSession: async (deviceId) => {
    if (!isTauri()) return "单机监控需在桌面端运行";
    const r = await svc.openSession(deviceId);
    if (!r.ok) return r.error?.message ?? "打开单机监控失败";
    set({ session: { active: true, device_id: deviceId } });
    return null;
  },

  attachEvents: async () => {
    if (!isTauri()) return () => {};
    const { listen } = await import("@tauri-apps/api/event");
    const unStatus = await listen<{ deviceId: number; status: string; detail?: string }>(
      "veyon://status",
      (e) => get().applyStatus(e.payload.deviceId, e.payload.status),
    );
    const unFrame = await listen<{ deviceId: number; dataUrl: string }>("veyon://frame", (e) =>
      get().applyFrame(e.payload.deviceId, e.payload.dataUrl),
    );
    const unSession = await listen<SessionStatus>("veyon://session", (e) =>
      set({ session: e.payload }),
    );
    return () => {
      unStatus();
      unFrame();
      unSession();
    };
  },

  applyStatus: (deviceId, status) => {
    const s = toStatus(status);
    // 离线设备立即丢弃画面，避免保留过期位图
    if (s !== "online") {
      const { frames } = get();
      if (frames[deviceId]) {
        const next = { ...frames };
        delete next[deviceId];
        set({ frames: next });
      }
    }
    set({
      devices: get().devices.map((d) => (d.device_id === deviceId ? { ...d, status: s } : d)),
    });
  },

  applyFrame: (deviceId, dataUrl) => {
    // 只接受当前页设备的帧；其余页迟到的结果直接丢弃，避免内存累积
    if (!get().activePageIds.includes(deviceId)) return;
    set({ frames: { ...get().frames, [deviceId]: dataUrl } });
  },
}));
