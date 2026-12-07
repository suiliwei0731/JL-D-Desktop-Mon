import { useEffect } from "react";
import { HashRouter, Navigate, Route, Routes } from "react-router-dom";
import { listen } from "@tauri-apps/api/event";
import { MainLayout } from "@/components/layout/MainLayout";
import { isTauri } from "@/lib/ipc";
import { Accounts } from "@/pages/Accounts";
import { Alerts } from "@/pages/Alerts";
import { Dashboard } from "@/pages/Dashboard";
import { Devices } from "@/pages/Devices";
import { Groups } from "@/pages/Groups";
import { Login } from "@/pages/Login";
import { Settings } from "@/pages/Settings";
import { useAuthStore } from "@/stores/useAuthStore";
import type { AuthExpired } from "@/types";

export default function App() {
  const initialized = useAuthStore((s) => s.initialized);
  const session = useAuthStore((s) => s.session);
  const initialize = useAuthStore((s) => s.initialize);
  const expire = useAuthStore((s) => s.expire);

  useEffect(() => {
    void initialize();
  }, [initialize]);

  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void listen<AuthExpired>("auth://expired", (event) => expire(event.payload)).then((dispose) => {
      if (disposed) dispose();
      else unlisten = dispose;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [expire]);

  return (
    <HashRouter>
      {!initialized ? (
        <div className="flex h-screen items-center justify-center bg-bg-base text-sm text-text-secondary">
          正在检查登录状态…
        </div>
      ) : !session ? (
        <Login />
      ) : (
        <Routes>
          <Route element={<MainLayout />}>
            <Route path="/" element={<Dashboard />} />
            <Route path="/devices" element={<Devices />} />
            <Route path="/groups" element={<Groups />} />
            <Route path="/alerts" element={<Alerts />} />
            <Route path="/accounts" element={<Accounts />} />
            <Route path="/settings" element={<Settings />} />
            <Route path="*" element={<Navigate to="/" replace />} />
          </Route>
        </Routes>
      )}
    </HashRouter>
  );
}
