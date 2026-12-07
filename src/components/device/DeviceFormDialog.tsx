import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input, Textarea } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { Device, DeviceInput, Group } from "@/types";

interface Props {
  open: boolean;
  onOpenChange: (v: boolean) => void;
  groups: Group[];
  initial?: Device | null;
  onSubmit: (input: DeviceInput) => Promise<void>;
}

const empty: DeviceInput = { device_name: "", hostname: "", ip_address: "", group_id: null, remark: "" };

export function DeviceFormDialog({ open, onOpenChange, groups, initial, onSubmit }: Props) {
  // 父组件通过 key 变化强制重挂载，这里用惰性初始化保证每次打开表单都是最新 initial
  const [form, setForm] = useState<DeviceInput>(() =>
    initial
      ? {
          device_name: initial.device_name,
          hostname: initial.hostname,
          ip_address: initial.ip_address,
          group_id: initial.group_id,
          remark: initial.remark,
        }
      : empty,
  );

  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const valid = form.device_name.trim().length > 0 && form.ip_address.trim().length > 0;
  const set = (k: keyof DeviceInput, v: string | number | null) =>
    setForm((f) => ({ ...f, [k]: v }));

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{initial ? "编辑设备" : "添加设备"}</DialogTitle>
        </DialogHeader>
        <div className="mt-4 space-y-3">
          <div className="space-y-1.5">
            <Label htmlFor="name">设备名称</Label>
            <Input
              id="name"
              value={form.device_name}
              onChange={(e) => set("device_name", e.target.value)}
              placeholder="如：直播机-A01"
              autoFocus
            />
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div className="space-y-1.5">
              <Label htmlFor="ip">IP 地址</Label>
              <Input
                id="ip"
                value={form.ip_address}
                onChange={(e) => set("ip_address", e.target.value)}
                placeholder="192.168.10.11"
              />
            </div>
            <div className="space-y-1.5">
              <Label htmlFor="host">主机名</Label>
              <Input
                id="host"
                value={form.hostname}
                onChange={(e) => set("hostname", e.target.value)}
                placeholder="PC-A01"
              />
            </div>
          </div>
          <div className="space-y-1.5">
            <Label>所属分组</Label>
            <Select
              value={form.group_id === null ? "none" : String(form.group_id)}
              onValueChange={(v) => set("group_id", v === "none" ? null : Number(v))}
            >
              <SelectTrigger>
                <SelectValue placeholder="未分组" />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="none">未分组</SelectItem>
                {groups.map((g) => (
                  <SelectItem key={g.group_id} value={String(g.group_id)}>
                    {g.name}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="remark">备注</Label>
            <Textarea
              id="remark"
              value={form.remark}
              onChange={(e) => set("remark", e.target.value)}
              placeholder="可选"
            />
          </div>
        </div>
        {error && <div role="alert" className="mt-3 text-xs text-status-error">{error}</div>}
        <DialogFooter>
          <Button variant="ghost" disabled={saving} onClick={() => onOpenChange(false)}>
            取消
          </Button>
          <Button
            disabled={!valid || saving}
            onClick={() => {
              setSaving(true);
              setError(null);
              void onSubmit(form)
                .then(() => onOpenChange(false))
                .catch((reason: unknown) => {
                  setError(reason instanceof Error ? reason.message : "保存设备失败");
                })
                .finally(() => setSaving(false));
            }}
          >
            {saving ? "保存中…" : "保存"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
