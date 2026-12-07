import { useState } from "react";
import { open as openFileDialog } from "@tauri-apps/plugin-dialog";
import { MonitorPlay, Pencil, Plus, Trash2, Upload } from "lucide-react";
import { DeviceFormDialog } from "@/components/device/DeviceFormDialog";
import { StatusBadge } from "@/components/device/StatusBadge";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { formatDateTime } from "@/lib/utils";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";
import type { Device, DeviceInput } from "@/types";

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
  const bigscreenDeviceId = useWorkbenchStore((s) => s.bigscreenDeviceId);
  const enterBigScreen = useWorkbenchStore((s) => s.enterBigScreen);
  const addDevice = useWorkbenchStore((s) => s.addDevice);
  const updateDevice = useWorkbenchStore((s) => s.updateDevice);
  const removeDevice = useWorkbenchStore((s) => s.removeDevice);
  const importAgent = useWorkbenchStore((s) => s.importAgent);

  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState<Device | null>(null);
  const [importing, setImporting] = useState(false);
  const [importMsg, setImportMsg] = useState<string | null>(null);

  const filtered = devices.filter((d) => match(d, search, filterGroupId));
  const groupName = (id: number | null) => groups.find((g) => g.group_id === id)?.name ?? "未分组";

  const handleSubmit = async (input: DeviceInput) => {
    if (editing) await updateDevice(editing.device_id, input);
    else await addDevice(input);
  };

  /** 文件选择只返回路径；JSON 读取、格式校验和权威导入均在 Rust/管理机完成。 */
  const handleImport = async () => {
    setImportMsg(null);
    const selected = await openFileDialog({
      multiple: false,
      directory: false,
      filters: [{ name: "Agent 设备信息", extensions: ["json"] }],
    });
    if (typeof selected !== "string") return;
    setImporting(true);
    try {
      const result = await importAgent(selected);
      setImportMsg(
        result.imported_count > 0
          ? `导入完成：新增 ${result.imported_count} 台，同步版本 ${result.server_version}。`
          : "没有新增设备：该 IP 或主机名已存在。",
      );
    } catch (error) {
      setImportMsg(error instanceof Error ? `导入失败：${error.message}` : "导入失败：无法读取设备信息。");
    } finally {
      setImporting(false);
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <h2 className="text-sm font-medium text-text-secondary">
          设备列表 · 共 {filtered.length} 台
        </h2>
        <div className="flex items-center gap-2">
          <Button
            size="sm"
            variant="secondary"
            disabled={importing}
            onClick={() => void handleImport()}
            title="选择 Agent 安装器生成的设备 JSON，由主进程校验后提交管理机"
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
                        disabled={(bigscreenDeviceId != null && bigscreenDeviceId !== d.device_id) || d.status !== "online"}
                        onClick={() => enterBigScreen(d.device_id)}
                        title={
                          bigscreenDeviceId === d.device_id
                            ? "该设备正在大屏查看中"
                            : bigscreenDeviceId != null
                              ? "已有大屏查看进行中"
                              : d.status !== "online"
                                ? "设备离线"
                                : "大屏查看"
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
