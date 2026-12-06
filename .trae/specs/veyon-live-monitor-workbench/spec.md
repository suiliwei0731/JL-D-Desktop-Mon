# Veyon 直播间设备集中监控工作台 - 产品需求文档（首期）

## Overview
- **Summary**: 基于 Veyon 4.11.6 构建一套 Windows 桌面端局域网设备集中监控工作台，以多设备桌面缩略图网格为核心，提供设备管理、直播间分组、在线状态监控与单机远程查看能力。
- **Purpose**: 让直播间运维人员在一台管理工作站上集中查看 10 台以上（首期目标）直播电脑的桌面画面与在线状态，快速定位异常设备；复用 Veyon 原生能力，不重复造屏幕采集与远程桌面底层。
- **Target Users**: 直播间运维人员、技术支持人员（在管理端 Windows 工作站上使用）。

## Goals
- 交付一个可在 Windows 上正常运行的桌面端工作台（Tauri 2）。
- 深色专业风格 UI，含左侧导航、顶部状态栏、中央监控网格、底部信息栏。
- 监控总览：多设备桌面缩略图网格（3–6 列自适应）、在线/离线/异常状态、搜索与分组筛选、点击进入单机详情。
- 设备管理：手动增删改、IP/主机名/备注、分组归属、CSV 导入导出、连接测试。
- 直播间分组：分组 CRUD、设备移动、分组筛选。
- SQLite 本地持久化：设备、分组、配置。
- Veyon 集成：安装检测、Service 状态检测、通过 WebAPI 获取真实桌面缩略图与在线状态、通过 CLI 启动单机远程查看窗口。
- 首期用真实设备验证：≥10 台 Windows 设备接入并展示桌面画面与状态。

## Non-Goals（首期不做）
- 100–200 台同时监控的最终性能交付（仅预留架构，压测报告留到后续阶段）。
- OBS / 直播伴侣运行状态检测、黑屏检测、画面冻结检测、异常告警（需自研采集，非 Veyon 能力，后续阶段）。
- AI 图像识别、直播内容分析、自动控制直播软件。
- 云端服务器、复杂权限/多用户管理。
- 把 Veyon Master 窗口嵌入工作台（无官方支持路径）。
- 修改 Veyon 核心源码。

## Background & Context
- 需求基线：`d:\veyon\起项.md`（项目启动 V1.0 规格）。
- 工程审计：`d:\veyon\docs\SKILLS_AUDIT.md`（已确认项目未初始化、Rust/Veyon 未安装、Veyon WebAPI 集成路径官方支持）。
- 参考架构：`d:\veyon\project-template\.agentdocs`（用户提供的知识库骨架，本项目将复用其 `.agentdocs` 组织）。
- 关键技术验证（已溯源官方文档）：
  - Veyon 4.5+ WebAPI：`GET /api/v1/framebuffer`（桌面帧）、`GET /api/v1/hoststate/<HOST>`（在线状态）、`POST /api/v1/authentication/<HOST>`（获取 connection-uid）。
  - Veyon CLI（`veyon-cli`）：`config`、`service`、`remoteaccess view/control`、`authkeys`、`networkobjects`、`webapi runserver`。
  - 当前稳定版 Veyon 4.11.6（2026-11-27）。
- 环境现状（2026-12-06 探测）：Windows 11 + Node v24.19.0 + npm 11.17.0 + Git 2.55 已就绪；**Rust / cargo / Tauri CLI 未安装**（编译阻塞）；**Veyon 未安装**（集成阻塞）。

## Functional Requirements
- **FR-1 项目脚手架**: 初始化 Tauri 2 + React + TypeScript + Tailwind 项目，可在 Windows 启动（`npm run tauri dev`）。
- **FR-2 知识库骨架**: 复用 `project-template` 在项目根建立 `.agentdocs/` 与 `AGENTS.md`，填充真实技术栈与约定（含 Veyon 集成、IPC、UI 规则等）。
- **FR-3 主界面布局**: 左侧导航（监控总览/设备管理/直播间分组/异常记录/系统设置）、顶部状态栏（总数/在线/离线/异常/搜索/刷新）、中央内容区、底部信息栏（当前显示数/在线数/更新时间/连接状态）。
- **FR-4 监控总览**: 设备卡片网格（缩略图、设备名、IP、状态、所属分组、最后更新时间）；3/4/5/6 列切换与自适应；按名称搜索、按分组与在线状态筛选；点击卡片进入单机详情。
- **FR-5 单机详情**: 大尺寸桌面画面、设备信息、远程查看入口、远程控制入口（控制需明确授权提示）。
- **FR-6 设备管理**: 设备增删改（device_name/hostname/ip_address/group_id/remark）、列表展示、CSV 导入导出、连接测试。
- **FR-7 直播间分组**: 分组增删改、设备移动到分组、按分组筛选。
- **FR-8 异常记录（基础）**: 记录设备离线、连接失败、画面获取失败、服务异常（首期仅落库与列表展示，不含直播软件异常）。
- **FR-9 系统设置**: Veyon 安装路径、WebAPI 端口、刷新间隔、缩略图画质/尺寸、默认网格列数；配置持久化。
- **FR-10 SQLite 持久化**: 设备、分组、配置、异常记录落盘，重启不丢失。
- **FR-11 Veyon 环境检测**: 检测 Veyon 是否安装、安装路径、`veyon-cli` 可用性、Veyon Service 状态（运行/停止）、WebAPI 是否启用。
- **FR-12 真实桌面缩略图**: 通过 Veyon WebAPI `/framebuffer` 抓取真实桌面帧并在网格渲染（非模拟图）；可配置刷新间隔与画质。
- **FR-13 真实在线状态**: 通过 WebAPI `/hoststate` 获取设备在线/离线，状态用四色（绿/灰/黄/红）区分。
- **FR-14 单机远程查看**: 通过 `veyon-cli remoteaccess view <ip>` 打开 Veyon 原生实时查看窗口。
- **FR-15 连接生命周期**: 管理 WebAPI `connection-uid` 的获取、续约、失效重连；空闲/过期自动恢复。
- **FR-16 凭证安全**: AuthKeys 私钥仅存于主进程，不下发渲染进程，日志脱敏。

## Non-Functional Requirements
- **NFR-1 视觉**: 深色专业工作台风格（参考 OBS/NVR/企业运维），无多余渐变/玻璃拟态/装饰卡片；状态色统一；1920×1080 及以上自适应。
- **NFR-2 性能（首期）**: 10 台设备同时监控时管理端 UI 不卡顿、缩略图按配置间隔稳定刷新；不可见/最小化卡片降低刷新频率。
- **NFR-3 稳定性**: 单台设备断网/停服不导致整个工作台崩溃；异常被捕获并记入异常记录。
- **NFR-4 分层**: UI / 业务 / Veyon 适配 / 数据 四层分离；渲染进程不直接发网络请求、不直接读写文件、不持有私钥。
- **NFR-5 可维护性**: TypeScript 严格类型；Rust 通过 clippy/fmt；模块边界清晰；无大量 `any`；无吞异常；无未说明硬编码。
- **NFR-6 兼容性**: Windows 10/11 64 位；不依赖云端。

## Constraints
- **Technical**: 必须用 Tauri 2（不擅自换技术栈）；必须复用 Veyon 原生能力，不虚构 Veyon API、不修改 Veyon 源码；缩略图必须来自真实设备，禁止用模拟图冒充交付。
- **Business**: 首期只交付基础工作台；Veyon 连接状态不等同于直播软件运行状态，两者分别处理。
- **Dependencies**: Rust 工具链（rustc/cargo）、Tauri CLI、Veyon 4.11.6（管理端 + 客户端）需在编译/验证前安装到位。

## Assumptions
- 管理端与被管端在同一可信局域网（有线），首期 WebAPI 可用 HTTP 明文（不强制 HTTPS）。
- 首期采用 WebAPI **Local 模式**（每客户端启用 WebAPI，管理端直连各机），端口默认 11080；100+ 规模化时再评估 Proxy 模式（该决策写 ADR）。
- 认证首期用 AuthKeys（全版本支持），私钥由管理端生成并分发公钥到客户端。
- UI 组件库采用 **shadcn/ui（Radix + Tailwind）** 作为基础，叠加自定义深色设计 token（可在审批时调整为纯自定义组件）。
- 包管理器用 npm（已安装），不引入 pnpm。

## Acceptance Criteria

### AC-1: 桌面端可启动运行
- **Type**: `rule`
- **Given**: Rust 与项目依赖已安装
- **When**: 执行 `npm run tauri dev`
- **Then**: 桌面窗口正常打开，显示工作台主界面，无崩溃
- **Pass Condition**: 窗口成功启动并渲染主布局
- **Evidence**: 启动命令成功退出码 + 窗口截图/运行日志

### AC-2: 深色专业工作台 UI
- **Type**: `rubric`
- **Dimension**: 视觉专业度与一致性
- **Scale**: 1-5
- **Anchors**: 1 = 白底/默认样式、明显 AI 生成感；3 = 深色但样式杂乱、状态色不统一；5 = 深色专业风、布局与 OBS/NVR 同档、状态色/间距/图标统一、无多余装饰
- **Pass Threshold**: >= 4
- **Evidence**: 主界面截图 + 设计 token 定义文件

### AC-3: 监控总览网格
- **Type**: `rule`
- **Given**: 已有登记设备
- **When**: 进入监控总览
- **Then**: 设备以网格展示，每卡含缩略图/名称/IP/状态/分组/更新时间；支持 3–6 列切换与搜索/分组/状态筛选；点击卡片打开单机详情
- **Pass Condition**: 上述元素与交互全部可用
- **Evidence**: 操作录屏或截图序列

### AC-4: 设备与分组管理
- **Type**: `rule`
- **Given**: 工作台运行中
- **When**: 在设备管理/分组页增删改设备与分组、移动设备、CSV 导入导出
- **Then**: 操作生效且重启后数据仍在
- **Pass Condition**: CRUD + 导入导出 + 持久化均通过
- **Evidence**: 操作序列 + 重启后数据校验

### AC-5: SQLite 持久化
- **Type**: `rule`
- **Given**: 已添加设备/分组/配置
- **When**: 关闭并重启应用
- **Then**: 设备、分组、配置、异常记录均被保留
- **Pass Condition**: 重启后数据与关闭前一致
- **Evidence**: 重启前后数据对比

### AC-6: Veyon 环境与服务检测
- **Type**: `rule`
- **Given**: 管理端已安装 Veyon 4.11.6
- **When**: 触发环境检测
- **Then**: 正确报告 Veyon 安装路径、veyon-cli 可用性、Service 运行状态、WebAPI 启用状态
- **Pass Condition**: 检测结果与实际一致
- **Evidence**: 检测输出与系统实际状态对照

### AC-7: 真实桌面缩略图
- **Type**: `rule`
- **Given**: ≥1 台客户端已安装 Veyon Service 并启用 WebAPI、AuthKeys 已配置
- **When**: 在监控总览查看该设备卡片
- **Then**: 卡片显示该客户端**真实桌面画面**，按配置间隔刷新（非静态占位图）
- **Pass Condition**: 画面随客户端真实桌面变化而更新
- **Evidence**: 客户端操作桌面，管理端缩略图同步变化的录屏

### AC-8: 真实在线状态
- **Type**: `rule`
- **Given**: 客户端在线
- **When**: 断开客户端网络/停止 Veyon Service
- **Then**: 管理端该设备状态在合理时间内变为离线（灰）/异常（红/黄），恢复后回到在线（绿）
- **Pass Condition**: 状态变化正确且可恢复
- **Evidence**: 断网/恢复操作的状态变化截图

### AC-9: 单机远程查看
- **Type**: `rule`
- **Given**: 设备在线且认证正常
- **When**: 在单机详情点击「远程查看」
- **Then**: 打开 Veyon 原生实时查看窗口，显示该设备实时桌面
- **Pass Condition**: Veyon 远程查看窗口成功打开并实时显示
- **Evidence**: 远程查看窗口截图

### AC-10: 异常隔离与记录
- **Type**: `rule`
- **Given**: 某设备断网或 WebAPI 不可达
- **When**: 工作台持续运行
- **Then**: 仅该设备显示异常，其余设备不受影响；异常被记入异常记录列表
- **Pass Condition**: 无全局崩溃 + 异常记录可查
- **Evidence**: 断网一台后其余设备正常 + 异常记录条目

### AC-11: 架构分层与凭证安全
- **Type**: `rule`
- **Given**: 代码已实现
- **When**: 审查代码结构
- **Then**: 渲染进程无直接网络/文件/私钥访问；Veyon 调用集中在适配层；IPC 命令命名统一；私钥不出现在渲染层与日志
- **Pass Condition**: 分层与安全约束在代码中可验证
- **Evidence**: 代码审查结论（文件路径 + 关键行）

### AC-12: 首期真实设备规模
- **Type**: `rule`
- **Given**: 部署环境就绪
- **When**: 接入 ≥10 台真实 Windows 设备
- **Then**: 全部设备可在工作台展示桌面画面与在线状态，UI 不卡顿
- **Pass Condition**: 10 台真实设备同时展示正常
- **Evidence**: 10 台设备同屏截图 + 运行时长记录

## Open Questions
- [ ] Rust 工具链安装：是否由我引导你安装（rustup），还是你已自行安装？（编译前置）
- [ ] Veyon 安装：管理端与 ≥1 台客户端的 Veyon 4.11.6 安装与 AuthKeys 配置由谁完成？（真实设备验证前置）
- [ ] UI 组件库：是否同意采用 shadcn/ui（Radix + Tailwind）？还是偏好纯自定义轻量组件？
- [ ] WebAPI 模式：首期是否确认 Local 模式（每客户端启用 WebAPI，HTTP 明文）？Proxy 模式留待规模化评估。
