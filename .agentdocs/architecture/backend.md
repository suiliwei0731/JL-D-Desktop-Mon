# 主进程（Rust / Tauri）

## 启动流程

1. 初始化控制台 SQLite（建表/迁移）和本地设置，缺失项用明确默认值兜底。
2. 初始化认证客户端、Veyon 适配层、PollControl 和 StreamState；**未登录不启动轮询**。
3. 注册 Tauri commands 与事件，创建窗口并进入登录门禁。
4. 自动发现固定管理机并完成登录后，才启动心跳、设备同步和 Veyon 轮询。
5. 退出、被踢或会话过期时停止轮询/推流并清理会话。

## 进程边界

- 本文件描述控制台 Rust 主进程；独立后台管理机不在 `src-tauri` 进程中运行。
- 管理机负责账号、会话、设备权威库、版本/审计和 COS，详见 `architecture/manager.md`。
- 控制台与管理机共享协议类型，但不共享 SQLite、COS 凭证或 Veyon 私钥。
- 控制台设备/分组缓存来自管理机，本地 UI 写入经 Rust 转发管理机，不再生成模拟数据或独立权威版本。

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
| `group_list` | — | `Group[]` | 分组列表 | ✅ |
| `group_create` | `input` | `Group` | 新增分组 | ✅ |
| `group_update` | `id, input` | `Group` | 更新分组（携带缓存实体版本） | ✅ |
| `group_delete` | `id` | `bool` | 删除分组 | ✅ |
| `group_move_device` | `deviceId, groupId` | `bool` | 移动设备到分组 | ✅ |
| `sync_status_get` / `sync_now` | — | `SyncStatus` | 查询同步状态 / 立即追赶管理机版本 | ✅ |
| `device_import_agent` | `path` | `ImportResult` | Rust 读取并校验 Agent JSON，提交管理机权威导入 | ✅ |
| `settings_get` | — | `Settings` | 读取设置 | ✅ |
| `settings_set` | `settings` | `Settings` | 保存设置 | ✅ |
| `alert_list` | — | `Alert[]` | 异常记录 | ✅ |
| `alert_create` | 内部调用 | `Alert` | 写异常（轮询产生，内部调用） | ✅ 仓库层 |
| `veyon_detect` | — | `VeyonStatus` | Veyon 环境检测（CLI/Service/WebAPI） | ✅ |
| `veyon_authkey_status` / `veyon_set_authkey` / `veyon_clear_authkey` | — / `keyname, privateKeyPem` / — | `bool` | AuthKeys 私钥（DPAPI 加密存储） | ✅ |
| `veyon_start_polling` / `veyon_stop_polling` / `veyon_polling_status` | — | `bool` | 轮询启停与状态 | ✅ |
| `veyon_set_view` | `deviceIds, statusInterval` | `bool` | 上报当前页设备与状态轮询间隔（总览 10s / 其他页 30s） | ✅ |
| `veyon_stream_start` | `deviceId` | `StreamInfo {width,height}` | 建立 VNC/RFB 推流（被管端 11100、KeyFile 认证），暂停总览抓帧与全量状态扫描 | ✅ |
| `veyon_stream_stop` | — | `bool` | 停止推流线程，恢复总览 | ✅ |
| `veyon_stream_poll` | — | 二进制 `ArrayBuffer` | 拉取最新脏区 `[u32 seq,u16 x,y,w,h,u16 fbW,fbH,RGBA]`；无新帧为空 | ✅ |
| `veyon_stream_status` | — | `StreamStatus {running,error,width,height}` | 推流线程状态巡检 | ✅ |
| `media_save_png` | `name, bytes` | `string` | 保存截屏 PNG 到桌面（时间戳命名），返回绝对路径 | ✅ |
| `media_save_mp4` | `name, bytes` | `string` | 保存录屏 MP4 到桌面（时间戳命名），返回绝对路径 | ✅ |

统一返回结构：`{ ok: bool, data?: T, error?: { code, message } }`。

总览画面与状态变更走 Tauri **事件**，避免逐帧 invoke：
- `veyon://frame` → `{ deviceId, dataUrl, ts }`（当前页 JPEG 的 base64 data URL）
- `veyon://status` → `{ deviceId, status, detail }`
- `sync://changed` → `SyncStatus`（快照或增量已事务应用，前端重新读取设备/分组缓存）

大屏推流帧例外：二进制 RGBA 走 `veyon_stream_poll` 的 `tauri::ipc::Response`（JSON 事件会把字节数组序列化，体积与耗时都不可接受），前端按 8ms 间隔拉取，Rust 侧只保留“尚未取走”的最新脏区。

## 后台任务与子进程

| 任务 | 触发方式 | 结束方式 |
| --- | --- | --- |
| 认证心跳 | 管理机登录成功，5 秒一次 | 退出/被踢/过期；15 秒未续期失效 |
| 配置同步 | 登录后快照+增量，随后每 10 秒 `since_version` | 退出/会话失效；管理机不可达禁止写入 |
| 快速通道（当前页画面） | 当前页设备，10 并发；间隔 = `refresh_interval`（默认 5s，可设 1s） | 应用退出 / `stop_polling`；单机推流期间暂停 |
| 状态通道（全量状态） | 全部设备，8 并发、单台 1s 超时；总览 10s / 其他页 30s | 应用退出 / `stop_polling`；单机推流期间暂停 |
| `veyon-cli` 短命令 | 环境检测、配置读写、认证辅助 | 命令返回即结束（4s 超时） |
| 单机推流 | `veyon_stream_start` 后独立线程跑 RFB，ZRLE/Hextile/CopyRect/Raw 解码 | `veyon_stream_stop` / 推流异常 / 应用退出 |

双通道调度（`poller.rs`）：200ms tick，两条通道各有独立信号量，状态扫描不占用画面通道名额。前端 `veyon_set_view` 上报当前页设备集合与状态间隔；视图版本变化时，新页设备立即到期（≤200ms 出首帧），离开总览时清空全量到期时间、进入其他页先立即扫一遍。当前页设备的状态由快速通道顺带刷新，状态通道会跳过 10s 内已刷新的设备。

轮询参数：`frame_quality`（默认 75）、`frame_width`（默认 1920，整幅虚拟桌面宽度，单屏设备为原生宽度，多屏设备按屏均分）。

子进程生命周期：所有 CLI 调用均为短命令，等待返回并捕获退出码与 stderr（4s 超时）；不再启动任何长驻子进程。

单机推流（`veyon/rfb.rs` + `veyon/stream.rs`）：阻塞式 TCP 私有线程，连接被管端 `11100`，完成 Veyon security type 40 的 KeyFile 认证（RSA PKCS#1 v1.5 + SHA-512 签 128 字节挑战），请求 32bpp/depth24/小端像素格式，按 ZRLE → Hextile → CopyRect → Raw 解码；读超时 500ms 只用于检查停止标志，不破坏消息边界。UltraVNC 服务端 `MIN_UPDATE_INTERVAL` 在默认 `MaxCPU=100` 时为 25ms，理论帧率上限约 40fps。

## 文件落盘

- SQLite：`livemon.db`，位于 Tauri app data 目录（`app_data_dir`）。
- 加密配置（私钥等）：同目录下加密文件，或存入 SQLite 加密字段。
- 日志：`logs/`（Tauri 日志或 `tracing` 写文件），按天滚动，不含私钥/connection-uid。
- 临时文件：缩略图帧不落盘，仅内存传递（base64 或共享内存）。

## 打包与分发

- 命令：`npm run tauri build`
- 控制台只生成 NSIS `.exe`，产物位于 `src-tauri/target/release/bundle/nsis/`；使用独立 `CARGO_TARGET_DIR` 时产物相应位于该目录。
- 交付时复制为 `deploy/release/JL-D-Console.exe`；Agent 与独立管理机安装包也统一放在 `deploy/release/`。
- 随包资源：前端 dist 由 Tauri 自动打包；无额外外部资源。控制台不开放入站端口，无需防火墙安装钩子。
- 固定标识（不可变更）：appId `io.livemon.workbench`、产品名 `简流-Desktop Mon`、DB 文件名 `livemon.db`
- 版本维护位置：`package.json` + `src-tauri/tauri.conf.json` + `src-tauri/Cargo.toml` 三处同步
