import { Activity, Network, Radio, Server, ShieldCheck } from "lucide-react";
import type { ManagerStatus } from "@/types";

function AddressRow({
  label,
  value,
  running,
  error,
}: {
  label: string;
  value: string;
  running: boolean;
  error: string | null;
}) {
  return (
    <div className="rounded-lg border border-line bg-canvas p-4">
      <div className="mb-3 flex items-center justify-between">
        <span className="text-sm font-medium text-primary">{label}</span>
        <span className="inline-flex items-center gap-2 text-xs text-secondary">
          <span
            className={`h-2 w-2 rounded-full ${running ? "bg-online" : "bg-error"}`}
          />
          {running ? "运行中" : "已停止"}
        </span>
      </div>
      <code className="block select-all font-mono text-sm text-secondary">
        {value || "地址尚未确定"}
      </code>
      {error && <p className="mt-3 text-sm leading-6 text-error">{error}</p>}
    </div>
  );
}

export function StatusPanel({ status }: { status: ManagerStatus }) {
  const running = status.tcp_running && status.udp_running;
  return (
    <div className="space-y-6">
      <section className="rounded-lg border border-line bg-panel p-6">
        <div className="flex items-start justify-between gap-6">
          <div>
            <div className="mb-2 flex items-center gap-3">
              <Activity className={running ? "text-online" : "text-error"} size={22} />
              <h2 className="text-xl font-semibold text-primary">
                {running ? "认证与发现服务运行正常" : "服务存在异常"}
              </h2>
            </div>
            <p className="text-sm leading-6 text-secondary">
              控制台通过 UDP 发现本机，再通过 TCP 完成登录、改密和心跳。
            </p>
          </div>
          <span
            className={`inline-flex items-center gap-2 rounded-full border px-3 py-1 text-xs ${
              running
                ? "border-online text-online"
                : "border-error text-error"
            }`}
          >
            <span className={`h-2 w-2 rounded-full ${running ? "bg-online" : "bg-error"}`} />
            {running ? "可提供局域网服务" : "不可完整提供服务"}
          </span>
        </div>
      </section>

      <section className="rounded-lg border border-line bg-panel p-5">
        <div className="mb-4 flex items-center gap-2">
          <ShieldCheck size={18} className="text-accent" />
          <h3 className="font-medium text-primary">固定管理机标识</h3>
        </div>
        <code className="block select-all rounded-md border border-line bg-canvas px-4 py-3 font-mono text-sm text-primary">
          {status.server_id}
        </code>
        <p className="mt-3 text-xs leading-5 text-secondary">
          此标识持久化保存，用于控制台区分不同管理机；重启不会改变。
        </p>
      </section>

      <section className="grid grid-cols-2 gap-4">
        <AddressRow
          label="TCP 认证服务"
          value={status.tcp_addr}
          running={status.tcp_running}
          error={status.tcp_error}
        />
        <AddressRow
          label="UDP 发现服务"
          value={status.udp_addr}
          running={status.udp_running}
          error={status.udp_error}
        />
      </section>

      <section className="grid grid-cols-3 gap-4">
        {[
          { icon: Server, title: "集中认证", text: "10 个预置管理员账号" },
          { icon: Network, title: "单端会话", text: "后登录自动替换旧端" },
          { icon: Radio, title: "自动发现", text: "回显 nonce 防止迟到响应" },
        ].map(({ icon: Icon, title, text }) => (
          <div key={title} className="rounded-lg border border-line bg-panel p-4">
            <Icon size={18} className="mb-3 text-secondary" />
            <p className="text-sm font-medium text-primary">{title}</p>
            <p className="mt-1 text-xs text-secondary">{text}</p>
          </div>
        ))}
      </section>
    </div>
  );
}
