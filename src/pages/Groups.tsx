import { useState } from "react";
import { Pencil, Plus, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";
import type { Group } from "@/types";

export function Groups() {
  const groups = useWorkbenchStore((s) => s.groups);
  const devices = useWorkbenchStore((s) => s.devices);
  const addGroup = useWorkbenchStore((s) => s.addGroup);
  const updateGroup = useWorkbenchStore((s) => s.updateGroup);
  const removeGroup = useWorkbenchStore((s) => s.removeGroup);

  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState<Group | null>(null);
  const [name, setName] = useState("");
  const [remark, setRemark] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const count = (id: number) => devices.filter((d) => d.group_id === id).length;

  const submit = async () => {
    if (!name.trim() || saving) return;
    setSaving(true);
    setError(null);
    try {
      if (editing) await updateGroup(editing.group_id, name.trim(), remark.trim());
      else await addGroup(name.trim(), remark.trim());
      setName("");
      setRemark("");
      setOpen(false);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : editing ? "更新分组失败" : "创建分组失败");
    } finally {
      setSaving(false);
    }
  };

  const openEditor = (group: Group | null) => {
    setEditing(group);
    setName(group?.name ?? "");
    setRemark(group?.remark ?? "");
    setError(null);
    setOpen(true);
  };

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <h2 className="text-sm font-medium text-text-secondary">分组列表 · 共 {groups.length} 个</h2>
        <Button size="sm" onClick={() => openEditor(null)}>
          <Plus className="h-4 w-4" /> 新建分组
        </Button>
      </div>

      <div className="grid grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-3">
        {groups.map((g) => (
          <div
            key={g.group_id}
            className="rounded-[var(--radius-card)] border border-border bg-bg-sub p-4"
          >
            <div className="flex items-start justify-between">
              <div>
                <div className="font-medium text-text-primary">{g.name}</div>
                <div className="mt-0.5 text-xs text-text-muted">{g.remark || "无备注"}</div>
              </div>
              <div className="flex gap-1">
                <Button size="icon" variant="ghost" onClick={() => openEditor(g)} title="编辑分组">
                  <Pencil className="h-4 w-4" />
                </Button>
                <Button
                  size="icon"
                  variant="ghost"
                  onClick={() => {
                    if (window.confirm(`删除分组「${g.name}」？组内设备将变为未分组。`))
                      void removeGroup(g.group_id);
                  }}
                  title="删除分组"
                >
                  <Trash2 className="h-4 w-4 text-status-error" />
                </Button>
              </div>
            </div>
            <div className="mt-3 text-xs text-text-secondary">
              设备数：<span className="font-medium text-text-primary">{count(g.group_id)}</span>
            </div>
          </div>
        ))}
      </div>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent>
          <DialogHeader><DialogTitle>{editing ? "编辑分组" : "新建分组"}</DialogTitle></DialogHeader>
          <div className="mt-4 space-y-3">
            <div className="space-y-1.5">
              <Label htmlFor="gname">分组名称</Label>
              <Input id="gname" value={name} onChange={(e) => setName(e.target.value)} autoFocus />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="gremark">备注</Label>
              <Input id="gremark" value={remark} onChange={(e) => setRemark(e.target.value)} />
            </div>
          </div>
          {error && <div role="alert" className="mt-3 text-xs text-status-error">{error}</div>}
          <DialogFooter>
            <Button variant="ghost" disabled={saving} onClick={() => setOpen(false)}>取消</Button>
            <Button onClick={submit} disabled={!name.trim() || saving}>{saving ? "保存中…" : editing ? "保存" : "创建"}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
