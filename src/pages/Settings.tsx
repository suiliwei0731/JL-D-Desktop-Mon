import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input, Textarea } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { authKeyStatus, clearAuthKey, setAuthKey } from "@/services/deviceService";
import { useWorkbenchStore } from "@/stores/useWorkbenchStore";

export function Settings() {
  const settings = useWorkbenchStore((s) => s.settings);
  const veyon = useWorkbenchStore((s) => s.veyon);
  const updateSettings = useWorkbenchStore((s) => s.updateSettings);
  const detectVeyon = useWorkbenchStore((s) => s.detectVeyon);

  const [keyName, setKeyName] = useState("teacher");
  const [pem, setPem] = useState("");
  const [configured, setConfigured] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void authKeyStatus().then(setConfigured);
  }, []);

  const saveKey = async () => {
    setBusy(true);
    const r = await setAuthKey(keyName.trim(), pem);
    setBusy(false);
    if (r.ok) {
      setConfigured(true);
      setPem("");
    } else {
      window.alert(r.error?.message ?? "保存失败");
    }
  };

  const clearKey = async () => {
    if (!window.confirm("确认清除已保存的 AuthKeys 私钥？")) return;
    const r = await clearAuthKey();
    if (r.ok) setConfigured(false);
  };

  const num = (v: string, fallback: number): number => {
    const n = parseInt(v, 10);
    return Number.isNaN(n) ? fallback : n;
  };

  return (
    <div className="mx-auto max-w-3xl space-y-5">
      <Card>
        <CardHeader>
          <CardTitle>Veyon 环境</CardTitle>
          <CardDescription>检测本机 Veyon 安装与 WebAPI 服务状态（由主进程执行）</CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="space-y-1.5">
            <Label htmlFor="vpath">Veyon 安装路径（可选）</Label>
            <Input
              id="vpath"
              value={settings.veyon_path}
              onChange={(e) => updateSettings({ veyon_path: e.target.value })}
              placeholder="留空则自动检测，如 C:\Program Files\Veyon"
            />
          </div>
          <dl className="grid grid-cols-2 gap-3 text-sm">
            <Row k="Veyon 已安装" v={veyon.installed ? "是" : "否"} />
            <Row k="CLI 可用" v={veyon.cli_available ? "是" : "否"} />
            <Row k="服务运行中" v={veyon.service_running === null ? "未知" : veyon.service_running ? "是" : "否"} />
            <Row k="WebAPI 插件" v={veyon.plugin_installed === null ? "未知" : veyon.plugin_installed ? "已启用" : "未启用"} />
            <Row k="WebAPI 端口" v={veyon.webapi_port?.toString() ?? "未知"} />
            <Row k="安装路径" v={veyon.install_path ?? "未知"} />
          </dl>
          <Button size="sm" variant="secondary" onClick={() => detectVeyon()}>
            <RefreshCw className="h-4 w-4" /> 重新检测
          </Button>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>AuthKeys 私钥</CardTitle>
          <CardDescription>
            用于 Veyon WebAPI 认证；私钥经 Windows DPAPI 加密存储，仅主进程可读，不下发渲染层
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-3">
          <div className="flex items-center gap-3 text-xs">
            <span
              className={
                "rounded-full px-2 py-0.5 " +
                (configured
                  ? "bg-status-online/10 text-status-online"
                  : "bg-bg-elevated text-text-muted")
              }
            >
              {configured ? "已配置" : "未配置"}
            </span>
            {configured && (
              <Button size="sm" variant="ghost" onClick={() => void clearKey()}>
                清除
              </Button>
            )}
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="keyname">密钥名称</Label>
            <Input
              id="keyname"
              value={keyName}
              onChange={(e) => setKeyName(e.target.value)}
              placeholder="teacher"
            />
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="pem">私钥（PEM）</Label>
            <Textarea
              id="pem"
              value={pem}
              onChange={(e) => setPem(e.target.value)}
              rows={4}
              placeholder={"-----BEGIN PRIVATE KEY-----\n...\n-----END PRIVATE KEY-----"}
            />
          </div>
          <Button
            size="sm"
            onClick={() => void saveKey()}
            disabled={busy || !pem.trim() || !keyName.trim()}
          >
            {busy ? "保存中…" : "保存私钥"}
          </Button>
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>轮询与画面</CardTitle>
          <CardDescription>当前页画面的刷新频率与清晰度；其他页只做低频状态查询</CardDescription>
        </CardHeader>
        <CardContent className="grid grid-cols-3 gap-4">
          <div className="space-y-1.5">
            <Label htmlFor="interval">画面刷新（秒）</Label>
            <Input
              id="interval"
              type="number"
              min={1}
              value={settings.refresh_interval}
              onChange={(e) => updateSettings({ refresh_interval: Math.max(1, num(e.target.value, 3)) })}
            />
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="quality">画面质量（1-100）</Label>
            <Input
              id="quality"
              type="number"
              min={1}
              max={100}
              value={settings.frame_quality}
              onChange={(e) => updateSettings({ frame_quality: Math.min(100, Math.max(1, num(e.target.value, 60))) })}
            />
          </div>
          <div className="space-y-1.5">
            <Label htmlFor="width">画面宽度（px）</Label>
            <Input
              id="width"
              type="number"
              min={160}
              step={10}
              value={settings.frame_width}
              onChange={(e) => updateSettings({ frame_width: Math.max(160, num(e.target.value, 480)) })}
            />
          </div>
        </CardContent>
      </Card>
    </div>
  );
}

function Row({ k, v }: { k: string; v: string }) {
  return (
    <div className="flex items-center justify-between border-b border-border py-1.5">
      <dt className="text-text-muted">{k}</dt>
      <dd className="font-medium text-text-primary">{v}</dd>
    </div>
  );
}
