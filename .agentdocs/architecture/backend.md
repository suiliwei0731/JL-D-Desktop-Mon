# 主进程（Rust / Tauri）

## 启动流程

1. 读取配置（settings 表 + 加密配置中的 Veyon 私钥），缺失项用默认值兜底，不崩溃。
2. 初始化 SQLite（建表/迁移），实例化 repository。
3. 初始化 Veyon 适配层（定位 veyon-cli 路径、WebAPI 客户端、连接缓存）。
4. 注册 Tauri commands 与事件；启动轮询调度器（按设置间隔）。
5. 创建主窗口，加载前端。

## 接口清单（Tauri commands，invoke 字符串为 snake_case）

> 实际命令随实现递增；新增必须同步三处：主进程 `invoke_handler` 注册、`src/types` 声明、前端调用。
> 命令名用 snake_case；前端传参键名用 camelCase，Tauri 自动映射到 Rust 的 snake_case 形参（如 JS 传 `deviceId` → Rust `device_id`）。
> 状态：✅ 已实现 / ⬜ 待实现。

| 命令 | 入参 | 出参 | 说明 | 状态 |
| --- | --- | --- | --- | --- |
| `device_list` | — | `Device[]` | 设备列表 | ✅ |
| `device_create` | `input` | `Device` | 新增设备 | ✅ |
| `device_update` | `id, input` | `Device` | 更新设备 | ✅ |
| `device_delete` | `id` | `bool` | 删除设备 | ✅ |
| `device_test_connection` | `id` | `TestConnectionResult` | 连接测试 | ⬜ 占位返回未实现（Task 8） |
| `group_list` | — | `Group[]` | 分组列表 | ✅ |
| `group_create` | `input` | `Group` | 新增分组 | ✅ |
| `group_delete` | `id` | `bool` | 删除分组 | ✅ |
| `group_move_device` | `deviceId, groupId` | `bool` | 移动设备到分组 | ✅ |
| `settings_get` | — | `Settings` | 读取设置 | ✅ |
| `settings_set` | `settings` | `Settings` | 保存设置 | ✅ |
| `alert_list` | — | `Alert[]` | 异常记录 | ✅ |
| `alert_create` | 内部调用 | `Alert` | 写异常（轮询产生，内部调用） | ✅ 仓库层 |
| `device_import` / `device_export` | … | … | CSV 导入导出 | ⬜ |
| `veyon_detect` | — | `VeyonStatus` | Veyon 环境检测（CLI/Service/WebAPI） | ✅ |
| `veyon_authkey_status` / `veyon_set_authkey` / `veyon_clear_authkey` | — / `keyname, privateKeyPem` / — | `bool` | AuthKeys 私钥（DPAPI 加密存储） | ✅ |
| `device_open_session` | `deviceId` | `bool` | 打开 Veyon 原生单机监控窗口（初始查看，窗口内可切换控制） | ✅ |
| `device_session_status` | — | `SessionStatus` | 当前单机监控会话（同一时间仅允许一个） | ✅ |
| `veyon_start_polling` / `veyon_stop_polling` / `veyon_polling_status` | — | `bool` | 轮询启停与状态 | ✅ |
| `veyon_set_view` | `deviceIds, statusInterval` | `bool` | 上报当前页设备与状态轮询间隔（总览 10s / 其他页 30s） | ✅ |

统一返回结构：`{ ok: bool, data?: T, error?: { code, message } }`。

高频数据（画面帧、状态变更、会话变更）走 Tauri **事件**，不走 invoke。前端只需注册一次监听：
- `veyon://frame` → `{ deviceId, dataUrl }`（JPEG 的 base64 data URL）
- `veyon://status` → `{ deviceId, status, detail }`
- `veyon://session` → `{ active, device_id }`（单机监控窗口打开/关闭，用于解除总览按钮锁定）

## 后台任务与子进程

| 任务 | 触发方式 | 结束方式 |
| --- | --- | --- |
| 快速通道（当前页画面） | 当前页设备，10 并发；间隔 = `refresh_interval`（默认 5s，可设 1s） | 应用退出 / `stop_polling`；单机监控期间暂停 |
| 状态通道（全量状态） | 全部设备，8 并发、单台 1s 超时；总览 10s / 其他页 30s | 应用退出 / `stop_polling` |
| `veyon-cli` 短命令 | 环境检测、配置读写、认证辅助 | 命令返回即结束（4s 超时） |
| 单机监控窗口 | `device_open_session` → `spawn_view` 启动 `veyon-cli remoteaccess view` | 后台线程 `child.wait()` 后清理 `SessionState` 并广播 `veyon://session` |

双通道调度（`poller.rs`）：200ms tick，两条通道各有独立信号量，状态扫描不占用画面通道名额。前端 `veyon_set_view` 上报当前页设备集合与状态间隔；视图版本变化时，新页设备立即到期（≤200ms 出首帧），离开总览时清空全量到期时间、进入其他页先立即扫一遍。当前页设备的状态由快速通道顺带刷新，状态通道会跳过 10s 内已刷新的设备。

轮询参数：`frame_quality`（默认 75）、`frame_width`（默认 1920，整幅虚拟桌面宽度，单屏设备为原生宽度，多屏设备按屏均分）。

单机监控会话：`SessionState(Mutex<Option<i64>>)` 托管为 Tauri state，`begin` 拒绝第二个窗口；窗口进程退出由 watcher 线程释放，前端重新可点。窗口内查看/控制切换由 Veyon 工具栏负责，工作台不提供双模式并排 UI。

子进程生命周期：`veyon-cli remoteaccess view` 启动的 Veyon 窗口是独立进程，工作台退出时不强制杀除（用户手动关闭），但会监听其退出以解锁会话；其余 CLI 调用为短命令，等待返回并捕获退出码与 stderr。

## 文件落盘

- SQLite：`livemon.db`，位于 Tauri app data 目录（`app_data_dir`）。
- 加密配置（私钥等）：同目录下加密文件，或存入 SQLite 加密字段。
- 日志：`logs/`（Tauri 日志或 `tracing` 写文件），按天滚动，不含私钥/connection-uid。
- 临时文件：缩略图帧不落盘，仅内存传递（base64 或共享内存）。

## 打包与分发

- 命令：`npm run tauri build`
- 产物：`src-tauri/target/release/bundle/`（NSIS 安装包 `.exe` / MSI）
- 随包资源：前端 dist 由 Tauri 自动打包；无额外外部资源
- 固定标识（不可变更）：appId `io.livemon.workbench`、产品名 `简流-Desktop Mon`、DB 文件名 `livemon.db`
- 版本维护位置：`package.json` + `src-tauri/tauri.conf.json` + `src-tauri/Cargo.toml` 三处同步
