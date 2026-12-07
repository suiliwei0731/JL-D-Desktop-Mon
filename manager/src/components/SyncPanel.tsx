import { FolderTree, GitCommit, History, Monitor } from "lucide-react";
import type { OperationRecord, SyncOverview } from "@/types";

const operationNames: Record<string, string> = {
  device_create: "新增设备",
  device_update: "修改设备",
  device_delete: "删除设备",
  device_move: "移动设备",
  group_create: "新增分组",
  group_update: "修改分组",
  group_delete: "删除分组",
  agent_import: "Agent 批量导入",
};

function changeSummary(operation: OperationRecord): string {
  const { changes } = operation;
  const summary = [
    changes.upsert_devices.length > 0 ? `设备更新 ${changes.upsert_devices.length}` : "",
    changes.upsert_groups.length > 0 ? `分组更新 ${changes.upsert_groups.length}` : "",
    changes.delete_device_ids.length > 0 ? `删除设备 ${changes.delete_device_ids.length}` : "",
    changes.delete_group_ids.length > 0 ? `删除分组 ${changes.delete_group_ids.length}` : "",
  ].filter(Boolean);
  return summary.join(" · ") || "无记录变更";
}

function formatTime(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString("zh-CN", { hour12: false });
}

export function SyncPanel({ overview }: { overview: SyncOverview }) {
  return (
    <section className="space-y-4">
      <div className="grid grid-cols-3 gap-4">
        <div className="rounded-lg border border-line bg-panel p-4">
          <div className="flex items-center justify-between text-secondary">
            <span className="text-xs">全局 server_version</span>
            <GitCommit size={17} />
          </div>
          <p className="mt-2 font-mono text-2xl tabular-nums text-primary">
            {overview.server_version}
          </p>
        </div>
        <div className="rounded-lg border border-line bg-panel p-4">
          <div className="flex items-center justify-between text-secondary">
            <span className="text-xs">权威设备</span>
            <Monitor size={17} />
          </div>
          <p className="mt-2 font-mono text-2xl tabular-nums text-primary">
            {overview.device_count}
          </p>
        </div>
        <div className="rounded-lg border border-line bg-panel p-4">
          <div className="flex items-center justify-between text-secondary">
            <span className="text-xs">设备分组</span>
            <FolderTree size={17} />
          </div>
          <p className="mt-2 font-mono text-2xl tabular-nums text-primary">
            {overview.group_count}
          </p>
        </div>
      </div>

      <div className="overflow-hidden rounded-lg border border-line bg-panel">
        <div className="flex items-center gap-2 border-b border-line px-5 py-4">
          <History size={18} className="text-accent" />
          <div>
            <h3 className="text-sm font-medium text-primary">最近操作审计</h3>
            <p className="mt-1 text-xs text-secondary">按全局版本倒序展示最近 20 条业务写入</p>
          </div>
        </div>
        {overview.recent_operations.length === 0 ? (
          <div className="px-5 py-10 text-center text-sm text-secondary">
            暂无业务写入，读取与心跳不会产生版本
          </div>
        ) : (
          <table className="w-full text-left text-xs">
            <thead className="bg-raised text-secondary">
              <tr>
                <th className="px-4 py-3 font-medium">版本</th>
                <th className="px-4 py-3 font-medium">操作</th>
                <th className="px-4 py-3 font-medium">实体</th>
                <th className="px-4 py-3 font-medium">操作账号 / 控制台</th>
                <th className="px-4 py-3 font-medium">同步变更</th>
                <th className="px-4 py-3 font-medium">时间</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-line">
              {overview.recent_operations.map((operation) => (
                <tr key={operation.operation_id} className="hover:bg-raised/60">
                  <td className="px-4 py-3 font-mono text-primary">v{operation.server_version}</td>
                  <td className="px-4 py-3 text-primary">
                    {operationNames[operation.operation_type] ?? operation.operation_type}
                  </td>
                  <td className="max-w-36 truncate px-4 py-3 font-mono text-secondary" title={operation.entity_id}>
                    {operation.entity_id}
                  </td>
                  <td className="px-4 py-3 text-secondary">
                    <span className="text-primary">{operation.actor_username}</span>
                    <span className="mx-1">/</span>
                    {operation.console_id}
                  </td>
                  <td className="px-4 py-3 text-secondary">{changeSummary(operation)}</td>
                  <td className="whitespace-nowrap px-4 py-3 text-secondary">
                    {formatTime(operation.created_at)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>
    </section>
  );
}
