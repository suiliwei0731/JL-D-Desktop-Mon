import { RefreshCw, Search } from "lucide-react";
import { useLocation } from "react-router-dom";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";

const titles: Record<string, string> = {
  "/": "监控总览",
  "/devices": "设备管理",
  "/groups": "分组管理",
  "/alerts": "异常告警",
  "/accounts": "管理员账号",
  "/settings": "系统设置",
};

export function TopBar() {
  const {
    devices, groups, search, setSearch, filterGroupId, setFilterGroup,
    synchronize, loading,
  } = useWorkbenchStore();
  const location = useLocation();
  const title = titles[location.pathname] ?? "简流-Desktop Mon";

  const online = devices.filter((d) => d.status === "online").length;
  const offline = devices.filter((d) => d.status === "offline").length;
  const err = devices.filter((d) => d.status === "error").length;

  return (
    <header className="flex h-14 shrink-0 items-center gap-3 border-b border-border bg-bg-base px-5">
      <h1 className="text-base font-semibold text-text-primary">{title}</h1>

      <div className="ml-4 flex shrink-0 items-center gap-2 text-xs">
        <span className="rounded-full bg-status-online/10 px-2 py-0.5 text-status-online">在线 {online}</span>
        <span className="rounded-full bg-status-offline/10 px-2 py-0.5 text-status-offline">离线 {offline}</span>
        <span className="rounded-full bg-status-error/10 px-2 py-0.5 text-status-error">异常 {err}</span>
      </div>

      <div className="ml-auto flex items-center gap-2">
        <div className="relative w-44 min-w-0 2xl:w-56">
          <Search className="pointer-events-none absolute left-2.5 top-1/2 h-4 w-4 -translate-y-1/2 text-text-muted" />
          <Input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="搜索设备名 / IP / 主机名"
            className="pl-8"
          />
        </div>

        <Select
          value={filterGroupId === null ? "all" : String(filterGroupId)}
          onValueChange={(v) => setFilterGroup(v === "all" ? null : Number(v))}
        >
          <SelectTrigger className="w-32 shrink-0 2xl:w-40">
            <SelectValue placeholder="全部分组" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="all">全部分组</SelectItem>
            {groups.map((g) => (
              <SelectItem key={g.group_id} value={String(g.group_id)}>
                {g.name}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>

        <button
          type="button"
          onClick={() => {
            // 错误已写入全局 loadError，这里只阻止未处理 Promise  rejection。
            void synchronize().catch(() => undefined);
          }}
          disabled={loading}
          className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--radius-control)] border border-border text-text-secondary transition-colors hover:bg-bg-hover hover:text-text-primary disabled:opacity-50"
          title="刷新"
        >
          <RefreshCw className={"h-4 w-4 " + (loading ? "animate-spin" : "")} />
        </button>
      </div>
    </header>
  );
}
