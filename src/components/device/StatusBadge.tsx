import { cn } from "@/lib/utils";
import type { DeviceStatus } from "@/types";

const map: Record<
  DeviceStatus,
  { label: string; dot: string; text: string; bg: string; border: string }
> = {
  online: { label: "在线", dot: "bg-status-online", text: "text-status-online", bg: "bg-status-online/10", border: "border-status-online/30" },
  offline: { label: "离线", dot: "bg-status-offline", text: "text-status-offline", bg: "bg-status-offline/10", border: "border-status-offline/30" },
  connecting: { label: "连接中", dot: "bg-status-warning", text: "text-status-warning", bg: "bg-status-warning/10", border: "border-status-warning/30" },
  error: { label: "异常", dot: "bg-status-error", text: "text-status-error", bg: "bg-status-error/10", border: "border-status-error/30" },
  unknown: { label: "未知", dot: "bg-text-muted", text: "text-text-muted", bg: "bg-bg-elevated", border: "border-border" },
};

export function StatusBadge({ status, className }: { status: DeviceStatus; className?: string }) {
  const s = map[status];
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-xs font-medium",
        s.bg, s.text, s.border, className,
      )}
    >
      <span className={cn("h-1.5 w-1.5 rounded-full", s.dot, status === "connecting" && "animate-pulse")} />
      {s.label}
    </span>
  );
}
