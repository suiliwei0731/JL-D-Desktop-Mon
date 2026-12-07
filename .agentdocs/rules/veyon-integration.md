# Veyon 集成专项

改任何 Veyon 相关代码前必读。核心原则：**只复用 Veyon 官方支持的能力，不虚构 API，不改 Veyon 源码，不用模拟数据冒充真实功能。**

## 能力边界（白名单）

以下为已验证、允许使用的 Veyon 能力（溯源 `docs.veyon.io`，Veyon 4.11.6）：

- WebAPI HTTP：`/hoststate`（在线状态）、`/authentication`（连接/认证）、`/framebuffer`（桌面帧）、`/user`、`/session`、`/feature`
- RFB `11100`：单机大屏推流（Veyon security type 40 / KeyFile 认证，解码 ZRLE/Hextile/CopyRect/Raw，只看不控）
- CLI：`service`、`config`、`authkeys`、`networkobjects`、`feature`、`webapi runserver`、`plugin`（`remoteaccess view/control` 原生窗口已不再使用，单机查看改用应用内大屏，见 ADR-003）

**禁止**：
- 假设 Veyon 存在未在官方文档出现的 HTTP API 或 SDK
- 直接修改 Veyon 源码或 fork 后改核心
- 用截图轮询、窗口嵌入（SetParent 等）替代 WebAPI 抓帧——除非 ADR 重新评估
- 用静态图片/动画冒充真实桌面缩略图交付

## 缩略图方案（见 ADR-001）

- 桌面缩略图 = WebAPI `GET /framebuffer?format=jpeg&quality=75&width=1920`，带 `Connection-Uid` 头；每 5s 一轮、各设备并发抓取
- `framebuffer` 返回整块虚拟桌面（多屏拼接的超宽图）；卡片用 `ScreenFrame` 按宽高比裁出主屏，单屏设备宽度即原生宽度
- 首期 Local 模式：每客户端启用 WebAPI（`WebAPI/HttpServerEnabled=true`，默认端口 11080），管理端直连
- 100+ 规模化时评估 Proxy 模式（管理端 `veyon-cli webapi runserver`）

## 连接与认证

- 先 `POST /authentication` 拿 `connection-uid`，**缓存复用**；默认 3h 过期、60s 空闲断开
- 失效（401/超时）自动重新认证；连续失败标记设备 error 并写 alert
- 单主机连接上限默认 32，管理端每台设备保持 1 条连接即可，不超用
- 首期认证用 **AuthKeys**（UUID `0c69b301-...`，凭据 `{keyname, keydata(PEM 私钥)}`）
- **服务端必须配置 `Authentication/Method=1`**（枚举：0=Logon，1=KeyFile）。保持默认 0 时 WebAPI 认证返回 code 5 `Authentication method not offered by server`
- 认证成功后的首帧常返回 503（`Framebuffer not yet available`），抓帧需短重试（约 600ms × 2），否则每次启动都会误报 `frame_failed`

## 凭证安全（硬约束）

- 私钥（`keydata`）只存主进程加密配置，**不下发渲染层**
- `connection-uid`、私钥、密码**不得写入日志**
- HTTP 明文首期可接受（可信 LAN）；跨网段/高安全场景启用 HTTPS 或 Proxy

## CLI 调用规范

- 用 `std::process::Command`，参数走数组形式（`args([...])`），**禁止字符串拼接**防注入
- host/IP 参数先校验格式（IPv4 正则或主机名白名单）
- 捕获退出码 + stdout + stderr；非 0 退出映射为错误并提示
- `veyon-cli` 路径探测顺序：PATH → 注册表卸载项 → 默认安装目录 `C:\Program Files\Veyon`
- 不再调用 `remoteaccess view/control` 启动原生窗口；单机查看由应用内大屏 canvas 直接渲染 WebAPI 帧完成，不嵌入、不代理外部进程

## 大屏查看模式（应用内覆盖层 + VNC 推流，见 ADR-003）

已移除 `veyon-cli remoteaccess` 原生窗口；单机查看改为应用内大屏覆盖层（`src/components/bigscreen/BigScreen.tsx`），画面由 VNC/RFB 推流提供：

- 入口：总览 / 设备管理点「大屏查看」→ 全屏覆盖层；退出（按钮 / ESC）回到原页面。
- 推流：进入时 `veyon_stream_start(deviceId)`，主进程连接被管端 `11100`，完成 security type 40 的 KeyFile 认证（RSA PKCS#1 v1.5 + SHA-512 签 128 字节挑战），请求 32bpp/depth24/小端像素格式，按 ZRLE → Hextile → CopyRect → Raw 解码；退出 `veyon_stream_stop`。期间 poller 暂停总览抓帧与全量状态扫描。
- 帧传输：前端循环 `veyon_stream_poll`（8ms）拉二进制脏区，直接 `putImageData` 到离屏 canvas；可见 canvas 以设备原始分辨率做全部屏/单屏裁切与缩放绘制。
- 渲染交互：「全部屏幕」contain 完整显示合并大图（不裁切）；「单屏」= 点击画面位置以该点为中心放大（默认 2x，可滚轮缩放 1–4x、拖拽平移），「全部屏幕」复位。
- 指标：底部状态条显示推流模式、FPS、分辨率；FPS 按到达的脏区批次计数，静止画面服务端不推送会显示 0。
- 截屏：`canvas.toBlob('image/png')` → `media_save_png` 写桌面，文件名 `{设备}_{yyyyMMdd_HHmmss}.png`。
- 录屏：`canvas.captureStream()` + `MediaRecorder`（只接受 MP4，探测 `video/mp4;codecs=avc1.42E01E` → `avc1` → `video/mp4`，都不支持则报错提示升级 WebView2）→ `media_save_mp4` 写桌面，文件名 `{设备}_{yyyyMMdd_HHmmss}.mp4`。
- **只看不控**：大屏模式不发送任何输入事件；如需控制须另行决策（会触碰「不修改 Veyon 核心」约束）。
- 帧率上限：UltraVNC 服务端默认 `MaxCPU=100` 时 `MIN_UPDATE_INTERVAL=25ms`，理论约 40fps；实测持续画面变化约 25fps。60fps 在不修改被管端的前提下不可达。
- 事实前提：`MultiMonitorSupport` 默认 true，推流返回全部显示器合并的虚拟桌面，无枚举显示器接口 → 单屏采用点击定位放大。

## 环境检测项

`veyon_detect` 返回：Veyon 是否已安装、安装路径、`veyon-cli` 是否可用、Veyon Service 状态（`service status`）、WebAPI 插件是否安装、WebAPI 是否启用及端口。未安装时返回明确「未安装」，不崩溃。

## 客户端部署步骤（运维执行）

离线一键包：`deploy/veyon-client/`（Veyon 官方安装包 + 公钥 + `install-client.bat` + `README.txt`），U 盘拷到目标机以管理员运行 bat 即可。脚本等价于以下步骤：

1. 静默安装 Veyon 4.11.6：`setup.exe /S /NoMaster`
2. 配置 WebAPI：`veyon-cli config set WebAPI/HttpServerEnabled true`；`WebAPI/HttpServerPort 11080`
3. **配置认证方式**：`veyon-cli config set Authentication/Method 1`（KeyFile；漏配会导致认证被拒）
4. 客户端导入公钥：`authkeys delete teacher/public`（忽略失败）→ `authkeys import teacher/public <file>`，保证脚本可重复执行
5. 重启服务：`veyon-cli service register` + `service stop` + `service start`
6. 防火墙放行入站 TCP 11080（WebAPI）与 TCP 11100（单机大屏 RFB 推流）
7. 管理端生成密钥对：`authkeys create teacher`，导出 `teacher/public`（分发到客户端）与 `teacher/private`（只留在管理端，填入「系统设置 → AuthKeys 私钥」，DPAPI 加密落盘）
8. 管理端工作台「环境检测」确认 Service 与 WebAPI 状态

## 错误处理与降级

- WebAPI 不可达 → 设备 offline/error，写 alert，不影响其它设备
- 认证失败 → 重试有限次数后标记 error，提示检查密钥/网络
- 画面获取失败（FramebufferNotAvailable 等）→ 卡片显示上次成功帧 +「获取失败」角标，写 alert
- 所有降级必须在 UI 有明确反馈，不静默失败
