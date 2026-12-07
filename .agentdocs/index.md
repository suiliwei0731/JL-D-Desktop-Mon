# AI 知识库索引

AI 代理进入本项目后的导航入口。先读本文件，再按任务类型定位具体文档。

## 阅读顺序

1. `AGENTS.md`（项目根）—— AI 行为规范、硬规则、沟通原则
2. 本文件 —— 知识库索引
3. 按任务类型定位下方相关文档

## 快速命令

| 命令 | 用途 |
| --- | --- |
| `npm install` | 安装前端依赖 |
| `npm run tauri dev` | 启动开发模式（前端热更新 + Rust 编译） |
| `cargo check`（在 `src-tauri`） | 检查 Rust 编译 |
| `cargo clippy` / `cargo fmt --check` | Rust 静态检查与格式校验 |
| `npm run tauri build` | 打包 Windows 安装包 → `src-tauri/target/release/bundle/` |
| `npx tsc --noEmit` | TypeScript 类型检查 |
| `npm run check` | 前端 ESLint + TypeScript 自检（提交前） |
| `npm --prefix manager run check` | 管理机前端 TypeScript 自检 |

## 何时读什么

| 场景 | 必读文档 |
| --- | --- |
| 写/改任何代码 | AGENTS.md + rules/coding-standards.md |
| 改界面 / 交互 / 视觉 | architecture/frontend.md + rules/ui-design.md + domain/product.md |
| 改 Rust 主进程 / 数据落盘 / 后台调度 | architecture/backend.md + rules/desktop-ipc.md |
| 改独立管理机 / 设备同步 / COS | architecture/manager.md + ADR-004 + ADR-005 |
| 改 Veyon 接入 / WebAPI / CLI / 认证 | architecture/api.md + rules/veyon-integration.md |
| 改设备/分组/状态等业务规则 | domain/product.md |
| 写测试 / 排查问题 | rules/testing.md + rules/pitfalls.md |
| 性能 / 多设备压测 | rules/performance.md |
| 代码审查 | rules/code-review.md |
| 打包 / 发版 | architecture/backend.md 的「打包与分发」章节 |
| 想知道为什么这么设计 | decisions/ 下的 ADR |
| 新建重要架构决策 | decisions/_template.md → 写 ADR |
| 复杂任务（多模块） | .trae/specs/ 下的 spec/tasks，或 workflow/_template.md |

## 知识库结构

```
.agentdocs/
├── index.md                  # 本文件
├── architecture/             # 架构知识
│   ├── overview.md           # 项目目标、技术栈、模块地图、数据流
│   ├── frontend.md           # 界面层：结构、状态、关键流程
│   ├── backend.md            # 控制台主进程：启动、接口、后台任务、打包
│   ├── manager.md            # 独立管理机：认证、版本同步、审计与 COS 归档
│   └── api.md                # Veyon WebAPI + CLI 接口、鉴权、错误映射
├── domain/                   # 领域知识
│   └── product.md            # 核心概念、业务规则、术语
├── rules/                    # 技术规则
│   ├── coding-standards.md   # 编码标准与本项目硬约定
│   ├── ui-design.md          # UI 设计规范（深色专业风、状态色、组件）
│   ├── code-review.md        # 代码审查清单
│   ├── testing.md            # 测试与调试规范
│   ├── veyon-integration.md  # Veyon 集成专项（能力边界、调用规范、凭证安全）
│   ├── desktop-ipc.md        # Tauri 主/渲染边界与 IPC 规范
│   ├── performance.md        # 多设备缩略图性能与压测规范
│   └── pitfalls.md           # 高频陷阱（症状 → 根因 → 预防）
├── decisions/                # 架构决策记录（ADR）
│   ├── _template.md
│   └── ADR-001-veyon-thumbnail-via-webapi.md
└── workflow/                 # 任务过程文档
    ├── _template.md
    └── done/                 # 已完成任务归档
```

## 架构知识

| 文档 | 内容 | 何时读 |
| --- | --- | --- |
| [architecture/overview.md](architecture/overview.md) | 项目定位、技术栈、模块划分、实时数据流 | 首次进入项目 / 跨模块改动前 |
| [architecture/frontend.md](architecture/frontend.md) | 渲染层页面结构、状态管理、关键流程 | 改界面或交互链路 |
| [architecture/backend.md](architecture/backend.md) | 控制台 Rust 主进程启动、IPC 命令清单、后台任务、打包 | 改控制台主进程 / 打包 |
| [architecture/manager.md](architecture/manager.md) | 独立管理机发现/认证、版本同步、审计、COS 配置归档与换桶 | 改管理机、同步或 COS 前 |
| [architecture/api.md](architecture/api.md) | Veyon WebAPI 端点、CLI 模块、鉴权、错误码 | 改接入 / 排查连接问题 |

## 领域知识

| 文档 | 内容 | 何时读 |
| --- | --- | --- |
| [domain/product.md](domain/product.md) | 设备/分组/状态等核心概念、业务规则、术语表 | 查业务概念 / 改业务规则 |

## 技术规则

| 文档 | 内容 | 何时读 |
| --- | --- | --- |
| [rules/coding-standards.md](rules/coding-standards.md) | 文件规模、命名、分层边界、配置、依赖 | 编写或修改任何代码前 |
| [rules/ui-design.md](rules/ui-design.md) | 深色设计 token、状态色、组件复用、布局规范 | 改 UI 前 |
| [rules/code-review.md](rules/code-review.md) | 审查维度与 P0–P3 分级 | 审查重要改动前 |
| [rules/testing.md](rules/testing.md) | 测试矩阵与调试闭环 | 写测试 / 排查问题前 |
| [rules/veyon-integration.md](rules/veyon-integration.md) | Veyon 能力边界、WebAPI/CLI 调用、凭证安全 | 改 Veyon 接入前 |
| [rules/desktop-ipc.md](rules/desktop-ipc.md) | Tauri 主/渲染边界、IPC 命令规范、子进程 | 改主进程 / IPC 前 |
| [rules/performance.md](rules/performance.md) | 缩略图性能与 10/30/50/100/200 压测梯度 | 性能相关改动前 |
| [rules/pitfalls.md](rules/pitfalls.md) | 已踩过的真实陷阱 | 遇到问题 / 改相关代码前 |

## 架构决策记录（ADR）

| 编号 | 决策 | 类别 | 状态 |
| --- | --- | --- | --- |
| [ADR-001](decisions/ADR-001-veyon-thumbnail-via-webapi.md) | 桌面缩略图走 Veyon WebAPI `/framebuffer`，首期 Local 模式 | 依赖工具 / 架构组织 | 已实现 |
| [ADR-002](decisions/ADR-002-paged-overview-dual-lane-polling.md) | 总览分页 30 台 + 双通道轮询（画面当前页 / 全量状态） | 架构组织 / 性能 | 已实现 |
| [ADR-003](decisions/ADR-003-bigscreen-view-replace-native-window.md) | 单机查看改用应用内大屏覆盖层，移除 Veyon 原生远程窗口；单机画面走 VNC/RFB 推流，支持截屏/录屏 | 架构组织 / 交互 | 已实现 |
| [ADR-004](decisions/ADR-004-lan-central-auth-single-session.md) | 独立固定管理机自动发现、管理员登录、首次改密、同账号单端会话与踢下线 | 安全认证 / 架构组织 | 本地已实现，待真实多机验收 |
| [ADR-005](decisions/ADR-005-manager-device-sync-cos-archive.md) | 管理机权威设备版本与审计、控制台增量同步、COS 归档和预复制桶校验切换 | 存储数据 / 架构组织 | 本地已实现，待真实多机与云侧验收 |

新建 ADR 用 [decisions/_template.md](decisions/_template.md)，编号递增。

## 当前任务文档

> 本项目采用 Spec Mode 管理，规格与任务位于 `.trae/specs/veyon-live-monitor-workbench/`。任务完成后在该 tasks.md 标记 completed。

当前进行中：Task 11（真实设备联调，blocked 待 10 台客户端就绪）、Task 12（构建验证与打包）与 Task 23（三个本地安装包已生成，待真实多机、云侧及实际安装验收）；Task 19 清理、Task 20 集中认证、Task 21 权威同步与 Task 22 COS 本地实现已完成。Task 1–10、13–18 已完成（历史原生窗口和 focus 方案已由 ADR-003 的 VNC/RFB 推流取代）。

### 进行中的 workflow 文档

| 文档 | 内容 | 状态 |
| --- | --- | --- |
| [workflow/261207-cleanup-and-lan-auth.md](workflow/261207-cleanup-and-lan-auth.md) | 已完成残留清理与集中认证本地实现；真实双端、多管理机和电源状态验收待 Task 23 | 待真实验收 |
| [workflow/261207-manager-sync-cos.md](workflow/261207-manager-sync-cos.md) | 管理机权威设备版本、操作审计、控制台增量同步与 COS 配置/归档/换桶 | 本地实现与 mock 验证完成，真实多控制台和云侧待验收 |

已完成的见 [workflow/done/](workflow/done/)，其中单机推流改造见 [261206-single-device-vnc-stream.md](workflow/done/261206-single-device-vnc-stream.md)。
