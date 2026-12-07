import { create } from "zustand";
import * as svc from "@/services/authService";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";
import type {
  ApiResult,
  AuthExpired,
  AuthLoginResult,
  AuthSessionInfo,
  ChangeInitialPasswordInput,
  LoginInput,
} from "@/types";

interface AuthState {
  initialized: boolean;
  session: AuthSessionInfo | null;
  notice: string | null;
  busy: boolean;
  initialize: () => Promise<void>;
  login: (input: LoginInput) => Promise<AuthLoginResult | null>;
  changeInitialPassword: (input: ChangeInitialPasswordInput) => Promise<boolean>;
  logout: () => Promise<void>;
  expire: (event: AuthExpired) => void;
  clearNotice: () => void;
}

function unwrap<T>(result: ApiResult<T>, fallback: string): T {
  if (!result.ok || result.data === undefined) {
    throw new Error(result.error?.message ?? fallback);
  }
  return result.data;
}

const errorMessage = (error: unknown, fallback: string): string =>
  error instanceof Error ? error.message : fallback;

export const useAuthStore = create<AuthState>((set) => ({
  initialized: false,
  session: null,
  notice: null,
  busy: false,

  initialize: async () => {
    const result = await svc.getAuthSession();
    if (result.ok) {
      set({ initialized: true, session: result.data ?? null });
    } else {
      set({ initialized: true, session: null, notice: result.error?.message ?? "无法读取登录状态" });
    }
  },

  login: async (input) => {
    set({ busy: true, notice: null });
    try {
      const result = unwrap(await svc.login(input), "登录失败");
      if (result.session) set({ session: result.session, notice: null });
      return result;
    } catch (error) {
      set({ notice: errorMessage(error, "登录失败") });
      return null;
    } finally {
      set({ busy: false });
    }
  },

  changeInitialPassword: async (input) => {
    set({ busy: true, notice: null });
    try {
      const session = unwrap(await svc.changeInitialPassword(input), "修改初始密码失败");
      set({ session, notice: null });
      return true;
    } catch (error) {
      set({ notice: errorMessage(error, "修改初始密码失败") });
      return false;
    } finally {
      set({ busy: false });
    }
  },

  logout: async () => {
    set({ busy: true });
    // 即使服务器暂时不可达，本地也必须退出并停止监控资源。
    await svc.logout();
    useWorkbenchStore.getState().reset();
    set({ session: null, notice: null, busy: false });
  },

  expire: (event) => {
    useWorkbenchStore.getState().reset();
    set({ initialized: true, session: null, notice: event.message, busy: false });
  },

  clearNotice: () => set({ notice: null }),
}));
