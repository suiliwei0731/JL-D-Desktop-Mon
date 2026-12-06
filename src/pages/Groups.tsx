import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";

export function Groups() {
  const groups = useWorkbenchStore((s) => s.groups);
  const devices = useWorkbenchStore((s) => s.devices);
  const addGroup = useWorkbenchStore((s) => s.addGroup);
  const removeGroup = useWorkbenchStore((s) => s.removeGroup);

  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [remark, setRemark] = useState("");

  const count = (id: number) => devices.filter((d) => d.group_id === id).length;

  const submit = async () => {
    if (!name.trim()) return;
    await addGroup(name.trim(), remark.trim());
    setName("");
    setRemark("");
    setOpen(false);
  };

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <h2 className="text-sm font-medium text-text-secondary">分组列表 · 共 {groups.length} 个</h2>
        <Button size="sm" onClick={() => setOpen(true)}>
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
            <div className="mt-3 text-xs text-text-secondary">
              设备数：<span className="font-medium text-text-primary">{count(g.group_id)}</span>
            </div>
          </div>
        ))}
      </div>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent>
          <DialogHeader><DialogTitle>新建分组</DialogTitle></DialogHeader>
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
          <DialogFooter>
            <Button variant="ghost" onClick={() => setOpen(false)}>取消</Button>
            <Button onClick={submit} disabled={!name.trim()}>创建</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
