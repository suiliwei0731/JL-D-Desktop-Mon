import { useCallback, useEffect, useState } from "react";
import { KeyRound, RefreshCw, UserCheck, UserX } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import * as svc from "@/services/authService";
import { useAuthStore } from "@/stores/useAuthStore";
import type { AdminAccount, InitialAdminAccount } from "@/types";

export function Accounts() {
  const session = useAuthStore((s) => s.session);
  const [accounts, setAccounts] = useState<AdminAccount[]>([]);
  const [loading, setLoading] = useState(true);
  const [busyTarget, setBusyTarget] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [credential, setCredential] = useState<InitialAdminAccount | null>(null);

  const load = useCallback(async () => {
    const result = await svc.listAdminAccounts();
    if (result.ok && result.data) {
      setAccounts(result.data);
      setError(null);
    } else {
      setError(result.error?.message ?? "读取管理员账号失败");
    }
    setLoading(false);
  }, []);

  useEffect(() => {
    let cancelled = false;
    void svc.listAdminAccounts().then((result) => {
      if (cancelled) return;
      if (result.ok && result.data) {
        setAccounts(result.data);
        setError(null);
      } else {
        setError(result.error?.message ?? "读取管理员账号失败");
      }
      setLoading(false);
    });
    return () => {
      cancelled = true;
    };
  }, []);

  const resetPassword = async (username: string) => {
    if (!window.confirm(`确认重置 ${username} 的密码？该账号当前会话将立即失效。`)) return;
    setBusyTarget(`reset:${username}`);
    setError(null);
    const result = await svc.resetAdminPassword(username);
    if (result.ok && result.data) {
      setCredential(result.data);
      await load();
    } else {
      setError(result.error?.message ?? "重置密码失败");
    }
    setBusyTarget(null);
  };

  const toggleEnabled = async (account: AdminAccount) => {
    const enabled = !account.enabled;
    if (!enabled && !window.confirm(`确认停用 ${account.username}？该账号当前会话将立即失效。`)) return;
    setBusyTarget(`toggle:${account.username}`);
    setError(null);
    const result = await svc.setAdminAccountEnabled(account.username, enabled);
    const updated = result.data;
    if (result.ok && updated) {
      setAccounts((items) => items.map((item) => item.username === account.username ? updated : item));
    } else {
      setError(result.error?.message ?? "更新账号状态失败");
    }
    setBusyTarget(null);
  };

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <h2 className="text-sm font-medium text-text-secondary">
          管理员账号 · 当前登录 {session?.username}
        </h2>
        <Button size="sm" variant="secondary" disabled={loading} onClick={() => { setLoading(true); void load(); }}>
          <RefreshCw className="h-4 w-4" />刷新
        </Button>
      </div>

      <div className="rounded-[var(--radius-card)] border border-border bg-bg-sub px-3 py-2 text-xs text-text-muted">
        同一账号仅允许一台控制台在线，后登录会挤掉旧端。不能重置或停用当前登录账号。
      </div>

      {credential && (
        <div className="rounded-[var(--radius-card)] border border-status-warning/40 bg-status-warning/10 p-4">
          <div className="flex items-center gap-2 text-sm font-medium text-status-warning">
            <KeyRound className="h-4 w-4" />新初始密码仅显示这一次
          </div>
          <div className="mt-3 flex items-center gap-4 text-sm">
            <span className="text-text-secondary">账号：<strong className="text-text-primary">{credential.username}</strong></span>
            <span className="text-text-secondary">密码：<code className="rounded bg-bg-elevated px-2 py-1 font-mono text-text-primary">{credential.password}</code></span>
          </div>
          <div className="mt-2 text-xs text-text-muted">请立即安全交付给使用人；该账号下次登录必须修改密码。</div>
          <Button className="mt-3" size="sm" variant="ghost" onClick={() => setCredential(null)}>我已妥善保存</Button>
        </div>
      )}

      {error && <div role="alert" className="rounded-[var(--radius-card)] border border-status-error/40 bg-status-error/10 px-3 py-2 text-sm text-status-error">{error}</div>}

      <div className="overflow-hidden rounded-[var(--radius-card)] border border-border bg-bg-sub">
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>账号</TableHead>
              <TableHead>状态</TableHead>
              <TableHead>在线状态</TableHead>
              <TableHead>密码状态</TableHead>
              <TableHead className="w-64 text-right">操作</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {loading && accounts.length === 0 ? (
              <TableRow><TableCell colSpan={5} className="py-10 text-center text-text-muted">正在读取账号…</TableCell></TableRow>
            ) : accounts.length === 0 ? (
              <TableRow><TableCell colSpan={5} className="py-10 text-center text-text-muted">暂无账号</TableCell></TableRow>
            ) : accounts.map((account) => {
              const isSelf = account.username === session?.username;
              const busy = busyTarget?.endsWith(`:${account.username}`) ?? false;
              return (
                <TableRow key={account.username}>
                  <TableCell className="font-medium text-text-primary">
                    {account.username}{isSelf && <span className="ml-2 text-xs text-text-muted">（当前）</span>}
                  </TableCell>
                  <TableCell>
                    <Badge className={account.enabled ? "border-status-online/30 bg-status-online/10 text-status-online" : "border-status-offline/30 bg-status-offline/10 text-status-offline"}>
                      {account.enabled ? "已启用" : "已停用"}
                    </Badge>
                  </TableCell>
                  <TableCell className="text-text-secondary">{account.online ? "在线" : "离线"}</TableCell>
                  <TableCell className="text-text-secondary">{account.must_change_password ? "下次登录须改密" : "已修改"}</TableCell>
                  <TableCell>
                    <div className="flex justify-end gap-2">
                      <Button
                        size="sm"
                        variant="outline"
                        disabled={isSelf || busy}
                        title={isSelf ? "不能重置当前登录账号" : "重置为随机初始密码"}
                        onClick={() => void resetPassword(account.username)}
                      >
                        <KeyRound className="h-3.5 w-3.5" />重置密码
                      </Button>
                      <Button
                        size="sm"
                        variant={account.enabled ? "destructive" : "secondary"}
                        disabled={isSelf || busy}
                        title={isSelf ? "不能停用当前登录账号" : account.enabled ? "停用账号" : "启用账号"}
                        onClick={() => void toggleEnabled(account)}
                      >
                        {account.enabled ? <UserX className="h-3.5 w-3.5" /> : <UserCheck className="h-3.5 w-3.5" />}
                        {account.enabled ? "停用" : "启用"}
                      </Button>
                    </div>
                  </TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      </div>
    </div>
  );
}
