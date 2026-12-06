import { useEffect, useState } from "react";
import { DeviceGrid } from "@/components/device/DeviceGrid";
import { setView } from "@/services/deviceService";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";
import type { Device } from "@/types";

/** 每页设备数：画面只刷新当前页，30 台是并发与内存的平衡点 */
const PAGE_SIZE = 30;
/** 总览页状态轮询间隔（秒） */
const OVERVIEW_STATUS_INTERVAL = 10;
/** 非总览页状态轮询间隔（秒） */
const OTHER_PAGE_STATUS_INTERVAL = 30;

function match(d: Device, search: string, groupId: number | null): boolean {
  if (groupId !== null && d.group_id !== groupId) return false;
  if (!search.trim()) return true;
  const q = search.toLowerCase();
  return [d.device_name, d.ip_address, d.hostname].some((v) => v.toLowerCase().includes(q));
}

export function Dashboard() {
  const devices = useWorkbenchStore((s) => s.devices);
  const groups = useWorkbenchStore((s) => s.groups);
  const search = useWorkbenchStore((s) => s.search);
  const filterGroupId = useWorkbenchStore((s) => s.filterGroupId);
  const setActivePage = useWorkbenchStore((s) => s.setActivePage);

  const [page, setPage] = useState(1);
  // 搜索/分组变化时回到第一页（渲染期调整，避免在 effect 里同步 setState）
  const [filterKey, setFilterKey] = useState(`${search}|${filterGroupId}`);
  const nextFilterKey = `${search}|${filterGroupId}`;
  if (nextFilterKey !== filterKey) {
    setFilterKey(nextFilterKey);
    setPage(1);
  }

  const filtered = devices.filter((d) => match(d, search, filterGroupId));
  const pageCount = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
  const safePage = Math.min(page, pageCount);
  const pageDevices = filtered.slice((safePage - 1) * PAGE_SIZE, safePage * PAGE_SIZE);
  const idsKey = pageDevices.map((d) => d.device_id).join(",");

  // 切页：清空旧页帧并通知主进程只抓当前页
  useEffect(() => {
    const ids = idsKey ? idsKey.split(",").map(Number) : [];
    setActivePage(ids);
    void setView(ids, OVERVIEW_STATUS_INTERVAL);
  }, [idsKey, setActivePage]);

  // 离开总览：停止抓画面，状态降频到 30 秒
  useEffect(
    () => () => {
      setActivePage([]);
      void setView([], OTHER_PAGE_STATUS_INTERVAL);
    },
    [setActivePage],
  );

  const pages = Array.from({ length: pageCount }, (_, i) => i + 1);

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <h2 className="text-sm font-medium text-text-secondary">
          全部设备 · 共 {filtered.length} 台 · 每页 {PAGE_SIZE} 台
          {pageCount > 1 && ` · 第 ${safePage} / ${pageCount} 页`}
        </h2>
      </div>

      <DeviceGrid devices={pageDevices} groups={groups} />

      {pageCount > 1 && (
        <div className="flex flex-wrap items-center justify-center gap-1 pt-1">
          <PageButton disabled={safePage === 1} onClick={() => setPage(safePage - 1)}>
            上一页
          </PageButton>
          {pages.map((n) => (
            <PageButton key={n} active={n === safePage} onClick={() => setPage(n)}>
              {n}
            </PageButton>
          ))}
          <PageButton disabled={safePage === pageCount} onClick={() => setPage(safePage + 1)}>
            下一页
          </PageButton>
        </div>
      )}
    </div>
  );
}

function PageButton({
  children,
  active = false,
  disabled = false,
  onClick,
}: {
  children: React.ReactNode;
  active?: boolean;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className={
        "min-w-8 rounded-[var(--radius-control)] border px-2 py-1 text-xs transition-colors disabled:opacity-40 " +
        (active
          ? "border-accent bg-accent text-white"
          : "border-border text-text-secondary hover:bg-bg-hover hover:text-text-primary")
      }
    >
      {children}
    </button>
  );
}
