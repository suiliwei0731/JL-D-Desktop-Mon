# 界面层（React + TS）

## 页面结构

常驻主布局（`App.tsx` → `MainLayout`）：

- **左侧导航**：监控总览 / 设备管理 / 直播间分组 / 异常记录 / 系统设置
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
| `/settings` | 系统设置 |

单机监控不再有独立详情页：点击设备卡片的「单机监控」直接打开 Veyon 原生窗口。

## 代码组织

| 区块 | 位置 | 职责 |
| --- | --- | --- |
| 布局 | `src/components/layout/` | Sidebar / TopBar / StatusBar / MainLayout |
| 设备卡片 | `src/components/device/DeviceCard.tsx` | 单台设备缩略图卡片 |
| 多屏预览 | `src/components/device/ScreenFrame.tsx` | 按屏裁切 Veyon 整幅画面，识别屏幕数量 |
| 监控网格 | `src/pages/dashboard/DeviceGrid.tsx` | 网格布局、列数、筛选 |
| 页面 | `src/pages/*/` | 各页面容器组件 |
| 通用组件 | `src/components/ui/`（shadcn） | Button/Input/Dialog/Table 等 |
| 状态 | `src/stores/`（zustand） | 设备/分组/设置/筛选状态 |
| IPC 封装 | `src/services/` | `invoke` 封装 + 事件订阅 |
| 类型 | `src/types/` | 与 Rust 镜像的领域类型 |
| 样式 | `src/styles/` + `tailwind.config` | 设计 token 与全局样式 |

## 状态管理

前端 store（zustand）字段：

| 字段 | 含义 | 变更入口 |
| --- | --- | --- |
| `devices` | 设备列表（含 status） | `device_list` / 事件 `veyon://status` / 本地操作后刷新 |
| `groups` | 分组列表 | `group_list` |
| `settings` | 设置 | `settings_get/set` |
| `frames` | 当前页 deviceId → 最新画面 dataURL（切页清空释放） | 事件 `veyon://frame`；非当前页帧直接丢弃 |
| `activePageIds` | 当前页设备 ID 集合 | 总览分页/筛选变化 |
| `session` | 单机监控会话 `{ active, device_id }` | `device_session_status` / 事件 `veyon://session` |
| `filters` | 搜索词 / 分组 | UI 交互 |

设备状态机（Veyon 连接状态，非直播软件状态）：

```
unknown → checking → online
                 ↘ offline（灰）
online → connecting（黄）↔ online
online → error（红）→ reconnecting → online/offline
```

按钮禁用规则：设备离线时禁用「单机监控」；已有任一单机监控窗口时，总览卡片与设备表格的「单机监控」全部禁用（同一时间只允许一个窗口）。

## 关键流程

### 进入监控总览

1. 加载设备列表与设置 → 过滤后按每页 30 台分页。
2. 渲染当前页网格：卡片固定 260px 宽，`repeat(auto-fill, 260px)` 随窗口宽度自适应列数（不再提供手选列数）。
3. 调用 `veyon_set_view({ deviceIds: 当前页ID, statusInterval: 10 })`，主进程只抓当前页画面。
4. 订阅统一事件 `veyon://frame` / `veyon://status` / `veyon://session`，按 deviceId 更新对应卡片。
5. 切页：清空 `frames`（释放旧页位图）→ 上报新页 ID → 新页设备 ≤200ms 内出首帧。
6. 离开总览：上报空集合 + 30s 状态间隔，停止画面抓取；进入其他页先立即扫一遍状态。

失败处理：单设备获取失败仅该卡显示「无信号/异常」并写 alerts，不影响其它卡片。

### 单机监控（Veyon 原生窗口）

1. 卡片悬浮只显示一个「单机监控」按钮（不提供「查看详情」与并排的查看/控制按钮）；设备管理表格操作列同样只有一个图标按钮。
2. 点击 → `invoke('device_open_session', { deviceId })` → 主进程启动 `veyon-cli remoteaccess view <ip>`，弹出 Veyon 原生远程窗口。
3. 原生窗口初始为**查看**模式，窗口工具栏内可手动切换为**控制**；每次打开都是查看模式，关闭即结束，不保留模式状态。
4. 窗口打开期间：该卡片按钮显示「监控中」且禁用；其余卡片与表格按钮禁用并提示「已有单机监控窗口打开」。
5. 关闭窗口后主进程广播 `veyon://session { active:false }`，前端自动解锁。
6. 失败（离线 / 未配置私钥 / 启动失败）用 `window.alert` 提示错误文案。

### 多屏画面预览

- Veyon WebAPI `framebuffer` 返回的是**整块虚拟桌面**（主屏+副屏拼接的超宽图），不是单块屏幕。
- `ScreenFrame` 按整幅画面宽高比推算屏幕数量（16:9 为基准，四舍五入、上限 4 屏），再按等宽切分：
  - 监控卡片：固定 260px 宽、16:9，仅显示第 1 块屏（主屏），横向裁掉其余屏幕。
  - 多屏细节查看交给 Veyon 原生单机监控窗口（原生窗口能看到全部屏幕）。
- 已知限制：切分基于「各屏等宽、主屏在左」的常见布局；若个别机器主副屏位置相反或分辨率差异较大，需要再扩展精确几何来源。

## 本地持久化

| 键/文件 | 内容 | 写入时机 |
| --- | --- | --- |
| SQLite `devices/groups/settings/alerts` | 业务数据 | 主进程写入，前端通过 IPC 读取 |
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
