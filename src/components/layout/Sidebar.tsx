import { AlertTriangle, LayoutGrid, Monitor, Network, Settings } from "lucide-react";
import { NavLink } from "react-router-dom";
import appIcon from "@/assets/app-icon.png";
import { cn } from "@/lib/utils";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";

const nav = [
  { to: "/", label: "监控总览", icon: LayoutGrid, end: true },
  { to: "/devices", label: "设备管理", icon: Monitor, end: false },
  { to: "/groups", label: "分组管理", icon: Network, end: false },
  { to: "/alerts", label: "异常告警", icon: AlertTriangle, end: false },
  { to: "/settings", label: "系统设置", icon: Settings, end: false },
];

export function Sidebar() {
  const veyon = useWorkbenchStore((s) => s.veyon);
  return (
    <aside className="flex w-56 flex-col border-r border-border bg-bg-base">
      <div className="flex h-14 items-center gap-2.5 border-b border-border px-4">
        <img
          src={appIcon}
          alt=""
          className="h-8 w-8 rounded-[var(--radius-control)]"
        />
        <div>
          <div className="text-sm font-semibold text-text-primary">简流-Desktop Mon</div>
          <div className="text-[10px] text-text-muted">局域网PC监控工作台</div>
        </div>
      </div>

      <nav className="flex-1 space-y-0.5 p-2">
        {nav.map(({ to, label, icon: Icon, end }) => (
          <NavLink
            key={to}
            to={to}
            end={end}
            className={({ isActive }) =>
              cn(
                "flex items-center gap-2.5 rounded-[var(--radius-control)] px-3 py-2 text-sm transition-colors",
                isActive
                  ? "bg-bg-elevated text-text-primary"
                  : "text-text-secondary hover:bg-bg-hover hover:text-text-primary",
              )
            }
          >
            <Icon className="h-4 w-4" />
            {label}
          </NavLink>
        ))}
      </nav>

      <div className="border-t border-border p-3">
        <div className="text-[10px] uppercase tracking-wide text-text-muted">Veyon 连接</div>
        <div className="mt-1.5 flex items-center gap-2 text-xs">
          <span className={cn("h-2 w-2 rounded-full", veyon.installed ? "bg-status-online" : "bg-status-offline")} />
          <span className="text-text-secondary">{veyon.installed ? "已检测到 Veyon" : "未检测 / 未安装"}</span>
        </div>
      </div>
    </aside>
  );
}
