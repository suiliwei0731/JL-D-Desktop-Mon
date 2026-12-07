import { KeyRound, UserCheck, UserX } from "lucide-react";
import { Button } from "@/components/ui/Button";
import type { AdminAccount } from "@/types";

interface AccountTableProps {
  accounts: AdminAccount[];
  busyAccount: string | null;
  onReset: (username: string) => void;
  onSetEnabled: (username: string, enabled: boolean) => void;
}

export function AccountTable({
  accounts,
  busyAccount,
  onReset,
  onSetEnabled,
}: AccountTableProps) {
  if (accounts.length === 0) {
    return (
      <div className="rounded-lg border border-line bg-panel px-6 py-16 text-center text-sm text-secondary">
        暂无管理员账号
      </div>
    );
  }

  return (
    <div className="overflow-hidden rounded-lg border border-line bg-panel">
      <table className="w-full border-collapse text-left text-sm">
        <thead className="bg-raised text-xs text-secondary">
          <tr>
            <th className="px-5 py-3 font-medium">管理员账号</th>
            <th className="px-4 py-3 font-medium">在线状态</th>
            <th className="px-4 py-3 font-medium">账号状态</th>
            <th className="px-4 py-3 font-medium">初始改密</th>
            <th className="px-5 py-3 text-right font-medium">本机管理操作</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-line">
          {accounts.map((account) => {
            const busy = busyAccount === account.username;
            return (
              <tr key={account.username} className="hover:bg-raised/60">
                <td className="px-5 py-4 font-mono font-medium text-primary">
                  {account.username}
                </td>
                <td className="px-4 py-4">
                  <span className="inline-flex items-center gap-2 text-secondary">
                    <span
                      className={`h-2 w-2 rounded-full ${
                        account.online ? "bg-online" : "bg-offline"
                      }`}
                    />
                    {account.online ? "在线" : "离线"}
                  </span>
                </td>
                <td className="px-4 py-4">
                  <span className={account.enabled ? "text-online" : "text-error"}>
                    {account.enabled ? "已启用" : "已停用"}
                  </span>
                </td>
                <td className="px-4 py-4">
                  <span
                    className={
                      account.must_change_password ? "text-warning" : "text-secondary"
                    }
                  >
                    {account.must_change_password ? "等待改密" : "已完成"}
                  </span>
                </td>
                <td className="px-5 py-3">
                  <div className="flex justify-end gap-2">
                    <Button
                      className="h-8 px-2.5 text-xs"
                      disabled={busyAccount !== null}
                      onClick={() => onReset(account.username)}
                      title="生成一次性新密码并撤销该账号会话"
                    >
                      <KeyRound size={14} />
                      {busy ? "处理中" : "重置密码"}
                    </Button>
                    <Button
                      className="h-8 px-2.5 text-xs"
                      variant={account.enabled ? "danger" : "secondary"}
                      disabled={busyAccount !== null}
                      onClick={() => onSetEnabled(account.username, !account.enabled)}
                    >
                      {account.enabled ? <UserX size={14} /> : <UserCheck size={14} />}
                      {account.enabled ? "停用" : "启用"}
                    </Button>
                  </div>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
