# Veyon 局域网 PC 集中监控工作台 — AI Engineering Skills 体系审计报告

**文档类型：** 项目工程能力审计与 Skills 建设方案
**项目名称：** Veyon 局域网 PC 集中监控工作台（直播间设备集中监控工作台）
**报告版本：** V1.0
**生成日期：** 2026-12-06
**审计范围：** `d:\veyon` 工作区（含 `起项.md` 与 `project-template/` 参考骨架）
**审计性质：** 只读分析，未修改任何业务代码、配置或依赖

> 本报告遵循「先分析项目，再制定规范；先验证技术，再建立专项 Skill」原则。
> 所有结论均可溯源到实际文件或官方文档；尚未验证的能力一律明确标注，不描述为已具备。

---

## 0. 前置结论（必读）

1. **当前项目尚未初始化**：工作区仅有 `起项.md`（项目规格与本审计任务书）和 `project-template/`（一套纯文档型 `.agentdocs` 知识骨架，全为 `{{...}}` 占位符，无可运行代码）。不存在 `package.json`、`Cargo.toml`、`tauri.conf.json`、`tsconfig.json`，无任何业务源码。
2. **底层监控引擎 Veyon 的官方集成路径已验证可行**：Veyon 4.5+ 提供 WebAPI 插件（RESTful HTTP），支持桌面帧抓取（`/api/v1/framebuffer`）与在线状态检测（`/api/v1/hoststate`），并提供完整 CLI（`veyon-cli`）。起项.md 担心的「缩略图无法嵌入自定义工作台」风险**存在官方支持的解法**，无需截图轮询或窗口嵌入等不稳定方案。
3. **本机构建前置条件缺失**：已探测到 Node.js v24.19.0 / npm 11.17.0 / Git 2.55，但 **Rust 工具链（rustc/cargo）未安装**、**Tauri CLI 未安装**、**Veyon 未安装**。Tauri 2 编译与 Veyon 真实设备接入均被阻塞，需先补齐。
4. **目录约定存在分歧**：`起项.md` 第六节建议 `.agents/skills/`，但用户提供的 `project-template` 采用 `.agentdocs/` + 根 `AGENTS.md` 体系。**建议以用户实际模板为准，统一到 `.agentdocs/`**，专项规范以 `.agentdocs/rules/*.md` 与领域文档形式沉淀，不额外引入 `.agents/`。

---

## 1. 项目实际技术栈

### 1.1 当前实测（环境探测，2026-12-06）

| 项 | 实测结果 | 状态 |
|---|---|---|
| 操作系统 | Windows 11 家庭中文版 64位（10.0.26200） | ✅ |
| Node.js | v24.19.0 | ✅ |
| npm | 11.17.0 | ✅ |
| pnpm | 未安装 | ⚠️ 可选 |
| Git | 2.55.0.windows.5 | ✅ |
| Rust（rustc/cargo） | 未安装 | ❌ **构建阻塞** |
| Tauri CLI（cargo tauri） | 未安装 | ❌ **构建阻塞** |
| Veyon | 未安装（注册表 / PATH / `C:\Program Files\Veyon` 均无） | ❌ **集成阻塞** |

### 1.2 计划技术栈（来自《起项.md》V1.0 项目启动规格，尚未落地）

| 层面 | 选型 | 状态 | 依据 |
|---|---|---|---|
| 桌面框架 | Tauri 2 | 待初始化 | 起项.md §2.2 |
| 前端 | React + TypeScript | 待初始化 | 起项.md §2.2 |
| UI 样式 | Tailwind CSS + 自定义设计系统（深色专业风） | 待初始化 | 起项.md §2.2、§3.1 |
| 主进程/后端 | Rust | 待安装 | 起项.md §2.2 |
| 本地存储 | SQLite | 待初始化 | 起项.md §2.2 |
| 设备通信 | Veyon 原生 WebAPI（HTTP）+ Veyon CLI | 已验证可行 | 官方文档（见 §4） |
| 底层监控引擎 | Veyon 4.11.6（当前稳定版，2026-11-27 发布） | 待安装 | veyon.io 下载页 |

> 说明：技术栈目前为「计划」而非「实际」，因为项目尚未初始化。本审计不将计划描述为已实现。

---

## 2. 桌面端架构分析

**现状：尚未实现，暂无实际代码依据。**

### 2.1 计划架构（来自起项.md §2.3 分层）

```
┌─────────────────────────────────────────────────────┐
│ 工作台 UI 层（React + TS，Tauri 渲染进程）           │
│  设备卡片 / 监控网格 / 分组筛选 / 单机详情 / 设置     │
├─────────────────────────────────────────────────────┤
│ 业务管理层（前端 store + 纯逻辑）                    │
│  设备 CRUD / 分组 / 筛选 / 状态聚合                  │
├─────────────── Tauri IPC (commands + events) ───────┤
│ Veyon 适配层（Rust，主进程）                         │
│  WebAPI 客户端（轮询 framebuffer/hoststate）         │
│  CLI 调用器（veyon-cli config/remoteaccess/service） │
│  连接与凭证管理（connection-uid 生命周期）           │
├─────────────────────────────────────────────────────┤
│ 数据层（Rust → SQLite）                             │
│  设备 / 分组 / 配置 / 异常记录 持久化                │
└─────────────────────────────────────────────────────┘
        ▲ HTTP (WebAPI)            ▲ 子进程 (CLI)
        │                          │
   ┌────┴────────┐           ┌─────┴─────┐
   │ Veyon 客户端│           │ veyon-cli │   （管理端本机）
   │ (每台直播机)│           └───────────┘
   │ Service+    │
   │ WebAPI插件  │
   └─────────────┘
```

### 2.2 主/渲染进程职责划分（计划，待实现）

- **主进程（Rust）**：所有系统级与网络级操作——SQLite 读写、`veyon-cli` 子进程调用、WebAPI HTTP 轮询、凭证（私钥）保管、定时刷新调度、缩略图数据下发。凭证与私钥**不得进入渲染进程**。
- **渲染进程（React）**：仅 UI 展示与用户交互；通过 Tauri `invoke` 调用主进程命令，通过事件接收状态/画面更新。不直接发起网络请求、不直接读写文件。
- **IPC 规范**：统一 `domain:action` 命名（如 `device:list`、`veyon:frame`、`group:move`）；统一返回结构 `{ ok, data, error }`；高频画面数据走事件流而非轮询 invoke。

### 2.3 现状风险（待实现阶段规避）

- 职责混乱、模块耦合：暂无代码，需在初始化时即落实分层，避免渲染进程直连 WebAPI。
- 高频 IPC：缩略图刷新是性能敏感点，必须走事件 + 节流，禁止每张图 invoke 一次。
- 凭证安全：AuthKeys 私钥是高敏感数据，必须留在主进程，日志脱敏。

---

## 3. 项目目录结构分析

### 3.1 当前实际结构

```
d:\veyon\
├── 起项.md                 # 项目规格 + 本审计任务书
├── docs\                   # （本次新建）工程文档
│   └── SKILLS_AUDIT.md
└── project-template\       # 用户提供的通用架构参考（纯文档，全占位符）
    ├── AGENTS.md
    ├── README.md
    └── .agentdocs\
        ├── index.md
        ├── architecture\ {overview,api,backend,frontend}.md
        ├── decisions\ _template.md
        ├── domain\ product.md
        ├── rules\ {coding-standards,pitfalls}.md
        └── workflow\ _template.md
```

### 3.2 问题与结论

- `project-template` 是**文档骨架而非代码脚手架**：`AGENTS.md`、`.agentdocs/**/*.md` 全部为 `{{...}}` 占位符，无 `src/`、无构建配置。它的价值是提供 AI 知识库组织约定（`.agentdocs/` 索引 + ADR + rules + workflow），不能直接 `npm install` 运行。
- 起项.md §七建议的目录是 `live-monitor/`（含 `src/`、`src-tauri/`、`docs/`、`tests/`）。本审计建议：**项目根即 `d:\veyon`，在其下初始化 `src/` + `src-tauri/`，并复用 `project-template` 的 `.agentdocs` 结构作为知识库**（复制并填充占位符），而非另起 `live-monitor/` 子目录，避免嵌套混乱。

---

## 4. Veyon 集成现状及技术风险（本项目最重要专项）

> 全部结论溯源至 Veyon 官方文档，未假设任何未验证 API。

### 4.1 Veyon 原生能力清单（已验证）

**当前稳定版**：Veyon 4.11.6（2026-11-27 发布）；存在 5.x 开发分支（新增 AuthLDAP / AuthSimple 认证方式）。
**许可证**：GPL（Veyon 派生自 iTALC）。本工作台作为**独立进程**通过 CLI 与 HTTP 调用 Veyon，不链接其源码，不构成衍生作品；但若分发需法务确认聚合分发边界。

| 能力 | 官方机制 | 本项目用法 | 状态 |
|---|---|---|---|
| 桌面帧抓取 | WebAPI `GET /api/v1/framebuffer?format=jpeg&quality=N&width=N`（需 `Connection-Uid` 头） | 缩略图数据源，主进程轮询 | ✅ 官方支持 |
| 在线状态 | WebAPI `GET /api/v1/hoststate/<HOST>`（无需认证，返回 online/down/up） | 设备在线/离线判断 | ✅ 官方支持 |
| 连接认证 | WebAPI `POST /api/v1/authentication/<HOST>` → 返回 `connection-uid`（默认有效期 3h） | 主进程管理连接池 | ✅ 官方支持 |
| 用户/会话信息 | WebAPI `GET /api/v1/user`、`/api/v1/session` | 设备详情展示 | ✅ 官方支持 |
| 功能控制 | WebAPI `/api/v1/feature` + CLI `feature start/stop` | 锁屏/重启/关机/发消息等（后续扩展） | ✅ 官方支持 |
| 配置读写 | CLI `veyon-cli config get/set/import/export` | 环境检测、WebAPI 开关配置 | ✅ 官方支持 |
| 设备目录 | CLI `networkobjects add/import/export/list/dump` | 可与 Veyon Master 互通（可选） | ✅ 官方支持 |
| 认证密钥 | CLI `authkeys create/import/export/setaccessgroup` | AuthKeys 公私钥分发 | ✅ 官方支持 |
| 远程查看/控制 | CLI `remoteaccess view <host>` / `control <host>`（打开原生 Veyon 窗口） | 单机大图查看与控制入口 | ✅ 官方支持 |
| 服务控制 | CLI `service status/start/stop/restart/register` | 服务状态检测 | ✅ 官方支持 |
| 独立 WebAPI 服务 | CLI `webapi runserver` | Proxy 模式部署 | ✅ 官方支持 |

### 4.2 WebAPI 关键配置（默认值，可 CLI 修改）

| 配置键 | 默认 | 说明 |
|---|---|---|
| `WebAPI/HttpServerEnabled` | disabled | 必须启用 |
| `WebAPI/HttpServerPort` | 11080 | HTTP 端口 |
| `WebAPI/ConnectionLimit` | 32 | 单主机最大并发连接 |
| `WebAPI/ConnectionIdleTimeout` | 60s | 空闲断开 |
| `WebAPI/ConnectionLifetime` | 3h | 连接有效期 |
| `WebAPI/HttpsEnabled` | disabled | 启用需每机部署 TLS 证书 |

### 4.3 缩略图集成方案评估（对应起项.md §5.3 的 A/B/C）

起项.md 要求先评估三种路径，结论如下：

- **方案 A（直接嵌入 Veyon 原生监控界面）**：Veyon Master 是独立 Qt 应用，**未提供官方嵌入组件/SDK**，嵌入 Tauri WebView 无支持路径。**不采用**。
- **方案 B（受支持方式调用 Veyon 远程查看）**：`veyon-cli remoteaccess view/control <ip>` 打开原生实时窗口——用于「单机大图查看/远程控制」入口，**采用**。
- **方案 C（独立采集缩略图，Veyon 承担设备管理与远程访问）**：通过 WebAPI `/framebuffer` 抓取桌面帧，前端网格渲染——这是**官方支持的 HTTP 接口，非截图轮询/窗口嵌入**，最契合自定义工作台。**采用，作为缩略图主方案**。

> 关键修正：起项.md §5.3 将「WebAPI 抓帧」可能误归入「不稳定截图轮询」。实际上 Veyon WebAPI 是官方插件、走 Veyon 原生帧缓冲编码（Qt 图像格式），比外部截图稳定且高效。应作为首选。

### 4.4 部署模式决策（Proxy vs Local）—— 待 ADR 确认

| 模式 | 说明 | 优点 | 缺点 |
|---|---|---|---|
| **Local** | 每台客户端启用 WebAPI，工作台直连各机 `http://<ip>:11080` | 部署简单，无单点 | 100+ 设备时管理端连接数多；HTTP 明文传凭证（可信 LAN 可接受）；HTTPS 需每机证书 |
| **Proxy** | 管理端（或一台节点）跑 `veyon-cli webapi runserver`，工作台只连这一台，由它代理转发到各客户端 | 单点连接、便于限流/连接池/凭证集中；管理端只出一个 HTTP 出口 | Proxy 节点成为性能与可用性单点；需配置其到客户端的 Veyon 认证 |

**建议**：首期 10–50 台用 **Local 模式**（简单、易验证）；规模化 100+ 时评估切换 **Proxy 模式**。该决策写入 ADR，待真实设备压测后定稿。

### 4.5 已识别的技术风险

| 风险 | 等级 | 说明 | 缓解 |
|---|---|---|---|
| 100+ 设备缩略图并发性能 | 🔴 高 | 每设备 2–5s 抓一帧，100 台 = 20–50 请求/s，叠加 JPEG 解码与 UI 渲染，管理端 CPU/内存/带宽压力大 | 主进程连接池 + 节流 + 自适应降帧；不可见卡片降频；用 Performance 专项 Skill 建立 10/30/50/100/200 压测梯度 |
| 连接生命周期管理 | 🟠 中 | `connection-uid` 3h 过期、空闲 60s 断开；需续约/重连，否则画面中断 | 适配层统一维护连接状态机，失效自动重认证 |
| AuthKeys 私钥安全 | 🟠 中 | 私钥若走 HTTP 明文或泄露到渲染进程/日志，风险高 | 私钥仅存主进程（系统安全存储/加密配置），日志脱敏，LAN 内建议 Proxy 或启用 HTTPS |
| 直播软件状态检测 | 🔴 高 | **Veyon 不提供 OBS/直播伴侣进程状态、黑屏、画面冻结检测**——这是项目「第四阶段」目标，非 Veyon 能力 | 明确标记为待自研；需独立采集模块（窗口标题/进程/图像差分），不在首期范围 |
| 设备发现 | 🟡 低 | Veyon 无主动扫描发现，设备需手动登记 IP | 设备管理页手动录入 + CSV 导入；后续可加 IP 段扫描 |
| WebAPI 版本差异 | 🟡 低 | AuthSimple/AuthLDAP 需 Veyon ≥5；部分 HTTPS 修复在 4.11.6 | 统一要求客户端 ≥4.11.6，认证首期用 AuthKeys（全版本支持） |

---

## 5. UI 现状及设计规范建议

**现状：尚未实现，无任何前端代码。**

设计方向来自起项.md §3（已确认作为需求基线）：

- 深色专业工作台风格，参考 OBS Studio / 专业 NVR / 企业 IT 运维平台。
- 信息密度适中，强调桌面预览区；避免渐变、玻璃拟态、装饰性卡片。
- 统一图标体系；设备状态四色：绿（在线）/ 灰（离线）/ 黄（连接中或异常）/ 红（严重异常）。
- 布局：左侧导航（监控总览/设备管理/直播间分组/异常记录/系统设置）+ 顶部状态栏（总数/在线/离线/异常/搜索/刷新）+ 中央监控网格（3–6 列自适应）+ 底部信息栏。
- 单机详情页：大图 + 设备信息 + 远程查看/控制入口。

**建议沉淀为 Skill**：`ui-design`（写入 `.agentdocs/rules/` 或独立文档），固化颜色 token、间距、状态色、组件复用规则，防止后续迭代视觉漂移。

---

## 6. 代码质量及测试现状

**现状：无代码、无测试、无 Lint、无格式化配置、无日志与统一异常处理机制。**

建议在项目初始化时同步建立：

- 前端：ESLint + Prettier + TypeScript 严格模式；Vitest 单元测试。
- Rust：`cargo fmt` / `clippy` 强制；单元测试 + 集成测试。
- 统一错误处理：Rust 端 `Result` + 自定义错误码；前端统一 `ApiResult` 类型；IPC 错误结构一致。
- 统一日志：Rust 端 `tracing`，分级输出到文件；前端 `console` 封装，生产关闭。
- 测试矩阵（对应起项.md §3.5）：单元（设备数据/状态/分组/DB/配置）、集成（Veyon 检测/连接/帧抓取/持久化）、回归、异常（断网/停服/IP 变更/超时/认证失败）。

---

## 7. 推荐安装的开源 Skills

> 调研结论：用户已提供 `project-template`（`.agentdocs` + `AGENTS.md` 体系）作为项目规范载体。**不建议引入外部 Skill 仓库**（会带来维护成本与版本漂移，且其规则未必贴合 Veyon 场景）。优先在 `.agentdocs/rules/` 自建精简规则。以下为调研到的可参考资源，仅作理念借鉴，不直接安装。

| 名称 | GitHub / 地址 | 用途 | 适用技术栈 | 本项目是否采用 |
|---|---|---|---|---|
| mindrally/skills → `tauri-development/SKILL.md` | `github.com/mindrally/skills` | Tauri + React + Tailwind + Rust 开发步骤与原则 | Tauri / React / Rust | 仅参考理念，不安装 |
| @hexjasur/agents-md | `npmjs.com/package/@hexjasur/agents-md` | 一键注入 React / Tauri 项目规则与 Agent Skills | React / Tauri | 不安装（避免外部依赖），规则自建 |
| AGENTS.md 最佳实践 | `github.blog` 「How to write a great agents.md」 | AGENTS.md 编写方法 | 通用 | 已采纳其理念（用户模板即 AGENTS.md 体系） |

**采用策略**：成熟通用 Skill（编码规范、UI 设计、代码审查、测试）以**自建精简版**写入 `.agentdocs/rules/`；项目专属 Skill（Veyon 集成、桌面 IPC、性能）同样自建。理由：本项目技术组合（Tauri2 + Veyon WebAPI + 100+ 缩略图）高度特化，外部通用 Skill 覆盖不足且易冲突。

---

## 8. 每个 Skill 的具体用途与适用栈

| Skill | 用途 | 适用栈 | 状态 |
|---|---|---|---|
| UI Design | 深色工作台视觉体系、状态色、组件复用、高密度可读性 | React / Tailwind | 待自建 |
| Code Standards | 命名/分层边界/类型/错误处理/IPC 命名/依赖管理 | TS / Rust | 待自建（基于模板 `coding-standards.md` 填充） |
| Code Cleanup | 去重/删无用代码/简化过度抽象，不改业务行为 | 全栈 | 待自建 |
| Code Review | 正确性/架构/安全/性能/稳定性审查 + P0–P3 分级 | 全栈 | 待自建 |
| Testing & Debugging | 单元/集成/回归/异常测试矩阵 + 调试闭环 | TS / Rust | 待自建 |
| Performance Profiling | 100+ 缩略图压测梯度、CPU/内存/带宽/画面刷新观测 | Rust / 网络 | 待自建（项目专项） |
| Veyon Integration | WebAPI/CLI 调用规范、连接管理、凭证安全、能力边界 | Rust / Veyon | 待自建（项目专项） |
| Desktop Architecture & IPC | Tauri 主/渲染边界、IPC 命令规范、子进程生命周期、防注入 | Tauri / Rust | 待自建（项目专项） |

---

## 9. 功能重叠分析

| Skill A | 易重叠方向 | 边界划分 |
|---|---|---|
| UI Design | Code Standards | UI Design 只管「视觉与交互规范」；Code Standards 管「代码实现规范」。组件长什么样归前者，组件怎么写归后者 |
| Code Standards | Code Cleanup | Standards 约束**新写**代码；Cleanup 处理**已有**代码的清理。清理时不改行为、不顺便升级风格 |
| Code Cleanup | Code Review | Cleanup 是主动重构动作；Review 是对改动的检查动作。Review 发现的问题可触发 Cleanup，但二者分离 |
| Testing | Code Review | Testing 负责「写与跑测试」；Review 负责「审代码质量」。测试通过不豁免审查，反之亦然 |
| Performance | Code Review | Performance 是专项深度分析（压测/ profiling）；Review 只做常规性能目测。专项问题进 Performance |
| Veyon Integration | Desktop Architecture | Veyon 管「外部引擎能力与调用」；Desktop 管「Tauri 内部架构与 IPC」。WebAPI 客户端代码放 Veyon 适配层，IPC 契约归 Desktop |

**无外部 Skill 完整覆盖其他 Skill 的情况，不存在重复安装问题**（因均为自建）。

---

## 10. 需要自建的专项 Skills

以下为本项目特有、外部通用 Skill 无法覆盖的能力，必须自建：

1. **Veyon Integration** — WebAPI 端点清单与调用封装、`connection-uid` 生命周期、AuthKeys 凭证管理、CLI 调用规范、能力边界白名单（哪些能做哪些不能）、错误码映射。
2. **Desktop Architecture & IPC** — Tauri 2 主/渲染进程边界、`domain:action` 命令注册三处同步、事件流用于高频画面、子进程（veyon-cli）生命周期与防注入、凭证不下发渲染层。
3. **Performance Profiling（多设备缩略图专项）** — 10/30/50/100/200 台压测梯度、每阶段记录 CPU/内存/带宽/画面刷新/掉线/长稳；强调「不能只看 CPU 内存，必须看实际画面刷新效果」。

通用类（UI / Standards / Cleanup / Review / Testing）亦自建精简版，但可直接在 `project-template` 的 `.agentdocs/rules/coding-standards.md`、`pitfalls.md` 基础上填充。

---

## 11. 推荐安装（建设）顺序

按依赖关系与风险优先级：

**第一阶段：基础工程规范（项目初始化时同步）**
1. Code Standards（先定规则再写代码）
2. UI Design（先定视觉再画页面）
3. Code Review

**第二阶段：代码质量**
4. Code Cleanup
5. Testing & Debugging

**第三阶段：性能与架构**
6. Performance Profiling
7. Desktop Architecture & IPC

**第四阶段：项目专项（Veyon 接入前）**
8. Veyon Integration

> 「安装」在此指**在 `.agentdocs/` 下创建对应规则文档并在 `index.md` 登记**，不是下载外部包。

---

## 12. Skills 目录组织方案

**采用用户 `project-template` 的 `.agentdocs/` 体系**（与起项.md 建议的 `.agents/skills/` 不同，以用户实际模板为准）。项目初始化后结构：

```
d:\veyon\
├── AGENTS.md                      # AI 行为入口（从模板填充占位符）
├── README.md                      # 人类向说明（从模板填充）
├── .agentdocs\
│   ├── index.md                   # 知识库索引（填充快速命令/架构表/ADR 表）
│   ├── architecture\
│   │   ├── overview.md            # 架构总览（填技术栈/模块/数据流）
│   │   ├── frontend.md            # 界面层
│   │   ├── backend.md             # Rust 主进程/Veyon 适配/DB
│   │   └── api.md                 # Veyon WebAPI + CLI 接口契约
│   ├── domain\product.md          # 设备/分组/状态等领域概念
│   ├── rules\
│   │   ├── coding-standards.md    # 编码规范（填充）
│   │   ├── ui-design.md           # 【新增】UI 设计规范
│   │   ├── code-review.md         # 【新增】审查清单
│   │   ├── testing.md             # 【新增】测试与调试规范
│   │   ├── veyon-integration.md   # 【新增】Veyon 集成专项
│   │   ├── desktop-ipc.md         # 【新增】桌面架构与 IPC 专项
│   │   ├── performance.md         # 【新增】性能压测专项
│   │   └── pitfalls.md            # 踩坑记录（随项目填充）
│   ├── decisions\                 # ADR
│   │   ├── _template.md
│   │   └── ADR-001-veyon-thumbnail-via-webapi.md   # 【新增】缩略图方案决策
│   └── workflow\                  # 任务文档
│       ├── _template.md
│       └── done\
├── src\                           # React 前端（待初始化）
├── src-tauri\                     # Rust 主进程（待初始化）
├── docs\
│   └── SKILLS_AUDIT.md            # 本报告
└── tests\                         # 测试（待初始化）
```

> 专项 Skill 以 `.agentdocs/rules/*.md` 文档形式存在，并在 `index.md`「何时读什么」表中登记触发条件。不引入 `.agents/` 目录，避免双轨。

---

## 13. 后续实施计划（与起项.md 四阶段对齐）

| 阶段 | 目标 | 关键交付 | 前置条件 | 状态 |
|---|---|---|---|---|
| 0. 审计 | 完成能力审计与规范方案 | 本报告 `docs/SKILLS_AUDIT.md` | — | ✅ 本次完成 |
| 1. 项目初始化 | 搭建基础工作台 UI + 本地 DB | Tauri2+React+TS 骨架、左侧导航/顶栏/监控总览/设备管理/分组页、SQLite、`.agentdocs` 知识库填充 | 安装 Rust 工具链 | ⏳ 待执行（需 Rust） |
| 2. Veyon 接入 | 从模拟数据切真实设备 | 环境检测、服务状态、WebAPI 抓帧、单机远程查看、≥10 台真实设备验证 | 安装 Veyon 4.11.6 + 客户端部署 | ⏳ 待执行 |
| 3. 规模化验证 | 100+ 设备压测 | 性能测试报告（真实设备，非虚拟） | 阶段 2 通过 | ⏳ 待执行 |
| 4. 直播间专用功能 | OBS/直播伴侣检测、黑屏/冻结检测、告警 | 自研采集模块（非 Veyon 能力） | 阶段 3 稳定 | ⏳ 暂不纳入首期 |

**首期交付标准（起项.md §八）中与代码相关的条目均为「待实现」**：Windows 桌面端运行、深色 UI、监控总览/设备管理/分组页、SQLite 持久化、Veyon 环境/服务检测、真实设备接入、≥10 台验证、单机桌面查看——全部依赖阶段 1–2。

---

## 14. 尚未实现 / 待验证 清单（诚实标注）

以下能力**当前均不具备**，不得描述为已实现：

- [ ] 项目代码骨架（Tauri / React / Rust / SQLite）—— **尚未初始化**
- [ ] Rust 工具链 —— **本机未安装**
- [ ] Veyon 安装与客户端部署 —— **本机未安装**
- [ ] 设备在线状态真实数据 —— 待 WebAPI `/hoststate` 接入验证
- [ ] 桌面缩略图真实画面 —— 待 WebAPI `/framebuffer` 接入验证
- [ ] 单机远程查看/控制 —— 待 `veyon-cli remoteaccess` 验证
- [ ] 10 台以上真实设备接入 —— 待阶段 2
- [ ] 100 台规模化性能 —— 待阶段 3，**待技术验证**
- [ ] OBS/直播伴侣运行状态检测 —— **非 Veyon 能力，待自研，不纳入首期**
- [ ] 黑屏/画面冻结检测 —— **待自研，不纳入首期**
- [ ] 开源 Skill 的实际安装与启用 —— 本审计**未下载、未安装、未启用**任何 Skill

---

## 15. 审计结论

1. **项目技术路线成立**：Veyon WebAPI（官方支持）解决了缩略图与在线状态获取，CLI 解决配置与远程查看，无需自研屏幕采集或嵌入 Qt。起项.md 的核心担忧已通过官方文档验证有解。
2. **最大不确定性是规模化性能**（100+ 并发抓帧），必须在阶段 3 用真实设备压测验证，不能用虚拟设备代替。
3. **当务之急是补齐环境**：安装 Rust 工具链与 Veyon 4.11.6，否则阶段 1（项目初始化编译）与阶段 2（真实设备接入）均无法执行。
4. **规范体系建议内建**：以用户 `project-template` 的 `.agentdocs` 为载体，在项目初始化时同步填充 8 类规则，不引入外部 Skill 仓库。
5. **本报告完成后，按用户确认范围，不停留等待，立即进入项目初始化与搭建**。

---

*本报告为只读审计产物。后续所有代码写入、配置修改、依赖安装，将在用户确认构建方案后按阶段执行。*
