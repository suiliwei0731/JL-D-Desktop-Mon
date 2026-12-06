import { useEffect } from "react";
import { Outlet } from "react-router-dom";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";
import { Sidebar } from "./Sidebar";
import { StatusBar } from "./StatusBar";
import { TopBar } from "./TopBar";

export function MainLayout() {
  const loadAll = useWorkbenchStore((s) => s.loadAll);
  const detectVeyon = useWorkbenchStore((s) => s.detectVeyon);
  const attachEvents = useWorkbenchStore((s) => s.attachEvents);
  const session = useWorkbenchStore((s) => s.session);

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
          {session.active && (
            <div className="mb-4 rounded-[var(--radius-card)] border border-accent/30 bg-accent/10 px-3 py-2 text-xs text-text-secondary">
              <span className="font-medium text-accent">单机监控进行中：</span>
              鼠标移到 Veyon 窗口顶部可显示工具栏，点击「远程控制」切换到控制模式；本机回环仅适合查看。
            </div>
          )}
          <Outlet />
        </main>
        <StatusBar />
      </div>
    </div>
  );
}
