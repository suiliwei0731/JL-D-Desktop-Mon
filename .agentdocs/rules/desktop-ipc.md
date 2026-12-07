# 桌面架构与 IPC 规范

改 Tauri 主进程、IPC、子进程相关代码前必读。

## 主/渲染进程职责边界

| 职责 | 主进程（Rust，`src-tauri/`） | 渲染进程（React，`src/`） |
| --- | --- | --- |
| 系统操作（进程/服务/文件） | ✅ 唯一负责 | ❌ 禁止 |
| 网络请求（WebAPI） | ✅ 唯一负责 | ❌ 禁止，必须 IPC |
| SQLite 读写 | ✅ 唯一负责 | ❌ 禁止 |
| 凭证（私钥/密码） | ✅ 持有，不外露 | ❌ 禁止持有 |
| UI 渲染与交互 | ❌ | ✅ |
| 高频画面数据 | 采集并通过事件下发 | 订阅并渲染 |

**禁止**渲染层直接 `fetch`、`fs`、`window` 系统 API、访问私钥。

## IPC 命令规范

- 命名：invoke 命令用 snake_case，如 `device_list`、`veyon_stream_start`、`settings_set`；前端参数键名用 camelCase（Tauri 自动映射到 Rust snake_case 形参，如 `deviceId` → `device_id`）；事件通道用 `veyon://status`、`veyon://frame`
- 注册三处同步：`#[tauri::command]` 函数 + `invoke_handler!` 注册 + `src/types` 与 `src/services` 调用
- 视图状态由前端上报：`veyon_set_view(deviceIds, statusInterval)` 决定抓帧范围与状态频率，新增页面若需实时画面必须调用
- 入参用结构体，禁止大量裸参数；出参统一 `{ ok, data, error }`
- **禁止二次包装返回值**：Rust 命令已返回 `{ ok, data, error }`，前端 `call()` 必须原样透传；再包一层会让 `data` 变嵌套对象（曾导致 `devices.filter is not a function` → React 根节点卸载 → 整窗黑屏）
- 错误用统一错误码（定义于 Rust，TS 镜像），前端按码提示

## 高频数据走事件，不走 invoke

- 总览画面帧：事件 `veyon://frame`，载荷 `{ deviceId, dataUrl, ts }`
- 状态变更：事件 `veyon://status`，载荷 `{ deviceId, status, detail }`
- 单机大屏推流帧：二进制走 `veyon_stream_poll` 的 `tauri::ipc::Response`（返回 `ArrayBuffer`），不用事件——事件载荷是 JSON，字节数组会被逐元素序列化，体积与耗时都不可接受。前端按 8ms 轮询，主进程只保留尚未取走的最新脏区。
- 原因：设备较多时每帧 invoke 一次会打爆 IPC；事件可批量、可节流
- 前端订阅事件后及时 `unlisten`，防止泄漏；组件卸载必取消订阅

## 子进程（veyon-cli）

- 用 `std::process::Command`，参数数组形式，输入校验防注入
- 短命令（detect/config/service status）：`output()` 等待结果，捕获 stdout/stderr/exit code，设合理超时（如 10s）
- 已无长驻 CLI 子进程：单机查看改为应用内推流，VNC/RFB 连接由主进程私有线程持有，不经 `veyon-cli`
- 单机监控会话全局唯一：主进程 `SessionState` 拒绝第二个窗口，前端按钮按会话状态锁定
- 子进程 stderr 可用于诊断，但敏感字段脱敏后再记日志
- 应用退出时不强制 kill Veyon 远程窗口进程（避免用户正在操作）

## 资源生命周期

- 轮询调度器在应用退出 / 切页 / 窗口最小化时降频或暂停，避免空转耗资源
- 前端缩略图 objectURL 用 `URL.revokeObjectURL` 释放；设备移除时清理对应订阅与缓存
- SQLite 连接用单例/连接池，退出时关闭
- 事件监听器、定时器在组件卸载或 store 销毁时清理

## 防注入与安全

- CLI 参数与文件路径必须校验白名单，不接受任意 shell 字符串
- IPC 命令不应暴露任意命令执行能力（不做「执行任意命令」这种通用 command）
- 私钥/密码不出主进程；Tauri 配置中 `allowlist` 最小化，仅开放所需 API（`fs` 范围限定 app data 目录，`shell` 如无必要不开放）

## 性能（与 performance.md 联动）

- 避免高频 invoke（如每帧一次）；批量/事件化
- 主进程抓帧按轮并发（`JoinSet`），当前 10–40 台规模可全量并发；扩展到 100+ 时需加并发上限或 Proxy 模式，避免打爆网络与 IPC
- 大图像传输优先考虑共享内存或零拷贝方案，避免 base64 膨胀（首期可用 base64，规模化时优化，写 ADR）
