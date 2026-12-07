import { useEffect } from "react";
import { Outlet } from "react-router-dom";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";
import { Sidebar } from "./Sidebar";
import { StatusBar } from "./StatusBar";
import { TopBar } from "./TopBar";
import { BigScreen } from "@/components/bigscreen/BigScreen";

export function MainLayout() {
  const loadAll = useWorkbenchStore((s) => s.loadAll);
  const detectVeyon = useWorkbenchStore((s) => s.detectVeyon);
  const attachEvents = useWorkbenchStore((s) => s.attachEvents);
  const bigscreenDeviceId = useWorkbenchStore((s) => s.bigscreenDeviceId);
  const loadError = useWorkbenchStore((s) => s.loadError);

  useEffect(() => {
    void loadAll();
    void detectVeyon();
  }, [loadAll, detectVeyon]);

  // 订阅主进程轮询事件（状态/画面），非 Tauri 环境自动空实现
  useEffect(() => {
    let dispose: (() => void) | undefined;
    let cancelled = false;
    void attachEvents().then((d) => {
      if (cancelled) d();
      else dispose = d;
    });
    return () => {
      cancelled = true;
      dispose?.();
    };
  }, [attachEvents]);

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-bg-base text-text-primary">
      <Sidebar />
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        <TopBar />
        <main className="flex-1 overflow-auto p-5">
          {loadError && (
            <div
              role="alert"
              className="mb-4 flex items-center justify-between gap-4 rounded-[var(--radius-card)] border border-status-error/40 bg-status-error/10 px-3 py-2 text-sm text-status-error"
            >
              <span>{loadError}</span>
              <button
                type="button"
                className="shrink-0 rounded-[var(--radius-control)] border border-status-error/40 px-2 py-1 text-xs hover:bg-status-error/10"
                onClick={() => {
                  void loadAll();
                  void detectVeyon();
                }}
              >
                重新加载
              </button>
            </div>
          )}
          <Outlet />
        </main>
        <StatusBar />
      </div>
      {bigscreenDeviceId != null && <BigScreen key={bigscreenDeviceId} />}
    </div>
  );
}
