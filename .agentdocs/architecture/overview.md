# 架构总览

## 项目目标

在一台 Windows 管理工作站上集中预览与管理局域网内 10 台以上直播电脑的桌面画面与在线状态，支持设备分组、搜索筛选、单机远程查看。复用 Veyon 原生能力（WebAPI 抓帧 + CLI 远程访问），不重复开发屏幕采集与远程桌面底层。

明确不做（首期边界）：100+ 台最终性能交付、OBS/直播伴侣状态检测、黑屏/冻结检测、AI 图像识别、云端服务、复杂权限。Veyon 连接状态不等同于直播软件运行状态，两者分别处理。

## 技术栈

| 层面 | 选型 | 说明 |
| --- | --- | --- |
| 桌面框架 | Tauri 2 | 跨进程（Rust 主进程 + WebView 渲染），体量小 |
| 渲染层 | React 18 + TypeScript + Vite | UI 与交互 |
| 样式/组件 | Tailwind CSS + shadcn/ui（Radix） | 深色专业设计系统 |
| 主进程 | Rust | 系统操作、网络、数据库、调度 |
| 本地存储 | SQLite（rusqlite 或 sqlx） | 设备/分组/配置/异常记录持久化 |
| 监控引擎 | Veyon 4.11.6 | WebAPI（HTTP 抓帧/状态）+ CLI（配置/服务/远程查看） |
| 包管理 | npm | 已安装；不引入 pnpm |

## 模块划分

| 模块 | 位置 | 职责 |
| --- | --- | --- |
| UI 层 | `src/`（React） | 页面、组件、设备卡片、网格、交互；只通过 IPC 与主进程通信 |
| 业务状态 | `src/stores/`、`src/services/` | 前端状态聚合、筛选、IPC 调用封装 |
| IPC 边界 | `src/types/` + `src-tauri/src/commands/` | Tauri commands 注册与 TS 类型镜像 |
| Veyon 适配层 | `src-tauri/src/veyon/` | WebAPI 客户端、CLI 调用器、连接与凭证管理 |
| 数据层 | `src-tauri/src/db/` | SQLite 连接、repository、迁移 |
| 调度 | `src-tauri/src/scheduler/` | 缩略图轮询、状态轮询、节流、不可见降频 |
| 配置 | `src-tauri/src/config/` | 设置读写、加密存储（私钥） |

跨模块调用必须有明确入口：渲染层 → IPC → 主进程 service → repository / veyon adapter。禁止渲染层直接访问 DB、网络或文件。

## 数据流

**桌面缩略图主链路（跨进程 + 跨网络）：**

1. 触发：前端进入监控总览 / 设置刷新间隔 → IPC `veyon:start_polling`
2. 主进程调度器按间隔对每台在线设备：
   - `GET http://<ip>:11080/api/v1/hoststate/<ip>`（无认证）→ 在线状态
   - 若需画面：先 `POST /authentication` 拿 `connection-uid`（缓存复用），再 `GET /framebuffer?format=jpeg&quality=&width=` 带 `Connection-Uid` 头
3. 主进程将状态变更写 `alerts` 表，将画面帧通过 Tauri **事件** `veyon://frame/<deviceId>` 下发前端（不高频 invoke）
4. 前端卡片订阅事件更新 `<img>`；不可见卡片由调度器降频或暂停

**设备 CRUD 链路：**

1. 前端 `invoke('device_create', {...})` → 主进程 command → `db/repository` 写 SQLite → 返回统一结构 `{ ok, data, error }`
2. 前端 store 更新 → UI 重渲染

**单机远程查看链路：**

1. 前端点击「远程查看」→ `invoke('veyon:remote_view', { ip })` → 主进程 `Command::new("veyon-cli").args(["remoteaccess","view", ip])` 启动原生窗口
2. 远程控制先弹授权确认，确认后才启动 `remoteaccess control`

## 关键目录

```
d:\veyon\
├── src\                  # React 前端
│   ├── components\       # 通用组件 + 设备卡片
│   ├── pages\            # dashboard / devices / groups / alerts / settings / device-detail
│   ├── stores\           # 前端状态（zustand 等）
│   ├── services\         # IPC 调用封装
│   ├── types\            # 与 Rust 镜像的 TS 类型
│   └── styles\           # Tailwind 入口与设计 token
├── src-tauri\src\        # Rust 主进程
│   ├── commands\         # Tauri command 注册
│   ├── db\               # SQLite repository
│   ├── veyon\            # Veyon 适配（webapi client + cli runner + auth）
│   ├── scheduler\        # 轮询调度
│   ├── config\           # 配置与加密存储
│   └── main.rs / lib.rs
├── .agentdocs\           # AI 知识库
├── .trae\specs\          # 规格与任务
└── docs\                 # 工程文档
```

## 外部依赖

| 名称 | 用途 | 失效影响 |
| --- | --- | --- |
| Veyon Service + WebAPI（客户端） | 桌面帧抓取、在线状态 | 设备显示离线/无画面，异常记入 alerts |
| `veyon-cli`（管理端） | 环境检测、服务状态、远程查看窗口、配置读写 | 相关功能不可用，UI 提示未安装 |
| AuthKeys 公私钥 | WebAPI 认证 | 无法获取真实画面与状态 |
| SQLite | 本地持久化 | 重启数据丢失（启动失败时降级为内存态需明确提示） |
