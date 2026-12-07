import { useCallback, useEffect, useState } from "react";
import { KeyRound, RefreshCw, Server, ShieldCheck } from "lucide-react";
import appIcon from "@/assets/app-icon.png";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import * as svc from "@/services/authService";
import { useAuthStore } from "@/stores/useAuthStore";
import type { AuthClientConfig, ManagerInfo } from "@/types";

const DEFAULT_PORT = 47650;
type DiscoveryStatus = "discovering" | "connected" | "failed";

function maskServerId(serverId: string): string {
  return serverId.length > 12 ? `${serverId.slice(0, 8)}…${serverId.slice(-4)}` : serverId;
}

export function Login() {
  const busy = useAuthStore((s) => s.busy);
  const notice = useAuthStore((s) => s.notice);
  const login = useAuthStore((s) => s.login);
  const changeInitialPassword = useAuthStore((s) => s.changeInitialPassword);

  const [mode, setMode] = useState<"login" | "change">("login");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [localError, setLocalError] = useState<string | null>(null);
  const [clientConfig, setClientConfig] = useState<AuthClientConfig | null>(null);
  const [serverAddr, setServerAddr] = useState("");
  const [configBusy, setConfigBusy] = useState(false);
  const [discoveryStatus, setDiscoveryStatus] = useState<DiscoveryStatus>("discovering");
  const [discoveryError, setDiscoveryError] = useState<string | null>(null);
  const [managerInfo, setManagerInfo] = useState<ManagerInfo | null>(null);

  const discover = useCallback(async () => {
    setDiscoveryStatus("discovering");
    setDiscoveryError(null);
    setManagerInfo(null);
    const result = await svc.discoverManager();
    if (result.ok && result.data) {
      setManagerInfo(result.data);
      setDiscoveryStatus("connected");
    } else {
      setDiscoveryStatus("failed");
      setDiscoveryError(result.error?.message ?? "发现固定管理机失败");
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    void svc.getAuthClientConfig().then((result) => {
      if (cancelled) return;
      if (result.ok && result.data) {
        setClientConfig(result.data);
        setServerAddr(result.data.server_addr ?? "");
      } else {
        setLocalError(result.error?.message ?? "读取管理机配置失败");
      }
    });
    const timer = window.setTimeout(() => void discover(), 0);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [discover]);

  const submitLogin = async (event: React.FormEvent) => {
    event.preventDefault();
    setLocalError(null);
    if (!username.trim() || !password) return;
    const result = await login({ username: username.trim(), password });
    if (result?.password_change_required) setMode("change");
  };

  const submitPasswordChange = async (event: React.FormEvent) => {
    event.preventDefault();
    setLocalError(null);
    if (newPassword.length < 8 || newPassword.length > 128) {
      setLocalError("新密码须为 8–128 个字符");
      return;
    }
    if (newPassword === password) {
      setLocalError("新密码不能与初始密码相同");
      return;
    }
    if (newPassword !== confirmPassword) {
      setLocalError("两次输入的新密码不一致");
      return;
    }
    const changed = await changeInitialPassword({
      username: username.trim(),
      old_password: password,
      new_password: newPassword,
    });
    if (changed) {
      setPassword("");
      setNewPassword("");
      setConfirmPassword("");
    }
  };

  const saveManualAddress = async (event: React.FormEvent) => {
    event.preventDefault();
    const address = serverAddr.trim();
    if (!address) {
      setLocalError("请输入管理机 IP 和端口");
      return;
    }
    if (!clientConfig) {
      setLocalError("管理机配置尚未读取，无法保存手动地址");
      return;
    }
    setConfigBusy(true);
    setLocalError(null);
    const result = await svc.setAuthClientConfig({
      server_id: clientConfig.server_id,
      server_addr: address,
    });
    setConfigBusy(false);
    if (!result.ok) {
      setLocalError(result.error?.message ?? "保存管理机地址失败");
      return;
    }
    const savedConfig = result.data ?? { server_id: clientConfig.server_id, server_addr: address };
    setClientConfig(savedConfig);
    setServerAddr(savedConfig.server_addr ?? address);
    await discover();
  };

  const error = localError ?? notice;
  const discoveryDisabled = discoveryStatus === "discovering" || configBusy || busy || mode === "change";
  const discoveryText = discoveryStatus === "discovering"
    ? "正在发现固定管理机…"
    : discoveryStatus === "connected"
      ? "已连接固定管理机"
      : "发现失败";
  const discoveryColor = discoveryStatus === "connected"
    ? "bg-status-online"
    : discoveryStatus === "discovering"
      ? "bg-status-warning"
      : "bg-status-error";

  return (
    <div className="min-h-screen overflow-auto bg-bg-base px-8 py-10 text-text-primary">
      <div className="mx-auto max-w-5xl">
        <div className="mb-8 flex items-center justify-center gap-3">
          <img src={appIcon} alt="" className="h-10 w-10 rounded-[var(--radius-control)]" />
          <div>
            <h1 className="text-lg font-semibold">简流-Desktop Mon</h1>
            <p className="text-xs text-text-muted">局域网 PC 监控工作台 · 管理员身份认证</p>
          </div>
        </div>

        <div className="grid items-start gap-5 lg:grid-cols-[1fr_1fr]">
          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2">
                {mode === "login" ? <ShieldCheck className="h-5 w-5" /> : <KeyRound className="h-5 w-5" />}
                {mode === "login" ? "管理员登录" : "首次登录修改密码"}
              </CardTitle>
              <CardDescription>
                {mode === "login" ? "登录后才能访问设备、画面、推流和系统设置" : `为 ${username} 设置新的管理员密码`}
              </CardDescription>
            </CardHeader>
            <CardContent>
              <form className="space-y-4" onSubmit={mode === "login" ? submitLogin : submitPasswordChange}>
                <div className="space-y-1.5">
                  <Label htmlFor="username">管理员账号</Label>
                  <Input
                    id="username"
                    value={username}
                    disabled={mode === "change" || busy}
                    onChange={(e) => setUsername(e.target.value)}
                    placeholder="admin01"
                    autoComplete="username"
                    autoFocus
                    required
                  />
                </div>
                <div className="space-y-1.5">
                  <Label htmlFor="password">{mode === "login" ? "密码" : "初始密码"}</Label>
                  <Input
                    id="password"
                    type="password"
                    value={password}
                    disabled={mode === "change" || busy}
                    onChange={(e) => setPassword(e.target.value)}
                    autoComplete="current-password"
                    required
                  />
                </div>
                {mode === "change" && (
                  <>
                    <div className="space-y-1.5">
                      <Label htmlFor="newPassword">新密码</Label>
                      <Input
                        id="newPassword"
                        type="password"
                        value={newPassword}
                        disabled={busy}
                        onChange={(e) => setNewPassword(e.target.value)}
                        autoComplete="new-password"
                        autoFocus
                        required
                      />
                    </div>
                    <div className="space-y-1.5">
                      <Label htmlFor="confirmPassword">确认新密码</Label>
                      <Input
                        id="confirmPassword"
                        type="password"
                        value={confirmPassword}
                        disabled={busy}
                        onChange={(e) => setConfirmPassword(e.target.value)}
                        autoComplete="new-password"
                        required
                      />
                    </div>
                  </>
                )}
                {error && <div role="alert" className="rounded-[var(--radius-control)] border border-status-error/40 bg-status-error/10 px-3 py-2 text-xs text-status-error">{error}</div>}
                <Button className="w-full" disabled={busy || !username.trim() || !password}>
                  {busy ? "正在验证…" : mode === "login" ? "登录" : "修改密码并登录"}
                </Button>
                {mode === "change" && (
                  <Button type="button" variant="ghost" className="w-full" disabled={busy} onClick={() => { setMode("login"); setNewPassword(""); setConfirmPassword(""); }}>
                    返回登录
                  </Button>
                )}
              </form>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle className="flex items-center gap-2"><Server className="h-5 w-5" />固定管理机</CardTitle>
              <CardDescription>通过局域网广播定位唯一的固定管理机</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <div className="flex items-center justify-between gap-3">
                <div className="flex items-center gap-2 text-xs">
                  <span className={`h-2 w-2 rounded-full ${discoveryColor}`} />
                  <span className="text-text-secondary">{discoveryText}</span>
                </div>
                <Button type="button" size="sm" variant="outline" disabled={discoveryDisabled} onClick={() => void discover()}>
                  <RefreshCw className={`h-3.5 w-3.5 ${discoveryStatus === "discovering" ? "animate-spin" : ""}`} />
                  重新发现
                </Button>
              </div>

              {managerInfo && (
                <div className="space-y-2 rounded-[var(--radius-control)] border border-border bg-bg-elevated px-3 py-2 text-xs">
                  <div className="flex items-center justify-between gap-3">
                    <span className="text-text-muted">管理机标识</span>
                    <code className="font-mono text-text-primary">{maskServerId(managerInfo.server_id)}</code>
                  </div>
                  <div className="flex items-center justify-between gap-3">
                    <span className="text-text-muted">TCP 地址</span>
                    <code className="font-mono text-text-primary">{managerInfo.tcp_addr}</code>
                  </div>
                </div>
              )}

              {discoveryError && (
                <div role="alert" className="rounded-[var(--radius-control)] border border-status-error/40 bg-status-error/10 px-3 py-2 text-xs text-status-error">
                  {discoveryError}
                </div>
              )}

              <form className="space-y-3 border-t border-border pt-4" onSubmit={saveManualAddress}>
                <div className="space-y-1.5">
                  <Label htmlFor="serverAddr">手动地址（故障诊断）</Label>
                  <Input
                    id="serverAddr"
                    value={serverAddr}
                    disabled={discoveryDisabled}
                    onChange={(e) => setServerAddr(e.target.value)}
                    placeholder={`192.168.1.10:${DEFAULT_PORT}`}
                  />
                  <p className="text-xs text-text-muted">仅在自动发现异常时使用；保存会保留已确认的管理机标识。</p>
                </div>
                <Button type="submit" variant="secondary" className="w-full" disabled={discoveryDisabled || !clientConfig}>
                  {configBusy ? "正在保存…" : "保存并重新发现"}
                </Button>
              </form>
            </CardContent>
          </Card>
        </div>
      </div>
    </div>
  );
}
