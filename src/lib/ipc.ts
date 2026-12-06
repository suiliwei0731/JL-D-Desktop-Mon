import { invoke } from "@tauri-apps/api/core";
import type { ApiResult } from "@/types";

/** 当前是否运行在 Tauri 容器内（浏览器 vite 预览时为 false） */
export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * 调用 Tauri command。Rust 侧命令已统一返回 `{ ok, data, error }`，
 * 这里直接透传，不再二次包装；仅在 IPC 层异常时构造错误结果。
 * 非 Tauri 环境返回 NOT_TAURI，由调用方决定是否回退 mock。
 */
export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<ApiResult<T>> {
  if (!isTauri()) {
    return { ok: false, error: { code: "NOT_TAURI", message: "非 Tauri 环境" } };
  }
  try {
    return await invoke<ApiResult<T>>(cmd, args);
  } catch (e) {
    return { ok: false, error: { code: "IPC_ERROR", message: String(e) } };
  }
}
