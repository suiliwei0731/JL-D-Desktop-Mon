import { Badge } from "@/components/ui/badge";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { formatDateTime } from "@/lib/utils";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";
import type { AlertType } from "@/types";

const meta: Record<AlertType, { label: string; cls: string }> = {
  offline: { label: "离线", cls: "bg-status-offline/15 text-status-offline border-status-offline/30" },
  connect_failed: { label: "连接失败", cls: "bg-status-error/15 text-status-error border-status-error/30" },
  frame_failed: { label: "画面失败", cls: "bg-status-warning/15 text-status-warning border-status-warning/30" },
  service_error: { label: "服务异常", cls: "bg-status-error/15 text-status-error border-status-error/30" },
  remote_view: { label: "单机监控", cls: "bg-accent/15 text-accent border-accent/30" },
  remote_control: { label: "远程控制", cls: "bg-accent/15 text-accent border-accent/30" },
};

export function Alerts() {
  const alerts = useWorkbenchStore((s) => s.alerts);

  return (
    <div className="space-y-4">
      <h2 className="text-sm font-medium text-text-secondary">异常告警 · 共 {alerts.length} 条</h2>
      <div className="overflow-hidden rounded-[var(--radius-card)] border border-border bg-bg-sub">
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead className="w-28">类型</TableHead>
              <TableHead>设备</TableHead>
              <TableHead>详情</TableHead>
              <TableHead className="w-44">时间</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {alerts.length === 0 ? (
              <TableRow>
                <TableCell colSpan={4} className="py-10 text-center text-text-muted">暂无告警</TableCell>
              </TableRow>
            ) : (
              alerts.map((a) => (
                <TableRow key={a.alert_id}>
                  <TableCell>
                    <Badge className={meta[a.type].cls}>{meta[a.type].label}</Badge>
                  </TableCell>
                  <TableCell className="font-medium text-text-primary">{a.device_name ?? "—"}</TableCell>
                  <TableCell className="text-text-secondary">{a.message}</TableCell>
                  <TableCell className="text-xs text-text-muted">{formatDateTime(a.created_at)}</TableCell>
                </TableRow>
              ))
            )}
          </TableBody>
        </Table>
      </div>
    </div>
  );
}
