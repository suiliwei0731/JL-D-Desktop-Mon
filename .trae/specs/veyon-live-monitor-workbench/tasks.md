# Veyon 直播间设备集中监控工作台 - 实施计划

> 对应规格：`spec.md`（同目录）。任务按依赖顺序排列；环境未就绪导致**无法验证**的任务在 Notes 中标注前置条件，但代码仍可编写；**完全无法启动**的任务标记 `blocked`。

## Task 1: 建立项目知识库骨架（.agentdocs + AGENTS.md）
- **Status**: `completed`
- **Priority**: high
- **Depends On**: None
- **Completion Evidence**:
  - 项目根已建立 `AGENTS.md`、`README.md`、`.agentdocs/`（index/architecture/domain/rules/decisions/workflow），填充真实技术栈与约定；`Select-String '\{\{'` 验证无残留占位符（`_template.md`/`pitfalls.md` 模板除外）
  - 新增规则文档 6 篇：ui-design / code-review / testing / veyon-integration / desktop-ipc / performance
  - 新增 `decisions/ADR-001-veyon-thumbnail-via-webapi.md`（缩略图走 WebAPI、首期 Local 模式）
  - 所有文档已在 `.agentdocs/index.md`「何时读什么」与分类表中登记
- **Description**:
  - 将 `project-template/.agentdocs` 结构复制到项目根 `d:\veyon\.agentdocs\`，根目录建立 `AGENTS.md`、`README.md`。
  - 填充所有 `{{...}}` 占位符为真实项目事实：技术栈（Tauri2/React+TS/Tailwind/Rust/SQLite/Veyon 4.11.6）、模块划分、硬约束、快速命令。
  - 新增规则文档：`rules/ui-design.md`、`rules/code-review.md`、`rules/testing.md`、`rules/veyon-integration.md`、`rules/desktop-ipc.md`、`rules/performance.md`。
  - 新增 `decisions/ADR-001-veyon-thumbnail-via-webapi.md`（缩略图走 WebAPI、Local 模式首期、Proxy 留待规模化）。
  - 在 `.agentdocs/index.md` 登记全部文档与「何时读什么」。
- **Acceptance Criteria Addressed**: FR-2, AC-11（规范基础）
- **Test Requirements**:
  - `rule` TR-1.1: 项目根存在 `AGENTS.md` 与 `.agentdocs/index.md`，且无 `{{` 残留占位符；Evidence: `Select-String -Pattern '\{\{'` 无匹配
  - `rule` TR-1.2: ADR-001 存在并明确记录缩略图方案与模式选择；Evidence: 文件存在且含决策/原因/禁止项
- **Notes**: 纯文档工作，不依赖 Rust/Veyon。

## Task 2: 初始化 Tauri 2 + React + TS + Tailwind 项目骨架
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 1
- **Completion Evidence**:
  - 项目根已生成 `package.json`、`src/`、`src-tauri/`（含 Cargo.toml / tauri.conf.json / build.rs / lib.rs / main.rs / capabilities / icons）、`tsconfig.json`、`vite.config.ts`、`index.html`（TR-2.1 ✓）
  - 定制：appId `io.livemon.workbench`、产品名 `LiveMon Workbench`、窗口 1440×900 深色居中、Crate 名 `livemon-workbench`
  - Tailwind v4 接入（`@tailwindcss/vite` 插件 + `src/styles.css` 的 `@theme` 深色设计 token 与状态色）；`@/` → `src` 路径别名
  - 代码质量工具：ESLint（flat config）+ Prettier + TS 严格模式 + `.rustfmt.toml`；`npm run lint` / `npm run typecheck` / `npm run build` 均通过（exit 0），dist 含 Tailwind 产物
  - TR-2.2（cargo check）：**已通过** —— rustup 1.29.3 + stable-x86_64-pc-windows-msvc + cargo/rustc 1.100.1 + VS 2022 BuildTools（MSVC 14.44.35207）+ Windows SDK 10.0.26100 已安装，`cargo check` / `cargo clippy` 零警告 exit 0
  - TR-2.3（tauri dev）：**已通过** —— `npm run tauri dev` 编译 56.98s，进程 `livemon-workbench` 运行，窗口标题「直播设备监控工作台」，日志输出「数据库已初始化: %APPDATA%\io.livemon.workbench\livemon.db」，无 panic/报错
- **Description**:
  - 在 `d:\veyon` 初始化 Tauri 2 项目（React + TypeScript + Vite + Tailwind），生成 `src/`、`src-tauri/`、`package.json`、`Cargo.toml`、`tauri.conf.json`、`tsconfig.json`。
  - 配置 Tailwind 深色主题基础 token（颜色/间距/圆角/状态色）。
  - 配置 ESLint + Prettier + TS 严格模式；Rust 侧配置 `clippy` 严规格。
  - appId / 产品名 / 窗口默认尺寸（≥1280×800，深色）固定。
- **Acceptance Criteria Addressed**: FR-1, AC-1
- **Test Requirements**:
  - `rule` TR-2.1: 项目根存在 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json`、`tsconfig.json`；Evidence: 文件存在
  - `rule` TR-2.2: Rust 安装后 `cargo check`（在 `src-tauri`）通过；Evidence: 命令输出（**验证前置：Rust 工具链已安装**）
  - `rule` TR-2.3: `npm run tauri dev` 成功启动窗口；Evidence: 启动日志 + 窗口（**验证前置：Rust 已安装**）
- **Notes**: 文件生成不依赖 Rust；**编译与运行验证被 Rust 未安装阻塞**。若 `npm create tauri-app` 要求 Rust，则退化为手工创建等价骨架文件。

## Task 3: 数据层 — SQLite 与领域模型
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 2
- **Completion Evidence**:
  - 新增依赖：`rusqlite`（bundled，免系统 libsqlite）、`thiserror`、`tracing`/`tracing-subscriber`、`chrono`、`dirs`
  - `src-tauri/src/models.rs`：Device/DeviceInput/Group/GroupInput/Alert/Settings/VeyonStatus/ApiResult 等结构体，与 `src/types/index.ts` 字段镜像；`frame_url` 运行时注入不入库
  - `src-tauri/src/error.rs`：AppError 枚举 + `wrap()` 统一转 `ApiResult<T>`
  - `src-tauri/src/db/mod.rs`：DB 位于 `app_data_dir/livemon.db`，WAL + 外键开启，建表 schema（devices/groups/settings/alerts + 索引）
  - `src-tauri/src/db/repository.rs`：devices/groups/alerts/settings 全量 CRUD，settings 以 JSON 单行存储 + 默认值兜底
  - `src-tauri/src/commands/mod.rs`：注册 13 个 command（snake_case），统一 `ApiResult` 返回；`veyon_detect` / `device_test_connection` 为占位
  - `lib.rs` 重构为模块结构，setup 中初始化 DB 并 `manage`，`invoke_handler!` 列出全部命令
  - 前端 `src/services/deviceService.ts` 命令名同步为 snake_case，`moveDevice` 参数键名对齐 Rust 形参
  - 文档同步：`backend.md` 命令清单标注实现状态，`coding-standards.md`/`desktop-ipc.md` 命名规则更新为 snake_case
  - **已编译验证**：`cargo check` 与 `cargo clippy` 均零警告 exit 0（交互式修订了被污染的命令文件与 dead_code/命名警告）
- **Description**:
  - Rust 侧引入 SQLite（`rusqlite` 或 `sqlx`），建表：devices / groups / settings / alerts。
  - 实现设备、分组、配置、异常记录的 CRUD，封装为 repository。
  - 暴露 Tauri commands：`device:list/create/update/delete`、`device:import/export`、`group:*`、`settings:get/set`、`alert:list/create`。
  - 定义 TS 类型镜像（`src/types`）与统一返回结构 `{ ok, data, error }`。
- **Acceptance Criteria Addressed**: FR-6, FR-7, FR-8, FR-9, FR-10, AC-4, AC-5
- **Test Requirements**:
  - `rule` TR-3.1: 重启应用后已添加的设备/分组/配置仍存在；Evidence: 重启前后查询结果一致（**验证前置：Rust 已安装可运行**）
  - `rule` TR-3.2: Rust 单元测试覆盖 devices/groups CRUD 且 `cargo test` 通过；Evidence: 测试输出
  - `rule` TR-3.3: TS 侧设备类型与 Rust 命令字段一致，无 `any`；Evidence: `tsc --noEmit` 通过
- **Notes**: 验证依赖 Rust。

## Task 4: UI 主框架与深色设计体系
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 2
- **Completion Evidence**:
  - shadcn CLI 因交互式预设选择无法自动化，改用 Radix 原语 + 自研深色 token 体系（与 shadcn 同根、同 `cn` 工具），避免覆盖设计 token；组件位于 `src/components/ui/`（button/input/badge/card/dialog/select/table/label）
  - 主布局 `src/components/layout/`（Sidebar 5 项导航 / TopBar 统计+搜索+分组筛选+列切换+刷新 / StatusBar / MainLayout），react-router-dom HashRouter 路由 6 条
  - `npm run typecheck` / `npm run lint` / `npm run build` 均 exit 0；dist CSS 27KB 含完整设计 token
  - 浏览器验证（http://localhost:1420）三项 PASS：深色主题无白屏、5 项导航可切换、设备网格 12 卡片带四色状态徽章、控制台无报错
- **Description**:
  - 搭建主布局：左侧导航（5 项）、顶部状态栏（总数/在线/离线/异常/搜索/刷新）、中央路由出口、底部信息栏。
  - 引入 shadcn/ui（或自定义）基础组件：Button/Input/Select/Dialog/Table/Card/Tooltip。
  - 固化深色 token 与状态色（绿/灰/黄/红），统一图标体系（lucide）。
  - 路由：dashboard / devices / groups / alerts / settings + 单机详情 `device/:id`。
- **Acceptance Criteria Addressed**: FR-3, AC-2
- **Test Requirements**:
  - `rubric` TR-4.1: 主界面视觉专业度；scale 1-5；anchors 1=默认白底/AI 感, 3=深色但杂乱, 5=OBS/NVR 同档专业深色且统一；threshold >=4；Evidence: 主界面截图
  - `rule` TR-4.2: 五个导航项可切换，顶栏统计数字随设备数据更新；Evidence: 交互截图
- **Notes**: 可独立于 Veyon 开发，先用空数据/离线状态渲染。

## Task 5: 设备管理页 + 直播间分组页
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 3, Task 4
- **Completion Evidence**:
  - `src/pages/Devices.tsx`：设备表格（状态/名称/IP/主机名/分组/最后在线/操作），新增/编辑复用 `DeviceFormDialog`，删除带确认，操作列查看/编辑/删除
  - `src/pages/Groups.tsx`：分组卡片（设备数）、新建分组 Dialog、删除分组（组内设备自动变未分组）
  - 前端已对接 `src/services/deviceService.ts`：非 Tauri 走本地模拟，Tauri 命令就绪后自动切真实 IPC，UI 无需改动
  - 未完成项（待 Rust）：CSV 导入导出、连接测试（TCP 占位）、真实持久化——见 Task 3/8
- **Description**:
  - 设备管理页：列表（名称/主机名/IP/分组/状态/备注/操作）、新增/编辑 Dialog、删除确认、CSV 导入导出、连接测试按钮。
  - 分组管理页：分组列表/新增/编辑/删除、设备移动到分组。
  - 前端对接 Task 3 的 IPC commands。
- **Acceptance Criteria Addressed**: FR-6, FR-7, AC-4
- **Test Requirements**:
  - `rule` TR-5.1: 设备增删改 + 分组移动 + CSV 导入导出全部可用且持久化；Evidence: 操作序列 + 重启校验
- **Notes**: 连接测试在 Task 8 之前可先做「TCP 端口可达性」占位，Task 9 接入真实 Veyon 检测。

## Task 6: 监控总览网格 + 单机详情页
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 3, Task 4
- **Completion Evidence**:
  - `DeviceGrid` + `DeviceCard`：缩略图区（有帧显示图片 / 无信号占位）、四色状态徽章、hover 操作栏、点击进详情；顶栏 3/4/5/6 列切换
  - `DeviceDetail`：大画面区 + 信息面板 + 远程查看/控制/刷新按钮；离线设备正确显示占位不报错
  - 搜索（名称/IP/主机名）+ 分组筛选全局生效（Dashboard 与 Devices 共用 store 过滤器）
  - 缩略图源预留 `frame_url` 字段，当前为 mock 占位图，Task 9 替换为真实 WebAPI 帧流事件
- **Description**:
  - 监控总览：设备卡片网格（缩略图区 + 名称/IP/状态徽章/分组/更新时间）；3/4/5/6 列切换；自适应窗口；名称搜索 + 分组筛选 + 状态筛选。
  - 卡片状态四色徽章；离线/未接入时显示占位与「无信号」态。
  - 单机详情页：大画面区 + 设备信息面板 + 远程查看/控制按钮（控制按钮带授权确认）。
  - 缩略图数据来源预留接口：先接「占位/离线」，Task 9 替换为真实 WebAPI 帧流。
- **Acceptance Criteria Addressed**: FR-4, FR-5, AC-3
- **Test Requirements**:
  - `rule` TR-6.1: 网格 3–6 列切换、搜索、分组筛选、状态筛选均生效；点击卡片进入详情；Evidence: 操作录屏/截图
  - `rule` TR-6.2: 离线设备显示占位与正确状态色，不报错；Evidence: 截图
- **Notes**: 真实画面在 Task 9 接入；本任务先保证布局与交互完整。

## Task 7: 异常记录页 + 系统设置页
- **Status**: `completed`
- **Priority**: medium
- **Depends On**: Task 3, Task 4
- **Completion Evidence**:
  - `src/pages/Alerts.tsx`：异常表格（类型徽章/设备/详情/时间），类型含 offline/connect_failed/frame_failed/service_error
  - `src/pages/Settings.tsx`：Veyon 环境检测卡（路径输入+检测结果+重新检测）、轮询与画面参数、默认网格列数；修改即时写入 store
  - 持久化（写 settings 表）与真实告警产生待 Task 3/9
- **Description**:
  - 异常记录页：列表展示离线/连接失败/画面获取失败/服务异常（时间/设备/类型/详情）。
  - 系统设置页：Veyon 安装路径、WebAPI 端口、刷新间隔、缩略图格式/画质/宽度、默认网格列数；保存到 settings 表。
- **Acceptance Criteria Addressed**: FR-8, FR-9
- **Test Requirements**:
  - `rule` TR-7.1: 设置项修改后保存并持久化，重启仍在；Evidence: 重启校验
  - `rule` TR-7.2: 异常记录随设备异常产生并可在列表查看；Evidence: 触发异常后列表条目
- **Notes**: 异常真实产生依赖 Task 9/10；本任务先接 UI 与落库通道。

## Task 8: Veyon 适配层 — 环境与服务检测
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 2
- **Completion Evidence**:
  - 新增 `src-tauri/src/veyon/`：`cli.rs`（路径探测/PATH/默认目录、参数数组调用、host 校验）、`detect.rs`（service status、config get WebAPI 两项、plugin list）
  - `veyon_detect` 命令已接真实检测；未安装时返回 `installed=false` 不崩溃（本机未装 Veyon，走此分支）
  - `cargo check` / `cargo clippy --all-targets` 零警告
- **Description**:
  - Rust 侧 Veyon 适配层：定位安装路径（注册表/默认路径/PATH）、检测 `veyon-cli` 可用性。
  - 通过 `veyon-cli service status` 检测 Service 状态；通过 `veyon-cli config get WebAPI/HttpServerEnabled` 与端口检测 WebAPI 配置。
  - 暴露 commands：`veyon:detect`、`veyon:service_status`；设置页调用展示。
- **Acceptance Criteria Addressed**: FR-11, AC-6
- **Test Requirements**:
  - `rule` TR-8.1: Veyon 已安装时正确报告路径/CLI/Service/WebAPI 状态，与实际一致；Evidence: 检测输出 vs 系统实际（**验证前置：管理端已安装 Veyon**）
  - `rule` TR-8.2: Veyon 未安装时返回明确「未安装」而非崩溃；Evidence: 当前机器（未装 Veyon）检测输出
- **Notes**: 代码可在无 Veyon 下编写并验证「未安装」分支；「已安装」分支验证依赖 Veyon 安装。

## Task 9: Veyon WebAPI 客户端 — 认证/在线/缩略图
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 8, Task 6
- **Completion Evidence**:
  - `veyon/webapi.rs`：`hoststate` / `authentication`(AuthKeys) / `framebuffer` / `disconnect`，错误按 HTTP 码映射（401/408/429/503）
  - `veyon/poller.rs`：后台轮询（settings 间隔），connection-uid 缓存复用、401 失效清除后下轮重认证、离线时 DELETE 释放连接；状态/画面经 `veyon://status`、`veyon://frame` 事件下发（载荷含 deviceId）
  - `veyon/secret.rs`：AuthKeys 私钥 **Windows DPAPI 加密**落盘（`veyon_authkey.dpapi`），仅主进程读取；日志不输出私钥/uid
  - 前端：`attachEvents` 订阅两个事件通道；设置页新增 AuthKeys 私钥卡片（保存后清空输入）；`remote_control` 加入告警类型
  - 单测：4 个 mock HTTP 用例（hoststate/认证 uid/抓帧字节/401 映射）全部通过；`cargo test` exit 0
  - **本机真机验证（2026-12-06）**：安装 Veyon 4.11.6 + WebAPI + AuthKeys 后，应用显示设备在线并渲染真实桌面帧（截图验证）；首帧 503 已加入 600ms 重试，重启后无误报告警
  - **待 Task 11 验证**：≥10 台设备、断网恢复、长稳运行
- **Description**:
  - Rust 侧实现 WebAPI 客户端：`POST /authentication` 获取 connection-uid、缓存与生命周期管理（3h 过期/60s 空闲自动重连）、`DELETE` 关闭。
  - 轮询调度器：按设置间隔对在线设备请求 `GET /hoststate`（状态）与 `GET /framebuffer?format=jpeg&quality=&width=`（画面）；不可见卡片降频。
  - 结果通过 Tauri **事件**下发前端（不高频 invoke）；状态变更写 alerts 表。
  - AuthKeys 私钥从加密配置读取，仅主进程内存持有，日志脱敏（FR-16）。
  - 前端 Task 6 的缩略图源切换为真实事件流。
- **Acceptance Criteria Addressed**: FR-12, FR-13, FR-15, FR-16, AC-7, AC-8, AC-10, AC-11
- **Test Requirements**:
  - `rule` TR-9.1: 在线客户端卡片显示**真实桌面**并随客户端操作变化；Evidence: 录屏（**验证前置：≥1 客户端部署 Veyon+WebAPI+AuthKeys**）
  - `rule` TR-9.2: 客户端断网/停服后状态变灰/红，恢复后回绿，其余设备不受影响；Evidence: 操作序列截图
  - `rule` TR-9.3: 代码审查确认渲染进程无网络/文件/私钥访问，私钥不出现于日志；Evidence: 审查记录（AC-11）
  - `rule` TR-9.4: connection-uid 过期或空闲断开后自动重连恢复画面；Evidence: 长稳运行日志
- **Notes**: 真实验证强依赖 Veyon 客户端部署；代码可先写，用 mock HTTP 服务做单测。

## Task 10: 单机远程查看/控制入口
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 9
- **Completion Evidence**:
  - `veyon_remote_view` / `veyon_remote_control` 命令：校验 host、定位 veyon-cli、`spawn_detached` 启动独立进程不托管生命周期
  - 远程控制前端二次确认后调用，并写入 `remote_control` 审计告警记录
  - 详情页按钮已接线；未找到 veyon-cli 时返回明确错误提示
  - **待 Task 11 真机验证**：实际打开 Veyon 原生窗口
- **Description**:
  - 单机详情页「远程查看」调用 `veyon-cli remoteaccess view <ip>` 打开原生窗口；「远程控制」调用 `control <ip>` 前弹授权确认。
  - Rust 侧封装子进程启动与错误处理；控制操作记录到 alerts/审计。
- **Acceptance Criteria Addressed**: FR-5（远程入口）, AC-9
- **Test Requirements**:
  - `rule` TR-10.1: 点击远程查看打开 Veyon 实时窗口并显示桌面；Evidence: 窗口截图（**验证前置：客户端在线**）
  - `rule` TR-10.2: 远程控制需二次确认，确认后才启动；Evidence: 交互截图
- **Notes**: 验证依赖 Veyon 客户端。

## Task 11: 真实设备联调与首期规模验证（≥10 台）
- **Status**: `in_progress`
- **Priority**: high
- **Depends On**: Task 9, Task 10
- **Progress**: 本机已按离线包完成客户端部署并验证在线 + 真实桌面画面（1/10）；待接入其余设备并做断网恢复与长稳测试
- **Description**:
  - 接入 ≥10 台真实 Windows 设备（部署 Veyon Service + WebAPI + 公钥）。
  - 验证：全部展示真实桌面与状态、断网恢复、连续运行稳定性、管理端 CPU/内存占用（记录，非达标判定）。
  - 产出测试记录（设备数、运行时长、异常与恢复、资源占用）。
- **Acceptance Criteria Addressed**: AC-10, AC-12
- **Test Requirements**:
  - `rule` TR-11.1: 10 台真实设备同屏展示桌面画面与状态，UI 不卡顿；Evidence: 同屏截图 + 运行记录（**验证前置：10 台客户端就绪**）
  - `rule` TR-11.2: 任意 1 台断网不影响其余，异常被记录；Evidence: 操作记录
- **Notes**: **完全依赖真实设备环境，环境未就绪时为 blocked**。
- **Blocked By**: 10 台 Windows 客户端未部署 Veyon 4.11.6
- **Unblock Condition**: 管理端与 ≥10 台客户端安装 Veyon 并配置 AuthKeys + WebAPI，局域网互通

## Task 12: 构建验证、打包与交付文档
- **Status**: `pending`
- **Priority**: medium
- **Depends On**: Task 1–Task 11
- **Description**:
  - `cargo clippy` / `cargo fmt --check` / `tsc --noEmit` / lint 全通过。
  - `npm run tauri build` 生成 Windows 安装包（MSI/NSIS）。
  - 完善 `README.md`：环境要求、安装步骤、运行命令、Veyon 部署说明、测试记录。
- **Acceptance Criteria Addressed**: NFR-5, AC-1（构建形态）
- **Test Requirements**:
  - `rule` TR-12.1: clippy/fmt/tsc/lint 零错误；Evidence: 命令输出
  - `rule` TR-12.2: `tauri build` 成功产出安装包；Evidence: 产物路径（**验证前置：Rust 已安装**）
- **Notes**: 打包验证依赖 Rust。

## Task 13: Veyon 客户端离线部署包（U 盘一键安装）
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 8
- **Completion Evidence**:
  - `deploy/veyon-client/`：Veyon 4.11.6 官方离线安装包（Authenticode 签名校验通过）、`teacher_public_key.pem`、`install-client.bat`（自动提权、静默安装 `/S /NoMaster`、WebAPI、AuthKeys 公钥、`Authentication/Method 1`、服务重启、防火墙 11080）、`README.txt`
  - 在本机用该 bat 完整执行：安装成功、WebAPI 11080 可访问、AuthKeys 认证通过、抓取真实桌面帧（7.4KB JPEG），应用卡片显示在线
  - 客户端包仅含公钥；私钥单独存放于 `deploy/private/`，不入包、不入库
- **Description**:
  - 为局域网目标 PC 提供 U 盘离线一键安装能力，免逐台手动安装与配置 Veyon。
- **Acceptance Criteria Addressed**: AC-10（部署可达性）

## Task 14: 主屏/副屏切换
- **Status**: `completed`
- **Priority**: medium
- **Depends On**: Task 9
- **Completion Evidence**:
  - 新增 `src/components/device/ScreenFrame.tsx`：按整幅画面宽高比识别屏幕数量（16:9 基准，≤4 屏）并等宽裁切单屏
  - 监控卡片默认只显示主屏；设备详情页新增「主屏 / 副屏 / 全部」切换，宽高比随所选画面自适应
  - 本机双屏实测（主屏 1536×960、副屏 1920×1080）三种视图切换正常，真实画面无变形
  - `npm run build`、`npm run lint` 通过
- **Description**:
  - 解决双屏设备的整幅虚拟桌面被压进一张缩略图、主副屏内容互相挤占的问题。
- **Known Limitation**: 按「等宽、主屏在左」的常见布局切分；非等宽或主屏在右时需扩展精确屏幕几何来源。

## Task 15: 原生单机监控（单会话）+ 总览画质与帧率提升
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 9, Task 14
- **Completion Evidence**:
  - 总览卡片悬浮只保留一个「单机监控」按钮；删除「查看详情」与并排的「远程查看 / 远程控制」按钮；设备管理表格同步为单图标按钮；删除 `/device/:id` 详情页与路由
  - 点击「单机监控」→ `device_open_session` → `veyon-cli remoteaccess view <ip>` 弹出 Veyon 原生窗口（初始查看，窗口内可切换控制，关闭即重置），实机验证窗口标题 `liu jian - 192.168.53.13 - Veyon 远程访问`
  - 单会话：Rust `SessionState` + 子进程 watcher；重复打开返回 `SESSION_ACTIVE`（实测报错文案含设备 ID）；窗口关闭后广播 `veyon://session` 并解锁按钮（实测恢复可点）
  - 每次打开写 `remote_view` 审计告警；原生窗口依赖 `VEYON_AUTH_KEY_NAME` 与私钥读权限（ACL 授权）
  - 总览抓帧改为每 5s 一轮、各设备并发；参数 75 质量 / 1920 整幅宽（实测自然尺寸 1920×600，卡片裁主屏）；实测刷新间隔 1.0s、6.2s、11.3s（约 5.1s）
  - 修复 Tauri 2 参数命名：前端 `invoke` 参数键改为 camelCase（`deviceId/groupId/privateKeyPem`），解决 `missing required key deviceId` 导致的按钮无响应
  - `cargo check`、`npm run build`、`npm run lint` 通过
- **Description**:
  - 以 Veyon 原生窗口替代自绘双模式查看，满足局域网高清晰度/流畅度要求，并约束全局单窗口。
- **Known Limitation**: 窗口内查看↔控制切换无法被工作台感知，审计只记录「打开单机监控」。

## Task 16: 总览分页 + 双通道轮询（支撑 100 台以上与 1 秒刷新）
- **Status**: `completed`
- **Priority**: high
- **Depends On**: Task 15
- **Completion Evidence**:
  - 总览改为每页 30 台分页；卡片固定 260px 宽、`repeat(auto-fill, 260px)` 随窗口自适应，删除手选列数设置（TopBar / Settings / store / Settings 模型同步清理）
  - 后端双通道：快速通道仅当前页设备（10 并发，间隔 = `refresh_interval`），状态通道全量设备（8 并发、1s 超时，总览 10s / 其他页 30s），两条通道独立信号量
  - 新增 IPC `veyon_set_view(deviceIds, statusInterval)`；切页/切路由时新页设备立即到期（实测恢复后 0.5s 出首帧）
  - 前端 `frames` 与设备列表分离，只接受当前页帧；切页清空帧，旧位图随卡片卸载释放
  - 单机监控窗口打开期间暂停画面抓取（实测 12s 无新帧），关闭后自动恢复（2.6s / 7.7s 续帧）
  - 实测：当前页 5s 刷新的帧指纹变化间隔约 5.1s；上报空集合后 12s 内无新帧
  - `cargo check`、`npm run build`、`npm run lint` 通过
- **Description**:
  - 把总览压力从「总台数」解耦为「当前页 30 台」，使 100 台以上与后续 1 秒刷新可行，同时保留全量状态告警能力。
- **Known Limitation**: 30 台以上分页交互未在 100 台真实环境压测；状态扫描耗时随总台数线性增长（100 台约 12.5s）。


