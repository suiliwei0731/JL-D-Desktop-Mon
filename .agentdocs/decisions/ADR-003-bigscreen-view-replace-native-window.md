# ADR-003：单机查看改用应用内大屏覆盖层，移除 Veyon 原生远程窗口

- **状态**：已实现
- **日期**：2026-12-06
- **类别**：架构组织 / 交互
- **相关文档**：`.agentdocs/rules/veyon-integration.md`、`.agentdocs/architecture/backend.md`、`workflow/261206-bigscreen-view-mode.md`
- **取代**：ADR-001 决定第 2 条「单机实时查看/控制 = `veyon-cli remoteaccess view/control`」

## 背景

ADR-001 决定单机查看走 `veyon-cli remoteaccess view <ip>` 打开 Veyon 原生远程窗口。实机使用后暴露不可接受的体验问题，且均无配置项可改：

- 原生窗口顶部工具栏连接建立后几秒自动收起（`RemoteAccessWidgetToolBar` 显隐动画硬编码），无法常驻。
- 多屏工位画面显示不全 / 黑边，无缩放适配配置。
- 查看模式不显示远端光标（Veyon 4.6+ 移除）。
- 原生窗口是独立进程，生命周期与工作台脱节，全局单会话锁（`SessionState`）增加了状态同步复杂度。

与此同时，总览已通过 WebAPI `GET /framebuffer` 稳定抓取每台设备的真实桌面帧。经事实核查：

- `UltraVNC/MultiMonitorSupport` 默认 `true`，`framebuffer` 不传 `width` 时返回该设备**所有显示器合并的一张大图**（如 2×1920×1080 → 3840×1080），已含全部屏。
- `framebuffer` 无 screen/display 参数、无枚举显示器接口 → 无法精确「选第 N 屏」，但合并大图本身已满足「看全部屏幕」。
- WebView2（Edge ≥136）`MediaRecorder` 支持 MP4（H.264），可直接录制 canvas 流。

## 决定

1. **移除原生远程窗口链路**：删除 `veyon-cli remoteaccess` 调用（`cli::spawn_view`）、`SessionState` 会话锁、`veyon://session` 事件、`device_open_session` / `device_session_status` 命令及前端对应入口。
2. **新增应用内大屏查看模式**：总览 / 设备管理点「大屏查看」→ 应用内覆盖层（`BigScreen.tsx`），不弹独立窗。
3. **单机画面传输（2026-12-06 修订）**：大屏不再走 WebAPI 快照，改为 VNC/RFB 推流——连接被管端 `11100`，完成 Veyon KeyFile 认证，按 ZRLE/Hextile/CopyRect/Raw 解码，只取脏区；进入时暂停总览抓帧与全量状态扫描，退出恢复。原 `veyon_set_focus` / `veyon_clear_focus` / `veyon_fetch_frame` 与 focus 调度分支已移除。
4. **渲染与交互**：canvas 绘制帧；「全部屏幕」contain 完整显示合并大图不裁切；「单屏」= 点击画面位置以该点为中心放大（默认 2x，滚轮 1–4x、拖拽平移），「全部屏幕」复位。
5. **截屏 / 录屏落桌面**：`canvas.toBlob('image/png')` → `media_save_png`；`canvas.captureStream()` + `MediaRecorder`（**只接受 MP4**，运行时不支持则报错，不降级 webm）→ `media_save_mp4`；文件名 `{设备}_{yyyyMMdd_HHmmss}.{ext}`，二进制走 IPC（`Uint8Array` → `Vec<u8>`）不经 base64。
6. **只看不控**：大屏模式不提供远程控制（移除 control 入口）。

## 原因

- 体验问题全部源于原生窗口的硬编码行为，在「不修改 Veyon 核心源码」约束下无法修复；自研 canvas 渲染可完全掌控工具栏常驻、缩放适配、截屏录屏。
- 复用已有 WebAPI 抓帧链路，仅新增 focus 调度分支，不引入新依赖、不虚构 API。
- 截屏录屏直接基于 canvas，合成一个文件，保存到桌面符合用户直觉。
- 移除独立进程与会话锁，简化主进程状态模型，消除 `veyon://session` 同步负担。

## 替代方案（未采纳）

- **继续用原生窗口 + 窗口嵌入（SetParent）**：ADR-001 已禁止，且工具栏/缩放问题依旧存在。
- **启发式按宽高比切分多屏**：framebuffer 无分屏元数据，切分依赖假设（等高并排），遇到不同高度/错位显示器会出错；点击定位放大对任意拼接方向都鲁棒，故不做自动切分。
- **录屏降级 webm**：用户明确只接受 MP4；降级会隐藏环境问题，故不支持时直接报错提示升级 WebView2。

## 后果

- 大屏期间总览抓帧与全量状态扫描全部暂停，退出后自动恢复。
- 推流帧率受 UltraVNC 服务端节流限制：默认 `MaxCPU=100` 时 `MIN_UPDATE_INTERVAL=25ms`，理论上限约 40fps；实测持续变化画面约 25fps，静止画面服务端不推送（FPS 显示 0 属正常）。
- 被管端必须允许管理端访问 TCP `11100`；KeyFile 认证要求被管端已导入对应公钥且 `Authentication/Method=1`。
- 失去原生窗口的远程控制能力；如未来需要控制，须单独 ADR 决策（会触碰「不修改 Veyon 核心」约束）。

## 验证

- `cargo clippy --all-targets -- -D warnings` 零警告；`npx tsc --noEmit` + `npm run build` 通过。
- 实机（192.168.53.61，双屏工位）验证：进入大屏全部屏 contain 完整显示；单屏点击放大 2x、「全部屏幕」复位正常；截屏桌面生成有效 PNG（魔数 `89 50 4E 47`）；录屏桌面生成有效 MP4（含 `ftyp` box）；ESC / 退出按钮回到总览，抓帧恢复。
- 二次迭代（2026-12-06，帧率/分辨率/指标）：focus 抓帧 100ms 实测 9.6 FPS、延迟 41ms；canvas 原始分辨率渲染（3840×1080），截屏 PNG 3840×1080；focus 期间暂停全量状态通道；新增底部 FPS/延迟/分辨率状态条。
- 全仓源码 grep 确认 `remoteaccess`、`spawn_view`、`SessionState`、`veyon://session`、`device_open_session`、`openSession` 无残留引用。
- 2026-12-06 推流改造：`cargo clippy --all-targets -- -D warnings` 零警告、`npm run build` 通过；本机 Veyon 服务（127.0.0.1:11100，1920×1200）端到端握手约 1.0s、首帧约 0.3–0.4s，持续画面变化 6s 实测 25.6fps（154 帧），ZRLE 解码正常。原 192.168.53.61 实验机当前不在线，待现场对多屏工位复测。
