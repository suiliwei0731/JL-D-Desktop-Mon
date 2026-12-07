import { useEffect, useState } from "react";
import {
  Archive,
  CheckCircle2,
  Cloud,
  CloudUpload,
  DatabaseBackup,
  LoaderCircle,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { Button } from "@/components/ui/Button";
import { managerApi } from "@/services/manager";
import type {
  CosArchiveStatus,
  CosConfigInput,
  CosConfigView,
  CosSnapshotInfo,
  IpcResponse,
} from "@/types";

interface CosPanelProps {
  config: CosConfigView;
  status: CosArchiveStatus;
  onRefresh: () => Promise<void>;
}

function dataOf<T>(response: IpcResponse<T>): T {
  if (!response.ok || response.data === null) {
    throw new Error(response.error?.message ?? "管理机未返回有效数据");
  }
  return response.data;
}

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : "COS IPC 调用失败";
}

function formOf(config: CosConfigView): CosConfigInput {
  return {
    bucket: config.bucket,
    region: config.region,
    endpoint: config.endpoint,
    object_prefix: config.object_prefix,
    secret_id: "",
    secret_key: "",
  };
}

function formatTime(value: string | null): string {
  if (!value) return "暂无";
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString("zh-CN", { hour12: false });
}

function Field({
  label,
  value,
  onChange,
  type = "text",
  placeholder,
  disabled = false,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  type?: "text" | "password";
  placeholder?: string;
  disabled?: boolean;
}) {
  return (
    <label className="block">
      <span className="mb-2 block text-xs text-secondary">{label}</span>
      <input
        type={type}
        value={value}
        disabled={disabled}
        placeholder={placeholder}
        autoComplete="off"
        spellCheck={false}
        onChange={(event) => onChange(event.target.value)}
        className="h-10 w-full rounded-md border border-line bg-canvas px-3 font-mono text-sm text-primary outline-none placeholder:text-secondary/60 focus:border-accent disabled:opacity-50"
      />
    </label>
  );
}

export function CosPanel({ config, status, onRefresh }: CosPanelProps) {
  const [form, setForm] = useState<CosConfigInput>(() => formOf(config));
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [snapshots, setSnapshots] = useState<CosSnapshotInfo[]>([]);
  const [snapshotsLoaded, setSnapshotsLoaded] = useState(false);
  const [initializeEmpty, setInitializeEmpty] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<string | null>(null);

  useEffect(() => {
    setForm((current) => ({
      ...current,
      bucket: config.bucket,
      region: config.region,
      endpoint: config.endpoint,
      object_prefix: config.object_prefix,
    }));
  }, [config.bucket, config.region, config.endpoint, config.object_prefix]);

  const update = (key: keyof CosConfigInput, value: string) => {
    setForm((current) => ({ ...current, [key]: value }));
  };

  const run = async (name: string, action: () => Promise<void>) => {
    setBusy(name);
    setError(null);
    setNotice(null);
    try {
      await action();
    } catch (cause) {
      setError(messageOf(cause));
    } finally {
      setBusy(null);
    }
  };

  const loadSnapshots = async () => {
    if (!config.configured) {
      setSnapshots([]);
      setSnapshotsLoaded(true);
      return;
    }
    const result = dataOf(await managerApi.cosSnapshotsList());
    setSnapshots(result);
    setSnapshotsLoaded(true);
  };

  useEffect(() => {
    setSnapshotsLoaded(false);
    if (config.configured) {
      void run("snapshots", loadSnapshots);
    } else {
      setSnapshots([]);
    }
    // 仅在目标配置变化时读取远端列表，状态轮询不会触发公网请求。
  }, [config.configured, config.bucket, config.region, config.endpoint, config.object_prefix]);

  const save = () => void run("save", async () => {
    dataOf(await managerApi.cosConfigSave(form));
    setForm((current) => ({ ...current, secret_id: "", secret_key: "" }));
    setNotice("COS 配置已通过 Windows DPAPI 加密保存，SecretKey 不会回显。后台 worker 将按序续传。");
    await onRefresh();
  });

  const test = () => void run("test", async () => {
    const result = dataOf(await managerApi.cosConnectionTest(form));
    setNotice(result.manifest_validated
      ? `连接、读写与删除测试通过；manifest v${result.manifest_version} 及引用快照校验通过。`
      : "连接、临时对象写入、读回和删除测试通过；当前前缀尚无 manifest。");
  });

  const enqueue = () => void run("enqueue", async () => {
    const version = dataOf(await managerApi.cosSnapshotEnqueue());
    setNotice(`业务版本 v${version} 的完整逻辑快照已持久化入队，无需等待公网上传。`);
    await onRefresh();
  });

  const retry = () => void run("retry", async () => {
    dataOf(await managerApi.cosArchiveRetry());
    setNotice("已将全部待传任务设为可立即重试；换桶暂停状态不会被此操作解除。");
    await onRefresh();
  });

  const beginSwitch = () => void run("begin", async () => {
    const result = dataOf(await managerApi.cosSwitchBegin());
    setInitializeEmpty(false);
    setNotice(`worker 已暂停，基准版本为 v${result.switch_baseline_version ?? 0}。请自行完整预复制旧桶数据，再填写目标配置校验。`);
    await onRefresh();
  });

  const cancelSwitch = () => void run("cancel", async () => {
    dataOf(await managerApi.cosSwitchCancel());
    setNotice("已取消换桶并恢复原配置与 outbox worker；局域网服务未受影响。");
    await onRefresh();
  });

  const completeSwitch = () => void run("complete", async () => {
    dataOf(await managerApi.cosSwitchComplete(form, initializeEmpty));
    setForm((current) => ({ ...current, secret_id: "", secret_key: "" }));
    setInitializeEmpty(false);
    setNotice("目标桶校验通过，已保存新配置并恢复 outbox；程序未复制或删除任何旧桶对象。");
    await onRefresh();
    await loadSnapshots();
  });

  const removeSnapshot = (objectKey: string) => void run("delete", async () => {
    dataOf(await managerApi.cosSnapshotDelete(objectKey));
    setDeleteTarget(null);
    setNotice("旧快照已手动删除；manifest 当前引用与历史日志未改动。");
    await loadSnapshots();
  });

  const busyIcon = <LoaderCircle size={15} className="animate-spin" />;
  const workerText = status.paused ? "换桶暂停" : status.running ? "运行中" : "未启动";
  const locationLocked = config.configured && !status.switch_active;

  return (
    <div className="space-y-6">
      {(error || notice) && (
        <div className={`flex items-start gap-3 rounded-lg border px-4 py-3 text-sm leading-6 ${error ? "border-error text-error" : "border-online text-online"}`}>
          {error ? <Cloud size={18} className="mt-1 shrink-0" /> : <CheckCircle2 size={18} className="mt-1 shrink-0" />}
          <span>{error ?? notice}</span>
        </div>
      )}

      <section className="grid grid-cols-4 gap-4">
        <div className="rounded-lg border border-line bg-panel p-4">
          <p className="text-xs text-secondary">归档 worker</p>
          <p className={`mt-2 text-lg font-medium ${status.paused ? "text-warning" : status.running ? "text-online" : "text-error"}`}>{workerText}</p>
        </div>
        <div className="rounded-lg border border-line bg-panel p-4">
          <p className="text-xs text-secondary">待上传任务</p>
          <p className="mt-2 font-mono text-2xl tabular-nums">{status.pending}</p>
        </div>
        <div className="rounded-lg border border-line bg-panel p-4">
          <p className="text-xs text-secondary">最近成功 manifest</p>
          <p className="mt-2 font-mono text-2xl tabular-nums">{status.last_success_version === null ? "—" : `v${status.last_success_version}`}</p>
        </div>
        <div className="rounded-lg border border-line bg-panel p-4">
          <p className="text-xs text-secondary">最近成功时间</p>
          <p className="mt-3 text-xs leading-5 text-primary">{formatTime(status.last_success_at)}</p>
        </div>
      </section>

      {status.last_error && (
        <div className="rounded-lg border border-error bg-panel px-4 py-3 text-sm leading-6 text-error">
          最近归档错误：{status.last_error}。本地认证、设备同步与业务写入仍可使用。
        </div>
      )}

      <div className="grid grid-cols-[1.15fr_0.85fr] gap-6">
        <section className="rounded-lg border border-line bg-panel p-5">
          <div className="mb-5 flex items-center justify-between">
            <div className="flex items-center gap-2">
              <ShieldCheck size={18} className="text-accent" />
              <h3 className="text-sm font-medium">腾讯云 COS 配置</h3>
            </div>
            <span className={`rounded-full border px-3 py-1 text-xs ${config.configured ? "border-online text-online" : "border-warning text-warning"}`}>
              {config.configured ? "已配置（秘密不回显）" : "未配置"}
            </span>
          </div>
          <div className="grid grid-cols-2 gap-4">
            <Field label="Bucket" value={form.bucket} onChange={(value) => update("bucket", value)} disabled={locationLocked} />
            <Field label="Region" value={form.region} onChange={(value) => update("region", value)} disabled={locationLocked} />
            <Field label="对象前缀" value={form.object_prefix} onChange={(value) => update("object_prefix", value)} disabled={locationLocked} />
            <Field label="Endpoint（可选，仅腾讯云 COS HTTPS）" value={form.endpoint ?? ""} onChange={(value) => update("endpoint", value)} placeholder="留空使用标准 COS 域名" disabled={locationLocked} />
            <Field label="SecretId" value={form.secret_id} onChange={(value) => update("secret_id", value)} type="password" placeholder={config.configured ? "与 SecretKey 同时留空则保留原凭证" : "仅在管理机输入"} />
            <Field label="SecretKey" value={form.secret_key} onChange={(value) => update("secret_key", value)} type="password" placeholder={config.configured ? "与 SecretId 同时留空则保留原凭证" : "DPAPI 加密，绝不回显"} />
          </div>
          <p className="mt-4 text-xs leading-5 text-secondary">
            凭证只在本机 Rust 主进程内存中使用，SecretId 与 SecretKey 均经 DPAPI 加密保存。保存配置不等待公网；更换存储位置必须使用预复制换桶向导。
          </p>
          <div className="mt-5 flex gap-3">
            <Button variant="primary" disabled={busy !== null || status.switch_active} onClick={save}>
              {busy === "save" ? busyIcon : <CloudUpload size={15} />}保存配置
            </Button>
            <Button disabled={busy !== null} onClick={test}>
              {busy === "test" ? busyIcon : <Cloud size={15} />}测试连接
            </Button>
          </div>
        </section>

        <section className="rounded-lg border border-line bg-panel p-5">
          <div className="flex items-center gap-2">
            <Archive size={18} className="text-accent" />
            <h3 className="text-sm font-medium">归档操作与预复制换桶</h3>
          </div>
          <p className="mt-3 text-xs leading-5 text-secondary">
            每 1000 次业务操作自动入队完整 JSONL 日志段和逻辑快照。手动快照不会生成新业务版本，同版本任务会先去重。
          </p>
          <div className="mt-4 flex flex-wrap gap-3">
            <Button disabled={busy !== null} onClick={enqueue}>
              {busy === "enqueue" ? busyIcon : <DatabaseBackup size={15} />}手动快照
            </Button>
            <Button disabled={busy !== null || status.pending === 0} onClick={retry}>
              {busy === "retry" ? busyIcon : <RotateCcw size={15} />}手动重试
            </Button>
          </div>
          <div className="mt-5 border-t border-line pt-4">
            {status.switch_active ? (
              <div className="space-y-4">
                <p className="text-sm leading-6 text-warning">
                  换桶校验中，基准版本 v{status.switch_baseline_version ?? 0}。worker 暂停，局域网业务继续，新任务留在 outbox。
                </p>
                <label className="flex items-start gap-2 text-xs leading-5 text-secondary">
                  <input type="checkbox" className="mt-1" checked={initializeEmpty} onChange={(event) => setInitializeEmpty(event.target.checked)} />
                  目标前缀已确认完全为空，明确允许 initialize_empty 初始化；已有对象或已有 manifest 时无需勾选。
                </label>
                <div className="flex gap-3">
                  <Button variant="primary" disabled={busy !== null} onClick={completeSwitch}>
                    {busy === "complete" ? busyIcon : <ShieldCheck size={15} />}校验并切换
                  </Button>
                  <Button disabled={busy !== null} onClick={cancelSwitch}>取消并恢复</Button>
                </div>
              </div>
            ) : (
              <div>
                <p className="text-xs leading-5 text-secondary">
                  开始后先记录当前 manifest 基准并暂停上传。请自行复制旧桶；程序绝不跨桶复制，也不会自动删除旧日志或旧桶。
                </p>
                <Button className="mt-4" disabled={busy !== null || !config.configured} onClick={beginSwitch}>
                  {busy === "begin" ? busyIcon : <DatabaseBackup size={15} />}开始预复制换桶
                </Button>
              </div>
            )}
          </div>
        </section>
      </div>

      <section className="overflow-hidden rounded-lg border border-line bg-panel">
        <div className="flex items-center justify-between border-b border-line px-5 py-4">
          <div>
            <h3 className="text-sm font-medium">远端逻辑快照</h3>
            <p className="mt-1 text-xs text-secondary">仅允许手动清理旧快照，当前 manifest 引用由主进程强制保护</p>
          </div>
          <Button disabled={busy !== null || !config.configured} onClick={() => void run("snapshots", loadSnapshots)}>
            {busy === "snapshots" ? busyIcon : <RefreshCw size={15} />}刷新列表
          </Button>
        </div>
        {!snapshotsLoaded && busy === "snapshots" ? (
          <div className="px-5 py-10 text-center text-sm text-secondary">正在读取 COS 快照列表…</div>
        ) : snapshots.length === 0 ? (
          <div className="px-5 py-10 text-center text-sm text-secondary">
            {config.configured ? "当前前缀没有可列出的快照" : "保存 COS 配置后可读取远端快照"}
          </div>
        ) : (
          <table className="w-full text-left text-xs">
            <thead className="bg-raised text-secondary">
              <tr><th className="px-4 py-3 font-medium">版本</th><th className="px-4 py-3 font-medium">对象键</th><th className="px-4 py-3 font-medium">最后修改时间</th><th className="px-4 py-3 font-medium">引用状态</th><th className="px-4 py-3 text-right font-medium">操作</th></tr>
            </thead>
            <tbody className="divide-y divide-line">
              {snapshots.map((snapshot) => (
                <tr key={snapshot.object_key} className="hover:bg-raised/60">
                  <td className="px-4 py-3 font-mono text-primary">{snapshot.server_version >= 0 ? `v${snapshot.server_version}` : "未知"}</td>
                  <td className="max-w-xl truncate px-4 py-3 font-mono text-secondary" title={snapshot.object_key}>{snapshot.object_key}</td>
                  <td className="whitespace-nowrap px-4 py-3 text-secondary">{formatTime(snapshot.last_modified)}</td>
                  <td className={`px-4 py-3 ${snapshot.current ? "text-online" : "text-secondary"}`}>{snapshot.current ? "manifest 当前引用" : "旧快照"}</td>
                  <td className="px-4 py-3 text-right">
                    {snapshot.current ? <span className="text-secondary">受保护</span> : deleteTarget === snapshot.object_key ? (
                      <span className="inline-flex gap-2"><Button variant="danger" disabled={busy !== null} onClick={() => removeSnapshot(snapshot.object_key)}>确认删除</Button><Button variant="ghost" disabled={busy !== null} onClick={() => setDeleteTarget(null)}>取消</Button></span>
                    ) : (
                      <Button variant="danger" disabled={busy !== null} onClick={() => setDeleteTarget(snapshot.object_key)}><Trash2 size={14} />删除旧快照</Button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>
    </div>
  );
}
