import { memo } from "react";
import { Monitor, MonitorPlay } from "lucide-react";
import { formatDateTime } from "@/lib/utils";
import type { Device } from "@/types";
import { Button } from "@/components/ui/button";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";
import { ScreenFrame } from "./ScreenFrame";
import { StatusBadge } from "./StatusBadge";

interface Props {
  device: Device;
  groupName?: string;
}

function DeviceCardInner({ device, groupName }: Props) {
  const session = useWorkbenchStore((s) => s.session);
  const openSession = useWorkbenchStore((s) => s.openSession);
  // 只订阅本卡片的帧；非当前页的帧不会写入 store
  const frameUrl = useWorkbenchStore((s) => s.frames[device.device_id]);

  const hasFrame = !!frameUrl && device.status === "online";
  const activeHere = session.active && session.device_id === device.device_id;
  const otherActive = session.active && !activeHere;
  const online = device.status === "online";
  const disabled = activeHere || otherActive || !online;
  const hint = activeHere
    ? "该设备正在单机监控中"
    : otherActive
      ? "已有单机监控窗口打开，请先关闭"
      : !online
        ? "设备离线，无法打开单机监控"
        : "打开 Veyon 单机监控（窗口内可切换查看/控制）";

  const handleOpen = async () => {
    const error = await openSession(device.device_id);
    if (error) window.alert(error);
  };

  return (
    <div className="group relative overflow-hidden rounded-[var(--radius-card)] border border-border bg-bg-sub transition-colors hover:border-accent/40">
      <div className="relative aspect-video w-full overflow-hidden bg-black">
        {hasFrame ? (
          <ScreenFrame
            src={frameUrl}
            alt={device.device_name}
            className="h-full w-full"
          />
        ) : (
          <div className="flex h-full w-full flex-col items-center justify-center gap-2 bg-bg-base text-text-muted">
            <Monitor className="h-8 w-8 opacity-50" />
            <span className="text-xs">{device.status === "offline" ? "设备离线" : "无信号"}</span>
          </div>
        )}
        <span className="absolute left-2 top-2">
          <StatusBadge status={device.status} />
        </span>
      </div>

      <div className="p-3">
        <div className="truncate text-sm font-medium text-text-primary">{device.device_name}</div>
        <div className="truncate text-xs text-text-muted">
          {device.ip_address} · {device.hostname}
        </div>
        <div className="mt-2 flex items-center justify-between text-xs text-text-muted">
          <span className="truncate">{groupName ?? "未分组"}</span>
          <span>{formatDateTime(device.last_seen)}</span>
        </div>
      </div>

      <div className="absolute inset-x-0 bottom-0 flex translate-y-full items-center justify-center bg-bg-elevated/95 p-2 backdrop-blur transition-transform duration-150 group-hover:translate-y-0">
        <Button
          size="sm"
          variant="secondary"
          className="w-full"
          onClick={handleOpen}
          disabled={disabled}
          title={hint}
        >
          <MonitorPlay className="h-3.5 w-3.5" /> {activeHere ? "监控中" : "单机监控"}
        </Button>
      </div>
    </div>
  );
}

/** 卡片持有固定宽度（由网格列决定），状态/画面变化时只重渲染对应卡片 */
export const DeviceCard = memo(DeviceCardInner);
