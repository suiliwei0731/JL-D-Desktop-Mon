import { invoke } from "@tauri-apps/api/core";
import type {
  AdminAccount,
  CosArchiveStatus,
  CosConfigInput,
  CosConfigView,
  CosSnapshotInfo,
  CosTestResult,
  InitialAdminAccount,
  IpcResponse,
  ManagerStatus,
  SyncOverview,
} from "@/types";

function call<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<IpcResponse<T>> {
  return invoke<IpcResponse<T>>(command, args);
}

export const managerApi = {
  status: () => call<ManagerStatus>("manager_status"),
  initialAccountsTake: () =>
    call<InitialAdminAccount[]>("manager_initial_accounts_take"),
  accountsList: () => call<AdminAccount[]>("manager_accounts_list"),
  syncOverview: () => call<SyncOverview>("manager_sync_overview"),
  accountReset: (targetUsername: string) =>
    call<InitialAdminAccount>("manager_account_reset", { targetUsername }),
  accountSetEnabled: (targetUsername: string, enabled: boolean) =>
    call<AdminAccount>("manager_account_set_enabled", {
      targetUsername,
      enabled,
    }),
  cosConfig: () => call<CosConfigView>("cos_config"),
  cosConfigSave: (input: CosConfigInput) =>
    call<CosConfigView>("cos_config_save", { input }),
  cosConnectionTest: (input: CosConfigInput) =>
    call<CosTestResult>("cos_connection_test", { input }),
  cosArchiveStatus: () => call<CosArchiveStatus>("cos_archive_status"),
  cosSnapshotEnqueue: () => call<number>("cos_snapshot_enqueue"),
  cosArchiveRetry: () => call<CosArchiveStatus>("cos_archive_retry"),
  cosSnapshotsList: () => call<CosSnapshotInfo[]>("cos_snapshots_list"),
  cosSnapshotDelete: (objectKey: string) =>
    call<boolean>("cos_snapshot_delete", { objectKey }),
  cosSwitchBegin: () => call<CosArchiveStatus>("cos_switch_begin"),
  cosSwitchCancel: () => call<CosArchiveStatus>("cos_switch_cancel"),
  cosSwitchComplete: (input: CosConfigInput, initializeEmpty: boolean) =>
    call<CosConfigView>("cos_switch_complete", { input, initializeEmpty }),
};
