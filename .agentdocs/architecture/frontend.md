# 界面层（React + TS）

## 页面结构

登录门禁（`App.tsx` → `useAuthStore`）→ 常驻主布局（`MainLayout`）：

- **登录页**：自动发现固定管理机、管理员登录、首次登录改密；初始账号密码只在独立管理机初始化界面显示，控制台不提供“启动认证服务”。
- **左侧导航**：监控总览 / 设备管理 / 直播间分组 / 异常记录 / 管理员账号 / 系统设置
- **用户区**：当前账号、认证服务器地址与退出登录；退出或被踢后清空监控数据并回到登录页。
- **顶部状态栏**：工作台名、设备总数、在线数、离线数、异常数、搜索框、刷新按钮
- **中央路由出口**：当前页面内容
- **底部信息栏**：当前显示设备数、在线数、数据更新时间、连接状态

路由：

| 路径 | 页面 |
| --- | --- |
| `/` | 监控总览（Dashboard） |
| `/devices` | 设备管理 |
| `/groups` | 直播间分组 |
| `/alerts` | 异常记录 |
| `/accounts` | 管理员账号（查看、重置其他账号密码、启用/停用其他账号） |
| `/settings` | 系统设置 |

单机监控不再有独立详情页：点击设备卡片的「大屏查看」直接打开应用内全屏覆盖层，画面来自 VNC/RFB 推流。

## 代码组织

| 区块 | 位置 | 职责 |
| --- | --- | --- |
| 认证页面 | `src/pages/Login.tsx`、`src/pages/Accounts.tsx` | 管理机发现、登录/首次改密与管理员账号管理 |
| 布局 | `src/components/layout/` | Sidebar / TopBar / StatusBar / MainLayout |
| 设备卡片 | `src/components/device/DeviceCard.tsx` | 单台设备缩略图卡片，含「大屏查看」入口 |
| 大屏查看 | `src/components/bigscreen/BigScreen.tsx` | 应用内覆盖层：canvas 渲染帧、全部屏/单屏放大、截屏、录屏 |
| 多屏预览 | `src/components/device/ScreenFrame.tsx` | 按屏裁切 Veyon 整幅画面，识别屏幕数量 |
| 监控网格 | `src/pages/dashboard/DeviceGrid.tsx` | 网格布局、列数、筛选 |
| 页面 | `src/pages/*/` | 各页面容器组件 |
| 通用组件 | `src/components/ui/`（shadcn） | Button/Input/Dialog/Table 等 |
| 状态 | `src/stores/`（zustand） | 设备/分组/设置/筛选状态 |
| IPC 封装 | `src/services/` | `invoke` 封装 + 事件订阅 |
| 类型 | `src/types/` | 与 Rust 镜像的领域类型 |
| 样式 | `src/styles/` + `tailwind.config` | 设计 token 与全局样式 |

## 状态管理

前端认证 store（`useAuthStore`）只持有 `initialized/session/notice/busy`。`session` 仅包含用户名和服务器地址；密码与会话令牌不持久化，令牌不进入渲染进程。

监控 store（zustand）字段：

| 字段 | 含义 | 变更入口 |
| --- | --- | --- |
| `devices` | 管理机设备缓存（含本地 Veyon status） | 同步快照/增量 / 事件 `veyon://status` |
| `groups` | 管理机分组缓存 | 同步快照/增量 |
| `settings` | 设置 | `settings_get/set` |
| `frames` | 当前页 deviceId → 最新画面 dataURL（切页清空释放） | 事件 `veyon://frame`；非当前页帧直接丢弃 |
| `activePageIds` | 当前页设备 ID 集合 | 总览分页/筛选变化 |
| `bigscreenDeviceId` | 当前大屏查看的设备 ID（null=未进入） | UI `enterBigScreen` / `exitBigScreen`；大屏组件进入时调 `veyon_stream_start`、退出调 `veyon_stream_stop`（推流帧不进 store，直接画到 canvas） |
| `filters` | 搜索词 / 分组 | UI 交互 |

设备状态机（Veyon 连接状态，非直播软件状态）：

```
unknown → checking → online
                 ↘ offline（灰）
online → connecting（黄）↔ online
online → error（红）→ reconnecting → online/offline
```

按钮禁用规则：设备离线时禁用「大屏查看」；大屏覆盖层打开期间主界面不可操作，退出后恢复。

## 关键流程

### 登录、单端替换与退出

1. 应用启动先调用 `auth_session_get`；没有 Rust 内存会话时只显示登录页，不挂载监控布局。
2. 登录时由 Rust 通过 UDP 自动发现固定管理机并校验 `server_id`/协议版本；发现多个不同管理机时显示错误，不随机选择。
3. 登录或首次改密成功后，`useAuthStore` 保存公开会话信息，主进程启动轮询，前端才加载设备并订阅监控事件。
4. 主进程心跳发现会话被替换、过期或停用后发出 `auth://expired`；前端清空 devices/frames/bigscreen 等状态并回到登录页。
5. 退出登录同样清空监控状态。账号管理页重置或停用其他账号后，目标端通过心跳失效。

### 设备配置同步

1. 登录后读取本地缓存版本；无缓存或日志断档时先恢复快照，再向管理机补增量。
2. 新增、删除、修改、移动和 Agent JSON 导入均提交管理机，前端不生成权威 ID 或版本。
3. 每 10 秒按 `since_version` 请求增量，无更新时不改写版本。
4. `VERSION_CONFLICT` 提示刷新后重试，不能自动覆盖他人修改。
5. COS 配置和归档状态只在管理机 UI，控制台不显示云密钥。

### 进入监控总览

1. 加载设备列表与设置 → 过滤后按每页 30 台分页。
2. 渲染当前页网格：卡片固定 260px 宽，`repeat(auto-fill, 260px)` 随窗口宽度自适应列数（不再提供手选列数）。
3. 调用 `veyon_set_view({ deviceIds: 当前页ID, statusInterval: 10 })`，主进程只抓当前页画面。
4. 订阅统一事件 `veyon://frame` / `veyon://status`，按 deviceId 更新对应卡片。
5. 切页：清空 `frames`（释放旧页位图）→ 上报新页 ID → 新页设备 ≤200ms 内出首帧。
6. 离开总览：上报空集合 + 30s 状态间隔，停止画面抓取；进入其他页先立即扫一遍状态。

失败处理：单设备获取失败仅该卡显示「无信号/异常」并写 alerts，不影响其它卡片。

### 单机大屏（VNC/RFB 推流）

1. 入口：总览 / 设备管理点「大屏查看」→ 全屏覆盖层；退出（按钮 / ESC）回到原页面。
2. 进入时调 `veyon_stream_start(deviceId)`，主进程连接被管端 `11100` 完成 Veyon KeyFile 认证并返回原始分辨率；同时暂停总览抓帧与全量状态扫描。
3. 拉帧：前端循环 `invoke('veyon_stream_poll')`（间隔 8ms），返回二进制 `[seq,x,y,w,h,fbW,fbH,RGBA]`；仅把脏区 `putImageData` 到离屏 canvas，可见 canvas 再做全部屏/单屏裁切与缩放绘制。
4. 指标：底部状态条显示推流模式、FPS、分辨率；帧率由实际到达的脏区批次计数（静止画面服务端不推送，FPS 会显示 0，属正常）。
5. 退出：`veyon_stream_stop` 停止推流线程并恢复总览；推流线程异常退出时前端每秒巡检 `veyon_stream_status`，提示错误并提供「重试推流」。
6. 只看不控：大屏不发送任何输入事件；不修改 Veyon 源码、不在被管机安装软件。

### 多屏画面预览

- Veyon WebAPI `framebuffer` 返回的是**整块虚拟桌面**（主屏+副屏拼接的超宽图），不是单块屏幕。
- `ScreenFrame` 按整幅画面宽高比推算屏幕数量（16:9 为基准，四舍五入、上限 4 屏），再按等宽切分：
  - 监控卡片：固定 260px 宽、16:9，仅显示第 1 块屏（主屏），横向裁掉其余屏幕。
  - 多屏细节查看交给单机大屏覆盖层（VNC 推流返回全部显示器的合并画面）。
- 已知限制：切分基于「各屏等宽、主屏在左」的常见布局；若个别机器主副屏位置相反或分辨率差异较大，需要再扩展精确几何来源。

## 本地持久化

| 键/文件 | 内容 | 写入时机 |
| --- | --- | --- |
| 控制台 SQLite `devices/groups` | 管理机权威数据的本地缓存和同步版本 | 快照/增量应用；业务写入提交管理机 |
| 控制台 SQLite `settings/alerts` | 本机设置与 Veyon 异常 | 控制台主进程读写 |
| 管理机 SQLite `admin_accounts` | 账号哈希、启用状态、当前会话哈希 | 仅固定管理机读写，不下发无关客户端 |
| 前端内存 | 当前用户名、服务器地址、一次性初始密码展示 | 登录/账号操作；不写 localStorage/sessionStorage |
| （前端不直接写本地文件） | — | — |

前端不直接读写本地存储；所有持久化经主进程。

## 构建

- `src/` 由 Vite 构建为 `dist/`，Tauri 打包进安装包。
- 改动前端热更新（`tauri dev`）；改动 Rust 需重启。

## 约定

- 新增页面须在路由登记、左侧导航（如需要）登记。
- 前端**禁止**直接 `fetch` 网络、`fs` 读写、访问私钥 —— 一律走 IPC。
- 样式遵循 `rules/ui-design.md`：统一使用设计 token 与状态色，不散落硬编码颜色。
- 缩略图 `<img>` 用 dataURL/objectURL，及时释放避免内存泄漏（设备多时尤甚）。
