import { useEffect, useState } from "react";
import {
  AlertCircle,
  CheckCircle2,
  CloudUpload,
  LayoutDashboard,
  MonitorCog,
  Moon,
  RefreshCw,
  ShieldCheck,
  Users,
  X,
} from "lucide-react";
import { AccountTable } from "@/components/AccountTable";
import { CredentialsDialog } from "@/components/CredentialsDialog";
import { CosPanel } from "@/components/CosPanel";
import { StatusPanel } from "@/components/StatusPanel";
import { SyncPanel } from "@/components/SyncPanel";
import { Button } from "@/components/ui/Button";
import { useManagerStore } from "@/stores/managerStore";

type Section = "overview" | "cos" | "accounts";

export default function App() {
  const [section, setSection] = useState<Section>("overview");
  const {
    status,
    accounts,
    sync,
    cosConfig,
    cosStatus,
    initialAccounts,
    credential,
    loading,
    busyAccount,
    error,
    notice,
    load,
    refresh,
    resetAccount,
    setAccountEnabled,
    dismissInitialAccounts,
    dismissCredential,
    clearMessages,
  } = useManagerStore();

  useEffect(() => {
    void load();
    const timer = window.setInterval(() => void refresh(), 5000);
    return () => window.clearInterval(timer);
  }, [load, refresh]);

  const serviceRunning = Boolean(status?.tcp_running && status.udp_running);
  const onlineCount = accounts.filter((account) => account.online).length;
  const enabledCount = accounts.filter((account) => account.enabled).length;

  return (
    <div className="flex min-h-screen bg-canvas text-primary">
      <aside className="fixed inset-y-0 left-0 flex w-52 flex-col border-r border-line bg-panel">
        <div className="flex h-20 items-center gap-3 border-b border-line px-5">
          <div className="flex h-10 w-10 items-center justify-center rounded-lg bg-accent">
            <MonitorCog size={23} />
          </div>
          <div>
            <p className="text-sm font-semibold">简流-Desktop Mon</p>
            <p className="mt-1 text-xs text-secondary">后台管理机</p>
          </div>
        </div>

        <nav className="flex-1 space-y-1 p-3">
          <button
            className={`flex h-11 w-full items-center gap-3 rounded-md px-3 text-sm ${
              section === "overview"
                ? "bg-raised text-primary"
                : "text-secondary hover:bg-raised hover:text-primary"
            }`}
            onClick={() => setSection("overview")}
          >
            <LayoutDashboard size={18} />
            运行概览
          </button>
          <button
            className={`flex h-11 w-full items-center gap-3 rounded-md px-3 text-sm ${
              section === "cos"
                ? "bg-raised text-primary"
                : "text-secondary hover:bg-raised hover:text-primary"
            }`}
            onClick={() => setSection("cos")}
          >
            <CloudUpload size={18} />
            COS 异步归档
            {cosStatus && cosStatus.pending > 0 && (
              <span className="ml-auto font-mono text-xs text-warning">{cosStatus.pending}</span>
            )}
          </button>
          <button
            className={`flex h-11 w-full items-center gap-3 rounded-md px-3 text-sm ${
              section === "accounts"
                ? "bg-raised text-primary"
                : "text-secondary hover:bg-raised hover:text-primary"
            }`}
            onClick={() => setSection("accounts")}
          >
            <Users size={18} />
            管理员账号
            <span className="ml-auto font-mono text-xs">{accounts.length}</span>
          </button>
        </nav>

        <div className="border-t border-line p-4">
          <div className="flex items-center gap-2 text-xs text-secondary">
            <span className={`h-2 w-2 rounded-full ${serviceRunning ? "bg-online" : "bg-error"}`} />
            {serviceRunning ? "局域网服务运行中" : "服务未完整运行"}
          </div>
          <p className="mt-3 text-xs leading-5 text-secondary">协议版本 1 · 心跳 5 秒</p>
        </div>
      </aside>

      <div className="ml-52 flex min-h-screen flex-1 flex-col">
        <header className="flex h-20 items-center justify-between border-b border-line bg-panel px-8">
          <div>
            <h1 className="text-lg font-semibold">
              {section === "overview" ? "运行概览" : section === "cos" ? "COS 异步归档" : "管理员账号"}
            </h1>
            <p className="mt-1 text-xs text-secondary">集中认证、权威设备数据与操作审计</p>
          </div>
          <Button onClick={() => void refresh()} disabled={loading}>
            <RefreshCw size={15} className={loading ? "animate-spin" : ""} />
            刷新状态
          </Button>
        </header>

        <main className="flex-1 p-8">
          {(error || notice) && (
            <div
              className={`mb-5 flex items-start gap-3 rounded-lg border px-4 py-3 text-sm ${
                error ? "border-error text-error" : "border-online text-online"
              }`}
            >
              {error ? <AlertCircle size={18} /> : <CheckCircle2 size={18} />}
              <span className="flex-1 leading-6">{error ?? notice}</span>
              <button onClick={clearMessages} aria-label="关闭消息" className="hover:text-primary">
                <X size={17} />
              </button>
            </div>
          )}

          {loading && !status ? (
            <div className="rounded-lg border border-line bg-panel py-20 text-center text-sm text-secondary">
              正在读取管理机状态…
            </div>
          ) : section === "cos" ? (
            cosConfig && cosStatus ? (
              <CosPanel config={cosConfig} status={cosStatus} onRefresh={refresh} />
            ) : (
              <div className="rounded-lg border border-line bg-panel py-20 text-center text-sm text-secondary">
                正在读取 COS 配置与归档状态…
              </div>
            )
          ) : section === "overview" ? (
            status ? (
              <div className="space-y-6">
                <StatusPanel status={status} />
                {sync && <SyncPanel overview={sync} />}
                <section className="rounded-lg border border-line bg-panel p-5">
                  <div className="flex items-start gap-3">
                    <Moon size={19} className="mt-0.5 shrink-0 text-warning" />
                    <div>
                      <h3 className="text-sm font-medium text-primary">桌面程序运行说明</h3>
                      <p className="mt-2 text-sm leading-6 text-secondary">
                        本程序由人员登录 Windows 后打开，不是 Windows 服务。息屏时服务可继续运行；电脑休眠、当前用户注销或关机会停止认证与发现服务，控制台将按会话超时机制退出监控。
                      </p>
                    </div>
                  </div>
                </section>
              </div>
            ) : (
              <div className="rounded-lg border border-error bg-panel p-8 text-center">
                <AlertCircle className="mx-auto mb-3 text-error" />
                <p className="text-sm text-secondary">无法读取服务状态，请重试。</p>
                <Button className="mt-4" onClick={() => void load()}>重新加载</Button>
              </div>
            )
          ) : (
            <div className="space-y-5">
              <section className="grid grid-cols-3 gap-4">
                <div className="rounded-lg border border-line bg-panel p-4">
                  <p className="text-xs text-secondary">预置账号</p>
                  <p className="mt-2 font-mono text-2xl tabular-nums">{accounts.length}</p>
                </div>
                <div className="rounded-lg border border-line bg-panel p-4">
                  <p className="text-xs text-secondary">当前在线</p>
                  <p className="mt-2 font-mono text-2xl tabular-nums text-online">{onlineCount}</p>
                </div>
                <div className="rounded-lg border border-line bg-panel p-4">
                  <p className="text-xs text-secondary">已启用</p>
                  <p className="mt-2 font-mono text-2xl tabular-nums">{enabledCount}</p>
                </div>
              </section>
              <div className="flex items-center gap-2 rounded-lg border border-line bg-panel px-4 py-3 text-xs leading-5 text-secondary">
                <ShieldCheck size={17} className="shrink-0 text-accent" />
                重置密码或停用账号会立即撤销目标会话；重置后的新密码仅本次显示。远程管理禁止操作当前账号自己。
              </div>
              <AccountTable
                accounts={accounts}
                busyAccount={busyAccount}
                onReset={(username) => void resetAccount(username)}
                onSetEnabled={(username, enabled) => void setAccountEnabled(username, enabled)}
              />
            </div>
          )}
        </main>
      </div>

      <CredentialsDialog
        title="首次初始化：请保存全部初始密码"
        description="这些密码仅在此刻显示一次。各管理员首次登录后必须修改密码，修改成功才会获得正式会话。"
        accounts={initialAccounts}
        onClose={dismissInitialAccounts}
      />
      <CredentialsDialog
        title="账号密码已重置"
        description="请将以下一次性新密码安全交给对应管理员。旧密码已失效，原会话已撤销，下次登录必须改密。"
        accounts={credential ? [credential] : []}
        onClose={dismissCredential}
      />
    </div>
  );
}
