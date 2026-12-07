import { create } from "zustand";
import { managerApi } from "@/services/manager";
import type {
  AdminAccount,
  CosArchiveStatus,
  CosConfigView,
  InitialAdminAccount,
  IpcResponse,
  ManagerStatus,
  SyncOverview,
} from "@/types";

interface ManagerStore {
  status: ManagerStatus | null;
  accounts: AdminAccount[];
  sync: SyncOverview | null;
  cosConfig: CosConfigView | null;
  cosStatus: CosArchiveStatus | null;
  initialAccounts: InitialAdminAccount[];
  credential: InitialAdminAccount | null;
  loading: boolean;
  busyAccount: string | null;
  error: string | null;
  notice: string | null;
  load: () => Promise<void>;
  refresh: () => Promise<void>;
  resetAccount: (username: string) => Promise<void>;
  setAccountEnabled: (username: string, enabled: boolean) => Promise<void>;
  dismissInitialAccounts: () => void;
  dismissCredential: () => void;
  clearMessages: () => void;
}

function requireData<T>(response: IpcResponse<T>): T {
  if (!response.ok || response.data === null) {
    throw new Error(response.error?.message ?? "管理机未返回有效数据");
  }
  return response.data;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "IPC 调用失败，请检查管理机运行状态";
}

export const useManagerStore = create<ManagerStore>((set, get) => ({
  status: null,
  accounts: [],
  sync: null,
  cosConfig: null,
  cosStatus: null,
  initialAccounts: [],
  credential: null,
  loading: true,
  busyAccount: null,
  error: null,
  notice: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const initial = requireData(await managerApi.initialAccountsTake());
      if (initial.length > 0) {
        set({ initialAccounts: initial });
      }
      await get().refresh();
    } catch (error) {
      set({ error: errorMessage(error) });
    } finally {
      set({ loading: false });
    }
  },

  refresh: async () => {
    try {
      const [status, accounts, sync, cosConfig, cosStatus] = await Promise.all([
        managerApi.status(),
        managerApi.accountsList(),
        managerApi.syncOverview(),
        managerApi.cosConfig(),
        managerApi.cosArchiveStatus(),
      ]);
      set({
        status: requireData(status),
        accounts: requireData(accounts),
        sync: requireData(sync),
        cosConfig: requireData(cosConfig),
        cosStatus: requireData(cosStatus),
        error: null,
      });
    } catch (error) {
      set({ error: errorMessage(error) });
    }
  },

  resetAccount: async (username) => {
    set({ busyAccount: username, error: null, notice: null });
    try {
      const credential = requireData(await managerApi.accountReset(username));
      set({
        credential,
        notice: `${username} 已重置，原会话已撤销`,
      });
      await get().refresh();
    } catch (error) {
      set({ error: errorMessage(error) });
    } finally {
      set({ busyAccount: null });
    }
  },

  setAccountEnabled: async (username, enabled) => {
    set({ busyAccount: username, error: null, notice: null });
    try {
      requireData(await managerApi.accountSetEnabled(username, enabled));
      set({
        notice: `${username} 已${enabled ? "启用" : "停用并撤销会话"}`,
      });
      await get().refresh();
    } catch (error) {
      set({ error: errorMessage(error) });
    } finally {
      set({ busyAccount: null });
    }
  },

  dismissInitialAccounts: () => set({ initialAccounts: [] }),
  dismissCredential: () => set({ credential: null }),
  clearMessages: () => set({ error: null, notice: null }),
}));
