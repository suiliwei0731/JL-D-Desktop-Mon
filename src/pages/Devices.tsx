import { useRef, useState } from "react";
import { MonitorPlay, Pencil, Plus, Trash2, Upload } from "lucide-react";
import { DeviceFormDialog } from "@/components/device/DeviceFormDialog";
import { StatusBadge } from "@/components/device/StatusBadge";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { formatDateTime } from "@/lib/utils";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";
import type { Device, DeviceInput } from "@/types";

interface DeviceJson {
  type?: string;
  device_name?: string;
  hostname?: string;
  ip_address?: string;
  group_name?: string;
  remark?: string;
}

function match(d: Device, search: string, groupId: number | null): boolean {
  if (groupId !== null && d.group_id !== groupId) return false;
  if (!search.trim()) return true;
  const q = search.toLowerCase();
  return [d.device_name, d.ip_address, d.hostname].some((v) => v.toLowerCase().includes(q));
}

export function Devices() {
  const devices = useWorkbenchStore((s) => s.devices);
  const groups = useWorkbenchStore((s) => s.groups);
  const search = useWorkbenchStore((s) => s.search);
  const filterGroupId = useWorkbenchStore((s) => s.filterGroupId);
  const session = useWorkbenchStore((s) => s.session);
  const openSession = useWorkbenchStore((s) => s.openSession);
  const addDevice = useWorkbenchStore((s) => s.addDevice);
  const updateDevice = useWorkbenchStore((s) => s.updateDevice);
  const removeDevice = useWorkbenchStore((s) => s.removeDevice);

  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState<Device | null>(null);
  const [importing, setImporting] = useState(false);
  const [importMsg, setImportMsg] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  const filtered = devices.filter((d) => match(d, search, filterGroupId));
  const groupName = (id: number | null) => groups.find((g) => g.group_id === id)?.name ?? "未分组";

  const handleSubmit = async (input: DeviceInput) => {
    if (editing) await updateDevice(editing.device_id, input);
    else await addDevice(input);
  };

  /** 导入 Agent 安装器生成的设备 JSON；按 IP/主机名去重 */
  const handleImportFile = async (file: File) => {
    setImporting(true);
    setImportMsg(null);
    try {
      const parsed = JSON.parse(await file.text());
      const items: DeviceJson[] = Array.isArray(parsed) ? parsed : [parsed];
      const seen = new Set<string>();
      devices.forEach((d) => {
        seen.add(d.ip_address.trim());
        if (d.hostname) seen.add(d.hostname.trim().toLowerCase());
      });

      const added: string[] = [];
      for (const item of items) {
        if (!item || typeof item !== "object") continue;
        const ip = (item.ip_address ?? "").trim();
        const hostname = (item.hostname ?? "").trim();
        const name = (item.device_name || hostname || ip).trim();
        if (!ip || !name) continue;
        if (seen.has(ip) || (hostname && seen.has(hostname.toLowerCase()))) continue;

        const groupNameFromFile = (item.group_name ?? "").trim();
        const group = groupNameFromFile ? groups.find((g) => g.name === groupNameFromFile) : undefined;
        await addDevice({
          device_name: name,
          hostname,
          ip_address: ip,
          group_id: group ? group.group_id : null,
          remark: (item.remark ?? "").trim(),
        });
        seen.add(ip);
        if (hostname) seen.add(hostname.toLowerCase());
        added.push(name);
      }

      if (items.length === 0) {
        setImportMsg("文件中没有设备信息。");
      } else if (added.length === 0) {
        setImportMsg("没有新增设备：IP 或主机名已存在，或文件缺少 ip_address。");
      } else {
        setImportMsg(`导入完成：新增 ${added.length} 台（${added.join("、")}）。`);
      }
    } catch {
      setImportMsg("导入失败：文件不是有效的设备信息 JSON。");
    } finally {
      setImporting(false);
      if (fileRef.current) fileRef.current.value = "";
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <h2 className="text-sm font-medium text-text-secondary">
          设备列表 · 共 {filtered.length} 台
        </h2>
        <div className="flex items-center gap-2">
          <input
            ref={fileRef}
            type="file"
            accept=".json,application/json"
            className="hidden"
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (file) void handleImportFile(file);
            }}
          />
          <Button
            size="sm"
            variant="secondary"
            disabled={importing}
            onClick={() => fileRef.current?.click()}
            title="导入 Agent 安装器生成的设备 JSON"
          >
            <Upload className="h-4 w-4" /> {importing ? "导入中..." : "导入设备"}
          </Button>
          <Button
            size="sm"
            onClick={() => {
              setEditing(null);
              setOpen(true);
            }}
          >
            <Plus className="h-4 w-4" /> 添加设备
          </Button>
        </div>
      </div>

      {importMsg && (
        <div className="rounded-[var(--radius-card)] border border-border bg-bg-sub px-3 py-2 text-xs text-text-secondary">
          {importMsg}
        </div>
      )}

      <div className="overflow-hidden rounded-[var(--radius-card)] border border-border bg-bg-sub">
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead className="w-24">状态</TableHead>
              <TableHead>设备名称</TableHead>
              <TableHead>IP 地址</TableHead>
              <TableHead>主机名</TableHead>
              <TableHead>分组</TableHead>
              <TableHead>最后在线</TableHead>
              <TableHead className="w-32 text-right">操作</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {filtered.length === 0 ? (
              <TableRow>
                <TableCell colSpan={7} className="py-10 text-center text-text-muted">
                  没有设备
                </TableCell>
              </TableRow>
            ) : (
              filtered.map((d) => (
                <TableRow key={d.device_id}>
                  <TableCell><StatusBadge status={d.status} /></TableCell>
                  <TableCell className="font-medium text-text-primary">{d.device_name}</TableCell>
                  <TableCell className="font-mono text-xs text-text-secondary">{d.ip_address}</TableCell>
                  <TableCell className="text-text-secondary">{d.hostname}</TableCell>
                  <TableCell className="text-text-secondary">{groupName(d.group_id)}</TableCell>
                  <TableCell className="text-xs text-text-muted">{formatDateTime(d.last_seen)}</TableCell>
                  <TableCell>
                    <div className="flex items-center justify-end gap-1">
                      <Button
                        size="icon"
                        variant="ghost"
                        disabled={session.active || d.status !== "online"}
                        onClick={async () => {
                          const error = await openSession(d.device_id);
                          if (error) window.alert(error);
                        }}
                        title={
                          session.active && session.device_id === d.device_id
                            ? "该设备正在单机监控中"
                            : session.active
                              ? "已有单机监控窗口打开"
                              : d.status !== "online"
                                ? "设备离线"
                                : "单机监控"
                        }
                      >
                        <MonitorPlay className="h-4 w-4" />
                      </Button>
                      <Button size="icon" variant="ghost" onClick={() => { setEditing(d); setOpen(true); }} title="编辑">
                        <Pencil className="h-4 w-4" />
                      </Button>
                      <Button
                        size="icon"
                        variant="ghost"
                        onClick={() => {
                          if (window.confirm(`确认删除设备「${d.device_name}」？`)) void removeDevice(d.device_id);
                        }}
                        title="删除"
                      >
                        <Trash2 className="h-4 w-4 text-status-error" />
                      </Button>
                    </div>
                  </TableCell>
                </TableRow>
              ))
            )}
          </TableBody>
        </Table>
      </div>

      <DeviceFormDialog
        key={`${open}-${editing?.device_id ?? "new"}`}
        open={open}
        onOpenChange={setOpen}
        groups={groups}
        initial={editing}
        onSubmit={handleSubmit}
      />
    </div>
  );
}
