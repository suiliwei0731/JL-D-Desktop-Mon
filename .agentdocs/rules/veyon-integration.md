# Veyon 集成专项

改任何 Veyon 相关代码前必读。核心原则：**只复用 Veyon 官方支持的能力，不虚构 API，不改 Veyon 源码，不用模拟数据冒充真实功能。**

## 能力边界（白名单）

以下为已验证、允许使用的 Veyon 能力（溯源 `docs.veyon.io`，Veyon 4.11.6）：

- WebAPI HTTP：`/hoststate`（在线状态）、`/authentication`（连接/认证）、`/framebuffer`（桌面帧）、`/user`、`/session`、`/feature`
- CLI：`service`、`config`、`authkeys`、`networkobjects`、`remoteaccess view/control`、`feature`、`webapi runserver`、`plugin`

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
- 远程查看（`remoteaccess view`）启动独立 Veyon 原生窗口进程，工作台只监听其退出，不嵌入、不代理画面

## 单机监控（原生窗口）

- 命令：`veyon-cli remoteaccess view <ip>`；窗口初始为**查看**模式，工具栏内可手动切换为**控制**，关闭即结束（每次重新打开都是查看）
- 工作台不再提供「查看/控制」双模式并排按钮，也不嵌入画面；清晰度与流畅度由 Veyon 原生 VNC（RFB）传输保证
- 传 `VEYON_AUTH_KEY_NAME=<keyname>` 环境变量，让 CLI 直接定位 AuthKeys 私钥，避免依赖密钥目录遍历权限
- **前提**：当前 Windows 用户必须能读取 `%GLOBALAPPDATA%\keys\private\<keyname>\key`（默认仅管理员可读）。授权命令：`icacls "C:\ProgramData\Veyon\keys\private\teacher\key" /grant "<计算机名>\<用户名>:R"`；未授权时窗口会认证失败退出
- 同一时间只允许一个窗口：Rust `SessionState(Mutex<Option<i64>>)` 托管会话，重复打开返回 `SESSION_ACTIVE`；子进程 watcher 退出后清空并广播 `veyon://session`
- 每次打开写一条 `remote_view` 审计告警；窗口内切换控制无法感知，不另记

### 原生窗口已知限制（Veyon 4.11.6，无配置项可改）

- **工具栏自动隐藏**：窗口顶部工具栏是悬浮覆盖层，连接建立后几秒自动收起，鼠标移到窗口顶端才出现（`RemoteAccessWidgetToolBar` 的显隐动画在源码中硬编码）。无法做到「常驻且不遮挡画面」。
- **查看模式不显示远端光标**：Veyon 4.6 起有意在 view only 模式移除远端光标，避免渲染残影；切到控制模式后才显示光标并接管键鼠。
- **切换按钮语义**：按钮显示的是「将要切换到的模式」——查看模式下显示「远程控制」，控制模式下显示「仅查看」。
- **本机回环**：本机查看只适合观察；本机控制会向本机会话回注输入，无实际意义，且原生窗口内无法禁用该按钮。
- 以上行为若必须修改，只能维护 Veyon 分支并替换全部客户端，与「不修改 Veyon 核心源码」约束冲突，需单独决策。

## 环境检测项

`veyon_detect` 返回：Veyon 是否已安装、安装路径、`veyon-cli` 是否可用、Veyon Service 状态（`service status`）、WebAPI 插件是否安装、WebAPI 是否启用及端口。未安装时返回明确「未安装」，不崩溃。

## 客户端部署步骤（运维执行）

离线一键包：`deploy/veyon-client/`（Veyon 官方安装包 + 公钥 + `install-client.bat` + `README.txt`），U 盘拷到目标机以管理员运行 bat 即可。脚本等价于以下步骤：

1. 静默安装 Veyon 4.11.6：`setup.exe /S /NoMaster`
2. 配置 WebAPI：`veyon-cli config set WebAPI/HttpServerEnabled true`；`WebAPI/HttpServerPort 11080`
3. **配置认证方式**：`veyon-cli config set Authentication/Method 1`（KeyFile；漏配会导致认证被拒）
4. 客户端导入公钥：`authkeys delete teacher/public`（忽略失败）→ `authkeys import teacher/public <file>`，保证脚本可重复执行
5. 重启服务：`veyon-cli service register` + `service stop` + `service start`
6. 防火墙放行入站 TCP 11080（规则名 `LiveMon Veyon WebAPI`）
7. 管理端生成密钥对：`authkeys create teacher`，导出 `teacher/public`（分发到客户端）与 `teacher/private`（只留在管理端，填入「系统设置 → AuthKeys 私钥」，DPAPI 加密落盘）
8. 管理端工作台「环境检测」确认 Service 与 WebAPI 状态

## 错误处理与降级

- WebAPI 不可达 → 设备 offline/error，写 alert，不影响其它设备
- 认证失败 → 重试有限次数后标记 error，提示检查密钥/网络
- 画面获取失败（FramebufferNotAvailable 等）→ 卡片显示上次成功帧 +「获取失败」角标，写 alert
- 所有降级必须在 UI 有明确反馈，不静默失败
