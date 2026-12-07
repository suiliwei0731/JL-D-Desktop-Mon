# 单机大屏 VNC 推流改造（替换快照）

## 目标

- 总览：保持 WebAPI JPEG 抓帧（多设备并发，够用）。
- 单机大屏：进入即切换为 VNC/RFB 推流，退出立即停止；单机期间暂停总览抓帧与全量状态扫描。
- 只看不控；不修改 Veyon 源码；不在被管机新增软件。

## 已核实事实（源码 + 实机探测，禁止再猜）

### 端点

- 被管端 TCP **11100** 是唯一可从管理端到达的 RFB 端点：首包 `RFB 003.008\n`，安全类型列表只有 `[1, 40]`。
- `11200` 只监听 `127.0.0.1`（VNC 服务本体），由 Veyon 服务在 11100 做字节代理；`5900` 未监听。

### 认证（security type 40，KeyFile）

客户端流程（`core/src/VeyonConnection.cpp::handleSecTypeVeyon`）：

1. 读版本 12 字节 → 原样回显（服务端接受 3.7/3.8）。
2. 读 `[count=1, 40]` → 回 1 字节 `40`。
3. 读 `VariantArrayMessage`：`Int count` + 每个 `Int authType`；KeyFile = **3**。
4. 发 `VariantArrayMessage`：`Int 3` + `QString username`（仅用于被管端访问确认弹窗，可任意非空 ≤256 字符；本机取 `%USERNAME%`）。
5. 读一个空 `VariantArrayMessage` 作为 ack（4 字节长度 = 0）。
6. 读 `VariantArrayMessage`：1 个 `QByteArray` 挑战，**固定 128 字节**（`CryptoCore::ChallengeSize`）。
7. 签名：**RSA PKCS#1 v1.5 + SHA-512**（`CryptoCore::DefaultSignatureAlgorithm = QCA::EMSA3_SHA512`）。
8. 发 `VariantArrayMessage`：`QString keyname` + `QByteArray signature`（原始 RSA 签名，4096 位 = 512 字节）。
9. 读 4 字节大端认证结果；`0` = 成功（`rfbVncAuthOK`），非 0 或断开 = 失败。
10. 发 `ClientInit(shared=1)` → 读 `ServerInit`（宽高 + 16 字节像素格式 + 名称）。

服务端校验位置：`server/src/ServerAuthenticationManager.cpp::performKeyAuthentication`。

### `VariantArrayMessage` / QVariant 线格式

- 外层：`u32 大端 负载长度` + 负载。
- 负载 = `QDataStream(Qt_5_5)` 序列化的 QVariant 序列：
  - QVariant：`u32 大端 typeId` + `u8 isNull` + 负载。
  - `Int`：typeId=2，4 字节大端有符号。
  - `QString`：typeId=10，`u32 大端字节长度` + **UTF-16BE**（Qt 5 格式；Veyon 固定 `Qt_5_5` 版本以兼容 Qt6）。
  - `QByteArray`：typeId=12，`u32 大端长度` + 原始字节。
  - 空消息 = 长度 0 的 VariantArrayMessage（无负载）。

### 编码与帧率上限

- UltraVNC 服务端支持 Raw(0)/CopyRect(1)/Hextile(5)/ZRLE(16)/Tight(7)/Ultra 系列；客户端只申请能解的：**ZRLE → Hextile → CopyRect → Raw**（另加 LastRect 伪编码）。
- 服务端主循环（`winvnc/vncdesktopthread.cpp`）在 `MaxCPU == 100`（Veyon 默认）时强制 `MIN_UPDATE_INTERVAL = 25ms`：**理论上限约 40fps**；`MIN_UPDATE_INTERVAL_MIN = 33`，改 MaxCPU 只会更慢。**60fps 在不动被管端的前提下不可达**，实测预期 25–40fps。
- `MultiMonitorSupport = true`（默认）：返回全部显示器的合并虚拟桌面（常见为 bounding box，存在黑边/补边）。

## 实施方案

### 后端

1. `src-tauri/src/veyon/rfb.rs`（新增，纯标准库阻塞 IO）：
   - 连接 11100、版本交换、安全类型 40、VariantArray 编解码、KeyFile 签名认证、ServerInit。
   - 发 `SetPixelFormat`（32bpp/depth24/trueColour/little-endian/redShift=0/greenShift=8/blueShift=16 → 内存序 RGBA，仅需补 alpha=255）、`SetEncodings`。
   - 维护全帧 RGBA 缓冲 `Vec<u8>`；解码 Raw/CopyRect/Hextile/ZRLE（zlib 用 `flate2`），处理 LastRect / NewFBSize。
   - 每个 FramebufferUpdate 处理完后立即发下一次增量请求；读超时用 500ms 轮询 stop 标志的方案（不破坏消息边界）。
2. 流状态 `StreamState`（Tauri state）：`stop/running/batch/info`；`batch` 只保留最新一批「脏区包围盒 RGBA + 坐标 + seq」。
3. 新增 command（`commands/mod.rs` + `lib.rs` 注册）：
   - `veyon_stream_start(device_id)` → `{width,height}`，失败返回明确错误；启动前 `PollControl::set_paused(true)` 暂停总览。
   - `veyon_stream_poll()` → `tauri::ipc::Response`：二进制 `[u32 seq, u16 x, u16 y, u16 w, u16 h, RGBA...]`；空表示暂无新帧。
   - `veyon_stream_stop()` → 停止线程 + 恢复总览。
   - `veyon_stream_status()` → `{running, error, width, height}`。
4. 依赖新增：`rsa`（pem+sha2）、`sha2`、`flate2`。私钥仍只经 `secret::load` 在主进程内存使用。
5. 移除原 focus 抓帧链路（`Focus`、`FrameCache`、`veyon_set_focus/clear_focus/fetch_frame`），单机模式不再保留快照回退；推流失败直接提示并由用户重试。

### 前端（`BigScreen.tsx`）

- 进入：`stream_start` → 按返回宽高创建离屏 canvas → 8ms 轮询 `stream_poll` → 解析二进制头 → `putImageData` 到脏区 → 可见 canvas 按视图裁切/缩放重绘；退出：`stream_stop`。
- 保留单屏整列裁切、缩放平移、截图/录屏（离屏 canvas 始终是完整最新帧）。
- 状态条显示推流模式、分辨率、FPS（按到达的脏区批次计，静止画面为 0）。
- 失败：全屏错误提示 + 「重试推流」按钮；不静默回退快照。

### 验证

- `cargo check` / `cargo clippy --all-targets -- -D warnings` / `npm run build` 全部通过。
- 本机 Veyon 服务（127.0.0.1:11100，1920×1200）端到端冒烟：KeyFile 认证约 1.0s，首帧约 0.3–0.4s；持续画面变化 6s 收到 154 帧（25.6fps），ZRLE 解码正常；FeatureMessage（RFB 消息类型 41）需跳过，否则连接中断。
- 原 192.168.53.61 实验机离线，多屏工位与进入/退出总览恢复待现场复测。

## 实施结果

| 文件 | 内容 |
| --- | --- |
| `src-tauri/src/veyon/rfb.rs` | RFB 3.8 握手、VariantArray 编解码、KeyFile 认证、ServerInit、SetPixelFormat/SetEncodings、Raw/CopyRect/Hextile/ZRLE 解码、NewFBSize/LastRect/FeatureMessage 处理 |
| `src-tauri/src/veyon/stream.rs` | `StreamState`：连接 + 后台线程 + 最新脏区包围盒，`take_frame` 输出二进制头 |
| `src-tauri/src/veyon/poller.rs` | 移除 focus，新增 `set_paused`，推流期间暂停总览抓帧与全量状态扫描 |
| `src-tauri/src/commands/mod.rs`、`lib.rs` | 新增并注册 `veyon_stream_start/stop/poll/status` |
| `src/components/bigscreen/BigScreen.tsx`、`src/services/deviceService.ts`、`src/types/index.ts` | 推流接线、脏区绘制、FPS/错误提示与重试 |

## 风险

- 帧率上限约 40fps（服务端 25ms 节流），无法对标 Windows 远程桌面 60fps。
- 大面积变化时 ZRLE 解码 + IPC 数据量增大（首帧约 8MB），必要时可限制分辨率或脏区。
- 访问控制默认「未配置规则 → 允许」，若现场配置了规则可能被拒（错误需可读）。
- 被管端需放行 TCP `11100`；未导入公钥或 `Authentication/Method != 1` 会认证失败。

## TODO

- [x] 实现 RFB 握手、VariantArray 编解码、KeyFile 认证（本机实测通过）
- [x] ServerInit + 首帧 + 帧缓冲与脏区包围盒
- [x] Raw/CopyRect/Hextile/ZRLE 解码
- [x] 流线程 + 暂停总览 + 4 个 stream command
- [x] 前端 `BigScreen` 推流接线（无快照回退）
- [x] 本机帧率验证并更新文档（现场多屏工位待复测）
