import type { Device, Group } from "@/types";
import { DeviceCard } from "./DeviceCard";

interface Props {
  devices: Device[];
  groups: Group[];
}

/** 固定卡片宽度、按窗口宽度自动排版；不再提供手选列数 */
export function DeviceGrid({ devices, groups }: Props) {
  const groupName = (id: number | null) => groups.find((g) => g.group_id === id)?.name;

  if (devices.length === 0) {
    return (
      <div className="flex h-64 items-center justify-center rounded-[var(--radius-card)] border border-dashed border-border text-sm text-text-muted">
        没有匹配的设备
      </div>
    );
  }

  return (
    <div
      className="grid gap-3"
      style={{ gridTemplateColumns: "repeat(auto-fill, 260px)" }}
    >
      {devices.map((d) => (
        <DeviceCard key={d.device_id} device={d} groupName={groupName(d.group_id)} />
      ))}
    </div>
  );
}
