# AI 代理行为规范

本文件是项目的 AI 代理入口，只写长期有效的约束。项目事实写入 `.agentdocs/`，不要写在这里。

## 项目概况

- 项目：Veyon 直播间设备集中监控工作台，在一台 Windows 管理工作站上集中预览与管理局域网内 10 台以上直播电脑的桌面画面与在线状态。
- 技术栈：Tauri 2（桌面框架）/ React 18 + TypeScript（渲染层）/ Tailwind CSS + shadcn/ui（样式与组件）/ Rust（主进程）/ SQLite（本地存储）/ Veyon 4.11.6（底层监控引擎，通过 WebAPI + CLI 集成）。
- 模块划分：`src/`（React UI 与前端状态）负责界面与交互；`src-tauri/src/`（Rust 主进程）负责 Veyon 适配、SQLite 持久化、IPC、凭证与定时调度。
- 关键外部依赖：Veyon（WebAPI 抓桌面帧与在线状态、`veyon-cli` 做配置/服务检测/远程查看）用于设备监控与远程访问。
- 知识库入口：`.agentdocs/index.md`。
- 规格与任务：`.trae/specs/veyon-live-monitor-workbench/`（spec.md / tasks.md）。
- 工程审计：`docs/SKILLS_AUDIT.md`。

## 项目硬约束

> 只保留「改错会真实出事」的条目，格式为「约束 → 后果」。

- 构建：修改 `src/` 后须重新构建前端；修改 `src-tauri/` 后必须执行 `cargo check` / `npm run tauri build`，否则运行结果不生效；`src-tauri/target/` 与 `dist/` 不入库。
- 技术栈：不得擅自更换 Tauri 2 / React / Rust / SQLite / Veyon 技术路线 → 后果：架构漂移、偏离已批准规格。
- Veyon 能力：不得虚构 Veyon API，不得修改 Veyon 核心源码；缩略图必须来自真实设备，禁止用静态图/模拟数据冒充真实功能 → 后果：交付造假。
- 凭证安全：AuthKeys 私钥只允许存在于 Rust 主进程内存与加密配置中，不得进入渲染进程、不得明文写日志 → 后果：密钥泄露。
- 分层边界：渲染进程（`src/`）不得直接发起网络请求、不得直接读写文件、不得持有私钥，必须经 Tauri IPC → 后果：架构混乱与安全风险。
- IPC：新增 Tauri command 必须在主进程注册、前端 types 声明、调用处三处同步，命名沿用 `domain:action`（如 `device:list`、`veyon:frame`）→ 后果：运行时找不到命令。
- 固定标识：appId `io.livemon.workbench`、产品名 `简流-Desktop Mon`、数据库文件 `livemon.db` 不可变更 → 后果：影响已安装用户升级与数据迁移。
- 改代码前先读 `.agentdocs/rules/coding-standards.md`；改 Veyon 相关代码先读 `.agentdocs/rules/veyon-integration.md`；改 IPC 先读 `.agentdocs/rules/desktop-ipc.md`；改 UI 先读 `.agentdocs/rules/ui-design.md`。

## 代码质量与开发原则

### 质量要求

- 只改动必要的部分，优先复用现有成熟代码，避免重复造轮子。
- 架构设计时让边界情况自然融入常规逻辑，而不是单独打补丁。
- 单个代码文件不超过 1000 行，否则应当进行功能拆分。
- 保持代码简单直观，不过度设计复杂架构方案。
- 代码应表达实际逻辑，结构清晰，不保留不再使用的代码，不留无用的混淆项，避免未来维护困惑。
- 在代码文件中使用与用户沟通一致的语言撰写简明专业的代码注释。
- 不要出现中文乱码；文件统一 UTF-8。

## 文档与记忆

使用文档与记忆来沉淀背景信息、对齐执行约束。
所有文档与记忆都采用 Markdown 格式，存放于 `.agentdocs/` 及其子目录下，仅面向 AI 代理使用，不包含任何人类向说明。

## 任务处理指南

- 当需求不明确时，在继续之前向用户提出问题来澄清需求。
- 对于用户提出的设想和意见，结合项目情况进行全面客观的分析，而不是一味遵循。
- 对于复杂任务，在分析和规划阶段先从宏观抽象层面厘清问题，再回到具体执行步骤。
- 对于复杂任务（例如涉及多个模块或跨领域变更），必须先制定分阶段实施计划并创建任务文档，然后按阶段使用 Planning Tool 规划并推进执行。每完成一个阶段，必须更新文档中的 TODO 状态。
- 当问题超过三次修改仍未解决时，应回到三次修改之前重新审视，分析并探索与失败尝试不同的方案。
- 若当前任务可能需要了解跨模块约束、设计约定、使用规范或历史决策时，应先查阅 `.agentdocs/index.md`，再按索引定位并阅读相关文档。
- 在所需文档缺失时，参照「文档创建与更新原则」补齐。

文档创建与更新原则：

- 不要创建工作汇报或任务总结性质的文档，无使用场景。
- 新增的文档都必须在索引文档中分类并记录。
- 如果已有相关文档或记忆，优先更新现有内容而非新建。
- 更新文档或记忆时，应按照原格式重新组织整理文件，而非单纯追加在末尾。
- 如缺少索引文档 `.agentdocs/index.md`，先初始化索引文档，并补齐基础技术治理信息。

### 文档

- 架构文档：`.agentdocs/architecture/`（overview/frontend/backend/api）。
- 领域文档：`.agentdocs/domain/product.md`。
- 技术规则：`.agentdocs/rules/`（coding-standards / ui-design / code-review / testing / veyon-integration / desktop-ipc / performance / pitfalls）。
- 架构决策记录（ADR）：`.agentdocs/decisions/ADR-NNN-*.md`。
- 任务文档：`.agentdocs/workflow/YYMMDD-简述.md`。

### 任务回顾

在任务完成呈现最终消息前，必须进行以下任务回顾：

- 根据任务执行情况判断是否需要形成或更新文档/记忆：若产出新的可复用模式、跨文件约束或关键决策，则写入对应文档。
- 如当前任务有对应文档，检查并更新对应文档内的 TODO 完成情况。
- 检查索引文档中所有的「当前任务文档」，如该文档对应开发已全部完成，则将该文档移动至 `.agentdocs/workflow/done/`，并从「当前任务文档」部分移除。

## 硬规则

- 默认使用中文沟通、说明和评审。
- 修改代码前，先给出可选方案并等待确认（已批准的 spec/tasks 范围内的实现可直接执行，超范围变更须重新确认）。
- 未经确认，不进行实质性代码写入、删除、迁移、重构。
- 不得覆盖、回滚或污染用户已有未提交改动。
- 新发现的稳定约定，需要提示是否沉淀到公共规范。
- 不要猜测我的意图，任何不明确的地方都必须都向我提问。

## 沟通原则

- 与用户的所有回复与沟通，文档与代码注释均使用中文，必要时可保留英文专业名词，并在首次出现时附简要中文注释。
