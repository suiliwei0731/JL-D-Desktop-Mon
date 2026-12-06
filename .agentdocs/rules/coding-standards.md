# 编码标准

本文件是本项目的硬约定，与根目录 `AGENTS.md` 一致；冲突时以 `AGENTS.md` 为准。

## 通用

- 只改必要部分，优先复用现有实现；不做与需求无关的重构
- 单个代码文件不超过 1000 行，超出应拆分
- 不保留不再使用的代码、变量、样式；不留混淆项
- 注释与沟通使用中文；代码标识符用英文；专业名词首次出现可附中文说明
- 禁止出现中文乱码；文件统一 UTF-8

## 分层与边界

- 渲染层（`src/`）**不得**直接访问网络/文件/私钥，必须经 Tauri IPC（`invoke` / 事件）
- Veyon 调用**不得**散落在 UI 或业务组件中，必须集中在 `src-tauri/src/veyon/` 适配层
- 新增 Tauri command 必须三处同步：主进程注册（`#[tauri::command]` + `invoke_handler`）、`src/types` 类型声明、前端 `src/services` 调用，否则运行时不生效
- 命令 invoke 字符串使用 snake_case（如 `device_list`、`settings_get`、`veyon_detect`），参数键名与 Rust 形参名精确一致；事件通道可沿用 `domain:action` 语义命名（如 `veyon://frame/<id>`），不要随意改名
- SQLite 访问集中在 `src-tauri/src/db/`，业务层不得直连数据库

## TypeScript（前端）

- 启用严格模式（`strict: true`），禁止用 `any` 绕过类型；确需未知类型用 `unknown` + 类型守卫
- 领域类型集中在 `src/types/`，与 Rust 结构体字段一一对应，不同步不得合并
- 组件函数式 + Hooks；状态管理用 zustand，避免 prop drilling
- 不吞异常：IPC 调用失败必须有 UI 反馈或写 alerts

## Rust（主进程）

- 通过 `cargo clippy -- -D warnings` 与 `cargo fmt --check`，零警告
- 错误处理用 `thiserror` 定义错误类型，函数返回 `Result`；禁止 `.unwrap()`/`.expect()` 在生产路径（测试除外）
- 子进程（`veyon-cli`）参数必须校验，禁止把用户输入直接拼进命令字符串（防注入），用参数数组形式
- 日志用 `tracing`，按级别；敏感字段（私钥、connection-uid、密码）必须脱敏
- 异步用 `tokio`；轮询调度避免阻塞主线程

## 配置

- 运行期设置存 SQLite `settings` 表，可在 UI 修改并热生效；新增配置项必须提供兜底默认值，缺失时不能崩溃
- Veyon 安装路径、WebAPI 端口等自动检测，允许用户在设置页覆盖
- 开发环境（`tauri dev`）与安装版的 app data 路径差异由 Tauri `app_data_dir` 统一处理

## 敏感信息

- AuthKeys 私钥只允许出现在主进程内存 + 加密配置（`src-tauri/src/config`），不得进入渲染进程、不得明文落盘、不得出现在日志
- connection-uid、密码不得写日志
- CLI 调用的 stderr 捕获后用于诊断，但同样需脱敏

## 构建与发版

- 修改 `src-tauri/` 后必须执行 `cargo check`；改前端后 `tsc --noEmit`
- `src-tauri/target/`、`dist/`、`node_modules/` 不入库
- 发版执行 `npm run tauri build`，版本号同步改 `package.json` / `tauri.conf.json` / `Cargo.toml`
- appId `io.livemon.workbench`、DB 名 `livemon.db` 不可修改，否则无法覆盖升级
- 改 `tauri.conf.json` 配置后需重新打包，安装包内是打包时的副本

## 依赖

- 核心依赖：Tauri 2、React 18、TypeScript、Tailwind、shadcn/ui、rusqlite（或 sqlx）、tokio、reqwest、thiserror、tracing
- 新增依赖先评估体积与许可证，引入前确认没有更轻量的现有方案；不得引入未审核的第三方包
- 禁止引入与已选技术栈冲突的重复库（如同时用两个状态管理库）

## 命名与注释

- 文件：TS/React 用 PascalCase 组件名、camelCase 工具函数；Rust 用 snake_case 文件名
- 常量：大写下划线（前端 `SCREAMING_SNAKE_CASE`，Rust `SCREAMING_SNAKE_CASE`）
- 注释说明「为什么」，不复述「做了什么」；复杂业务逻辑块前写中文注释

## 文档

- 新增/修改跨模块约定时，同步更新 `.agentdocs/` 对应文档
- 重要架构决策写 ADR（`.agentdocs/decisions/`），并在 `index.md` 的 ADR 表登记
- 新文档必须在 `.agentdocs/index.md` 登记
