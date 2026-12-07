import { call } from "@/lib/ipc";
import type {
  AdminAccount,
  AuthClientConfig,
  AuthLoginResult,
  AuthSessionInfo,
  ChangeInitialPasswordInput,
  InitialAdminAccount,
  LoginInput,
  ManagerInfo,
} from "@/types";

/** 认证配置在未登录时也可读写，其余监控数据必须由主进程门禁校验。 */
export function getAuthClientConfig() {
  return call<AuthClientConfig>("auth_client_config_get");
}

export function setAuthClientConfig(config: AuthClientConfig) {
  return call<AuthClientConfig>("auth_client_config_set", { config });
}

export function discoverManager() {
  return call<ManagerInfo>("auth_discover");
}

export function login(input: LoginInput) {
  return call<AuthLoginResult>("auth_login", { input });
}

export function changeInitialPassword(input: ChangeInitialPasswordInput) {
  return call<AuthSessionInfo>("auth_change_initial_password", { input });
}

export function getAuthSession() {
  return call<AuthSessionInfo | null>("auth_session_get");
}

export function logout() {
  return call<boolean>("auth_logout");
}

export function listAdminAccounts() {
  return call<AdminAccount[]>("auth_accounts_list");
}

export function resetAdminPassword(targetUsername: string) {
  return call<InitialAdminAccount>("auth_account_reset_password", { targetUsername });
}

export function setAdminAccountEnabled(targetUsername: string, enabled: boolean) {
  return call<AdminAccount>("auth_account_set_enabled", { targetUsername, enabled });
}
