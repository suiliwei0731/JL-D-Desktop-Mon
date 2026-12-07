import { isTauri } from "@/lib/ipc";
import { formatDateTime } from "@/lib/utils";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";

export function StatusBar() {
  const { devices, lastRefreshedAt, veyon, syncStatus } = useWorkbenchStore();
  const browserPreview = !isTauri();
  const online = devices.filter((d) => d.status === "online").length;

  return (
    <footer className="flex h-8 shrink-0 items-center justify-between border-t border-border bg-bg-sub px-5 text-xs text-text-muted">
      <div className="flex items-center gap-4">
        <span>设备总数 {devices.length}</span>
        <span>在线 {online}</span>
        <span className={syncStatus?.last_error ? "text-status-error" : undefined}>
          {syncStatus
            ? syncStatus.last_error
              ? "管理机同步异常"
              : `管理机同步 V${syncStatus.last_sync_version}`
            : "管理机同步等待中"}
        </span>
        {browserPreview && (
          <span className="rounded bg-status-warning/15 px-1.5 py-0.5 text-status-warning">
            浏览器预览（未连接 Tauri 主进程）
          </span>
        )}
      </div>
      <div className="flex items-center gap-4">
        <span>最近刷新 {formatDateTime(lastRefreshedAt)}</span>
        <span>Veyon {veyon.installed ? "已就绪" : "未就绪"}</span>
      </div>
    </footer>
  );
}
