import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "@/lib/ipc";
import * as svc from "@/services/deviceService";
import type { Alert, ApiResult, Device, DeviceInput, Group, ImportResult, Settings, SyncStatus, VeyonStatus } from "@/types";

interface WorkbenchState {
  devices: Device[];
  groups: Group[];
  alerts: Alert[];
  settings: Settings;
  veyon: VeyonStatus;
  syncStatus: SyncStatus | null;
  /** 大屏查看中的设备 ID；null 表示未进入大屏 */
  bigscreenDeviceId: number | null;
  /** 当前页设备的最新画面（只保留当前页，切页即清空释放） */
  frames: Record<number, string>;
  /** 当前页设备 ID，用于丢弃非当前页迟到的帧 */
  activePageIds: number[];
  loading: boolean;
  loadError: string | null;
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
  updateGroup: (id: number, name: string, remark: string) => Promise<void>;
  removeGroup: (id: number) => Promise<void>;
  moveDevice: (deviceId: number, groupId: number | null) => Promise<void>;
  updateSettings: (patch: Partial<Settings>) => Promise<void>;
  detectVeyon: () => Promise<void>;
  refreshSyncStatus: () => Promise<void>;
  synchronize: () => Promise<void>;
  importAgent: (path: string) => Promise<ImportResult>;
  /** 进入大屏查看指定设备 */
  enterBigScreen: (deviceId: number) => void;
  /** 退出大屏查看 */
  exitBigScreen: () => void;
  /** 退出或被踢后清空全部监控数据，避免下一账号看到旧会话画面 */
  reset: () => void;
  /** 订阅主进程轮询事件，返回取消订阅函数 */
  attachEvents: () => Promise<() => void>;
  applyStatus: (deviceId: number, status: string) => void;
  applyFrame: (deviceId: number, dataUrl: string) => void;
}

const STATUSES: Device["status"][] = ["online", "offline", "connecting", "error", "unknown"];
const toStatus = (s: string): Device["status"] =>
  STATUSES.includes(s as Device["status"]) ? (s as Device["status"]) : "unknown";

const DEFAULT_SETTINGS: Settings = {
  veyon_path: "",
  webapi_port: 11080,
  refresh_interval: 5,
  frame_quality: 75,
  frame_width: 1920,
};

const INITIAL_VEYON_STATUS: VeyonStatus = {
  installed: false,
  install_path: null,
  cli_available: false,
  service_running: null,
  webapi_enabled: null,
  webapi_port: null,
  plugin_installed: null,
};

function unwrap<T>(result: ApiResult<T>, fallback: string): T {
  if (!result.ok || result.data === undefined) {
    throw new Error(result.error?.message ?? fallback);
  }
  return result.data;
}

const errorMessage = (error: unknown): string =>
  error instanceof Error ? error.message : "主进程调用失败，请检查应用运行状态";

export const useWorkbenchStore = create<WorkbenchState>((set, get) => ({
  devices: [],
  groups: [],
  alerts: [],
  settings: DEFAULT_SETTINGS,
  veyon: INITIAL_VEYON_STATUS,
  syncStatus: null,
  bigscreenDeviceId: null,
  frames: {},
  activePageIds: [],
  loading: false,
  loadError: null,
  search: "",
  filterGroupId: null,
  lastRefreshedAt: null,

  loadAll: async () => {
    set({ loading: true, loadError: null });
    try {
      const [devices, groups, alerts, settings, syncStatus] = await Promise.all([
        svc.listDevices(),
        svc.listGroups(),
        svc.listAlerts(),
        svc.getSettings(),
        svc.getSyncStatus(),
      ]);
      set({ devices, groups, alerts, settings, syncStatus, loading: false, lastRefreshedAt: new Date().toISOString() });
    } catch (error) {
      set({ loading: false, loadError: errorMessage(error) });
    }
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
    const device = unwrap(await svc.createDevice(input), "添加设备失败");
    await get().reloadDevices();
    return device;
  },

  updateDevice: async (id, input) => {
    unwrap(await svc.updateDevice(id, input), "更新设备失败");
    await get().reloadDevices();
  },

  removeDevice: async (id) => {
    try {
      unwrap(await svc.deleteDevice(id), "删除设备失败");
      await get().reloadDevices();
    } catch (error) {
      set({ loadError: errorMessage(error) });
    }
  },

  addGroup: async (name, remark) => {
    const group = unwrap(await svc.createGroup(name, remark), "创建分组失败");
    set({ groups: [...get().groups, group] });
    return group;
  },

  updateGroup: async (id, name, remark) => {
    unwrap(await svc.updateGroup(id, name, remark), "更新分组失败");
    const groups = await svc.listGroups();
    set({ groups, lastRefreshedAt: new Date().toISOString() });
  },

  removeGroup: async (id) => {
    try {
      unwrap(await svc.deleteGroup(id), "删除分组失败");
      set({ groups: get().groups.filter((g) => g.group_id !== id) });
    } catch (error) {
      set({ loadError: errorMessage(error) });
    }
  },

  moveDevice: async (deviceId, groupId) => {
    unwrap(await svc.moveDevice(deviceId, groupId), "移动设备分组失败");
    await get().reloadDevices();
  },

  updateSettings: async (patch) => {
    const next = { ...get().settings, ...patch };
    set({ settings: next });
    try {
      unwrap(await svc.saveSettings(next), "保存设置失败");
    } catch (error) {
      set({ loadError: errorMessage(error) });
    }
  },

  detectVeyon: async () => {
    try {
      const veyon = await svc.detectVeyon();
      set({ veyon });
    } catch (error) {
      set({ loadError: errorMessage(error) });
    }
  },

  refreshSyncStatus: async () => {
    try {
      set({ syncStatus: await svc.getSyncStatus() });
    } catch (error) {
      set({ loadError: errorMessage(error) });
    }
  },

  synchronize: async () => {
    set({ loading: true, loadError: null });
    try {
      const syncStatus = await svc.syncNow();
      const [devices, groups] = await Promise.all([svc.listDevices(), svc.listGroups()]);
      set({ devices, groups, syncStatus, loading: false, lastRefreshedAt: new Date().toISOString() });
    } catch (error) {
      set({ loading: false, loadError: errorMessage(error) });
      throw error;
    }
  },

  importAgent: async (path) => {
    const result = unwrap(await svc.importAgentDevice(path), "导入 Agent 设备失败");
    const [devices, groups, syncStatus] = await Promise.all([
      svc.listDevices(),
      svc.listGroups(),
      svc.getSyncStatus(),
    ]);
    set({ devices, groups, syncStatus, lastRefreshedAt: new Date().toISOString() });
    return result;
  },

  enterBigScreen: (deviceId) => set({ bigscreenDeviceId: deviceId }),
  exitBigScreen: () => set({ bigscreenDeviceId: null }),

  reset: () =>
    set({
      devices: [],
      groups: [],
      alerts: [],
      settings: DEFAULT_SETTINGS,
      veyon: INITIAL_VEYON_STATUS,
      syncStatus: null,
      bigscreenDeviceId: null,
      frames: {},
      activePageIds: [],
      loading: false,
      loadError: null,
      search: "",
      filterGroupId: null,
      lastRefreshedAt: null,
    }),

  attachEvents: async () => {
    if (!isTauri()) return () => {};
    const unStatus = await listen<{ deviceId: number; status: string; detail?: string }>(
      "veyon://status",
      (e) => get().applyStatus(e.payload.deviceId, e.payload.status),
    );
    const unFrame = await listen<{ deviceId: number; dataUrl: string }>("veyon://frame", (e) =>
      get().applyFrame(e.payload.deviceId, e.payload.dataUrl),
    );
    const unSync = await listen("sync://changed", () => {
      // 初次登录由 loadAll 取全量；退出后的迟到事件直接丢弃。
      if (get().syncStatus === null) return;
      void Promise.all([svc.listDevices(), svc.listGroups(), svc.getSyncStatus()])
        .then(([devices, groups, syncStatus]) => {
          if (get().syncStatus === null || syncStatus.last_sync_version < 0) return;
          set({ devices, groups, syncStatus, lastRefreshedAt: new Date().toISOString() });
        })
        .catch((error: unknown) => set({ loadError: errorMessage(error) }));
    });
    return () => {
      unStatus();
      unFrame();
      unSync();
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
