# 261206-大屏查看模式（替换原生远程窗口）

## 现状

- 「单机监控」走 `veyon-cli remoteaccess view <host>` 打开 Veyon 原生远程窗口（`commands::device_open_session` → `cli::spawn_view` → `session::watch_exit` 监听进程退出）。
- 原生窗口体验问题：工具栏几秒后自动收起（无配置可改）、多屏画面显示不全/黑边（无缩放适配配置）、查看模式不显示远端光标（Veyon 4.6+ 移除）。
- 已有 WebAPI framebuffer 抓帧链路（总览缩略图）：poller 双通道，`veyon_set_view` 控制当前页设备抓画面，帧经 `veyon://frame` 事件推到前端 store。
- 事实核查（已验证）：
  - Veyon 被管端 `UltraVNC/MultiMonitorSupport` 默认 `true`，`GET /api/v1/framebuffer` **默认返回该设备所有显示器合并的一张大图**（如 2×1920×1080 并排 → 3840×1080）；不传 `width` 返回原始总分辨率。
  - framebuffer 无 screen/display 参数，无枚举显示器信息的接口 → 无法精确「选第 N 屏」，但合并大图本身已含全部屏。
  - WebView2（Edge ≥136，2025-05 起）`MediaRecorder` 支持 MP4（H.264/HEVC）录制，可直接录 canvas 流。

## 目标

应用内「大屏查看模式」替换原生远程窗口：

- 总览点某台设备 → 进入该设备的大屏覆盖层（不弹独立窗）。
- 默认「全部屏幕显示」：该设备所有显示器合并大图，`contain` 完整显示不裁切（1~4 屏通用）。
- 「单屏显示」= 点击定位放大：在大图上点想看的屏幕位置 → 以该点为中心放大（可拖拽平移）→「适应」回全部屏。
- 工具栏常驻：全部屏幕 / 单屏 / 截屏 / 录屏 / 退出。
- 截屏：当前大屏画面 → **PNG** → 桌面，时间戳命名。
- 录屏：当前大屏画面 → **MP4**（只接受 MP4，运行时不支持则报错）→ 桌面，时间戳命名。
- 移除：原生远程窗口、`veyon-cli remoteaccess`、单机监控按钮、控制相关代码与 session 锁定机制。

## 影响范围

### 后端（Rust）

| 文件 | 变更 |
| --- | --- |
| `veyon/poller.rs` | `PollControl` 增加 `focus` 状态（设备 + 间隔 + 宽度）；run_loop 检测到 focus 时只抓该设备、用 focus 间隔与宽度（`None`=原始分辨率），暂停正常 active_ids 画面抓帧 |
| `veyon/session.rs` | **删除**（不再有原生窗口会话） |
| `veyon/cli.rs` | 删除 `spawn_view`（remoteaccess）；保留 `validate_host`/`run`/`locate`（其他命令可能复用） |
| `veyon/mod.rs` | 移除 `session` 模块导出 |
| `commands/mod.rs` | 删除 `device_open_session`、`device_session_status`；新增 `veyon_set_focus`、`veyon_clear_focus`、`media_save_png`、`media_save_mp4` |
| `lib.rs` | 移除 `SessionState` 的 manage；注册新增 command；移除 `veyon://session` 相关 |
| 新增 `media.rs` | 媒体文件保存到桌面：净化文件名、时间戳、重名加序号、PNG/MP4 二进制落盘 |
| `paths.rs` | 增加 `desktop_dir(app)` 辅助（Tauri `app.path().desktop_dir()`） |

### 前端（React）

| 文件 | 变更 |
| --- | --- |
| 新增 `components/bigscreen/BigScreen.tsx` | 大屏覆盖层：canvas 渲染帧、全部屏 contain、单屏点击放大+拖拽平移、工具栏、截图、录屏 |
| `components/device/DeviceCard.tsx` | 「单机监控」按钮 → 「大屏查看」；移除 session 禁用逻辑 |
| `stores/useWorkbenchStore.ts` | 移除 `session`/`openSession`/`veyon://session` 监听；新增 `bigscreen` 状态（activeDeviceId）+ `enterBigScreen`/`exitBigScreen` |
| `services/deviceService.ts` | 新增 `setFocus`/`clearFocus`/`savePng`/`saveMp4`；移除 `openSession`/`sessionStatus` |
| `components/layout/MainLayout.tsx` | 渲染 `<BigScreen />` 覆盖层；移除 session 提示条 |
| `types/index.ts` | 移除 `SessionStatus` |

### 文档

- `.agentdocs/architecture/api.md`：新增 focus/媒体 command 说明，移除原生窗口 remoteaccess 描述
- `.agentdocs/rules/veyon-integration.md`：更新能力边界（只看、多屏合并大图、无分屏接口）
- 新增 `decisions/ADR-003-bigscreen-view-replace-native-window.md`
- `.agentdocs/index.md`：登记 workflow 文档
- `.trae/specs/veyon-live-monitor-workbench/tasks.md`：新增大屏任务条目

## 方案

### 抓帧（后端 focus 模式）

- `PollControl` 新增 `focus: Arc<Mutex<Option<Focus>>>`，`Focus { device_id, interval_ms, width: Option<u32> }`。
- 命令 `veyon_set_focus(deviceId, intervalMs, width)` / `veyon_clear_focus()`。
- run_loop：focus 存在时，快速通道只抓 focus 设备，间隔 = focus.interval_ms，宽度 = focus.width（`None` 不传 width → 原始分辨率），quality 用 `settings.frame_quality`；跳过正常 active_ids 抓帧。状态通道照常低频运行。
- 事件仍发 `veyon://frame { deviceId, dataUrl }`，大屏组件按 deviceId 过滤。
- 大屏默认：interval 500ms、width None（原始分辨率）。退出大屏 clear_focus，前端恢复 `set_view(当前页)`。

### 渲染与交互（前端 canvas）

- 大屏组件维护一个 `<canvas>`，每来一帧把 dataUrl 解码绘制。
- 全部屏模式：计算 contain 缩放，使整图完整显示在画布内，居中，黑底填充空白。
- 单屏模式：维护 `transform = { scale, tx, ty }`。点击画布 → 以点击点为目标中心，scale 置 2（可再点放大/双击复位），重算 tx/ty；鼠标拖拽平移 tx/ty。边界限制避免拖出。
- 工具栏按钮：「全部屏幕」复位 transform；「单屏」提示点击画面定位（或切换到可点击放大态）；「截屏」「录屏」「退出」。

### 截图

- `canvas.toBlob('image/png')` → `Uint8Array` → invoke `media_save_png(deviceName, bytes)` → Rust 写桌面。

### 录屏

- `const stream = canvas.captureStream()`；`MediaRecorder` 探测支持的 mp4 mime（优先级 `video/mp4;codecs=avc1.42E01E` → `video/mp4;codecs=h264` → `video/mp4`），用 `isTypeSupported` 选第一个；都不支持则报错（只接受 MP4）。
- 录制中持续向 canvas 画新帧（captureStream 自动捕获变化）；停止后收集 blob → `Uint8Array` → invoke `media_save_mp4(deviceName, bytes)` → 写桌面。
- 录屏时按钮显示计时与「停止」。

### 文件保存（后端 media.rs）

- 桌面路径：`app.path().desktop_dir()`。
- 文件名：`{净化设备名}_{yyyyMMdd_HHmmss}.{ext}`；净化移除文件名非法字符（`\\/:*?"<>|`），空则用 `device`；重名追加 `_1`、`_2`。
- IPC 用二进制（前端 `Uint8Array` → Rust `Vec<u8>`），不走 base64，避免 33% 膨胀。
- 返回保存的绝对路径，前端可提示「已保存到 xxx」。

### 选择

已与用户确认：方案 A（自研只看大屏，应用内覆盖层）+ 单屏用点击定位放大 + 多格=单机多屏合并大图 + 截图录屏合成一个文件 + 只接受 MP4。

## 阶段 TODO

- [x] 阶段 1（后端）：删除原生窗口会话链路；poller 增加 focus 模式；新增 media 保存 command；cargo check 通过
- [x] 阶段 2（前端核心）：BigScreen 组件（canvas 渲染 + 全部屏 contain + 单屏点击放大/拖拽 + 工具栏）
- [x] 阶段 3（前端能力）：截图（PNG→桌面）、录屏（MP4→桌面，只接受 mp4）
- [x] 阶段 4（前端接入）：store/service/types/card/MainLayout 接入，移除旧 session；tsc + build 通过
- [x] 阶段 5（验证）：实机验证全部屏显示、点击放大、截图、录屏、退出恢复
- [x] 阶段 6（文档）：api.md / veyon-integration.md / ADR-003 / index.md / tasks.md 更新

## 验证结果（2026-12-06 实机，测试机 192.168.53.61 / CHINAMI-68QGVOK，双屏工位；通过 CDP `--remote-debugging-port=9222` 连接 WebView2 自动化验证）

- `cargo clippy --all-targets -- -D warnings` 零警告；`npx tsc --noEmit` + `npm run build` 通过。
- 进入大屏：全部屏 contain 完整显示，画布中心采样 25600/25600 像素非黑、平均亮度 237（确认有真实画面）。
- 单屏交互：点「单屏」→ 缩放比例显示 `2.00x`；点「全部屏幕」→ 复位（比例消失）。
- 截屏：桌面生成 `CHINAMI-68QGVOK_20261206_191946.png`（720KB），魔数 `89 50 4E 47 0D 0A 1A 0A` 校验有效。
- 录屏：录制 4s（按钮显示 `停止 00:04`），桌面生成 `CHINAMI-68QGVOK_20261206_192148.mp4`（67KB），含 `ftyp` box 校验为有效 MP4；`MediaRecorder` 探测到 `video/mp4;codecs=avc1.42E01E` 可用（Edge 153 / WebView2）。
- 退出：ESC 与「退出」按钮均能回到总览，抓帧恢复总览节奏。
- 残留检查：全仓源码 grep 确认 `remoteaccess`、`spawn_view`、`SessionState`、`veyon://session`、`device_open_session`、`openSession` 无引用（仅历史 .md 文档保留，已标注被替代）。

## 备注

- 抓帧分辨率：大屏不传 width 拿原始合并大图（最清晰），单台设备 500ms/帧的流量在局域网可接受；若工位是 4 屏大图（如 7680×1080）体积较大，后续可按需要限宽。
- 录屏帧率 = 抓帧率（默认 2fps），监控类场景可接受；如需更流畅可调小 focus interval。
- MP4 支持依赖 WebView2 ≥136（2025-05 后自动更新），代码内做 `isTypeSupported` 探测，不支持时明确报错提示用户升级 WebView2 Runtime。
- 多屏合并大图已在 2 屏工位（192.168.53.61）实测：总览帧为 1920×540（32:9 双屏合并），大屏 contain 完整显示正常；不同高度/错位显示器的拼接死区未实测，前端 contain 渲染不依赖精确分屏，预计不受影响。
