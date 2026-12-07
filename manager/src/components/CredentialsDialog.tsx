import { AlertTriangle, X } from "lucide-react";
import { Button } from "@/components/ui/Button";
import type { InitialAdminAccount } from "@/types";

interface CredentialsDialogProps {
  title: string;
  description: string;
  accounts: InitialAdminAccount[];
  onClose: () => void;
}

export function CredentialsDialog({
  title,
  description,
  accounts,
  onClose,
}: CredentialsDialogProps) {
  if (accounts.length === 0) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-canvas/90 p-8">
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="credentials-title"
        className="max-h-full w-full max-w-3xl overflow-y-auto rounded-lg border border-warning bg-panel"
      >
        <div className="flex items-start justify-between border-b border-line p-6">
          <div className="flex gap-3">
            <AlertTriangle className="mt-0.5 shrink-0 text-warning" size={22} />
            <div>
              <h2 id="credentials-title" className="text-lg font-semibold text-primary">
                {title}
              </h2>
              <p className="mt-2 text-sm leading-6 text-secondary">{description}</p>
            </div>
          </div>
          <Button variant="ghost" className="h-8 w-8 px-0" onClick={onClose} aria-label="关闭">
            <X size={18} />
          </Button>
        </div>

        <div className="grid grid-cols-2 gap-3 p-6">
          {accounts.map((account) => (
            <div key={account.username} className="rounded-md border border-line bg-canvas p-4">
              <p className="mb-2 font-mono text-sm font-semibold text-primary">
                {account.username}
              </p>
              <code className="block select-all break-all font-mono text-base tracking-wide text-warning">
                {account.password}
              </code>
            </div>
          ))}
        </div>

        <div className="flex items-center justify-between gap-4 border-t border-line px-6 py-4">
          <p className="text-xs leading-5 text-secondary">
            密码不会写入日志或明文数据库。关闭后无法再次读取，请立即妥善保存。
          </p>
          <Button variant="primary" className="shrink-0" onClick={onClose}>
            我已妥善保存
          </Button>
        </div>
      </div>
    </div>
  );
}
