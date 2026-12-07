# 简流-Desktop Mon（局域网 PC 监控工作台）

基于 Veyon 的局域网 PC 桌面集中监控工作台：在一台 Windows 管理工作站上集中预览、管理 100 台级直播电脑的桌面画面与在线状态，支持设备分组、搜索筛选、单机大屏查看与截屏录屏。复用 Veyon 原生能力（WebAPI 抓帧 + CLI 配置/服务检测），不重复开发屏幕采集底层。

## 功能

| 功能 | 说明 |
| --- | --- |
| 监控总览 | 每页 30 台分页；固定 260px 卡片、按窗口宽度自适应列数；只刷新当前页，其它页仅做低频状态查询 |
| 设备管理 | 管理机统一增删改、IP/主机名/备注、分组归属、Agent JSON 导入与操作审计 |
| 分组管理 | 管理机统一分组新增、修改与删除，控制台按分组筛选 |
| 集中认证与同步 | 固定管理机集中账号/单端会话，控制台快照 + 增量同步设备与分组 |
| COS 归档 | 管理机独占腾讯云 COS 配置，异步归档快照和 JSONL 日志，支持预复制换桶校验 |
| 大屏查看 | 应用内覆盖层：全部屏幕 contain 完整显示、单屏点击放大（滚轮缩放/拖拽平移）、截屏（PNG）、录屏（MP4）保存到桌面；只看不控 |
| 异常记录 | 设备离线、连接失败、画面获取失败、服务异常的落库与展示 |
| 系统设置 | Veyon 路径、WebAPI 端口、画面刷新间隔、JPEG 质量与宽度、AuthKeys 配置 |
| Veyon 集成 | 安装/服务/WebAPI 状态检测、真实桌面缩略图、真实在线状态、大屏查看 |

## 环境要求

- Windows 10/11 64 位
- Node.js ≥ 20（开发用）
- Rust 工具链（rustc/cargo，通过 rustup 安装）— **编译必需**
- Veyon 4.11.6（管理端 + 被管客户端）— **真实设备验证必需**
- 管理端与客户端在同一可信局域网

## 开发运行

```bash
npm install
npm run tauri dev
```

前端源码在 `src/`，Rust 主进程在 `src-tauri/`。改动前端热更新；改动 Rust 后 Tauri 会自动重新编译。

## 构建与打包

```bash
npm run tauri build
npm --prefix manager run tauri build
```

控制台与管理机均生成 NSIS 安装包；构建产物统一按下列名称交付到 `deploy/release/`：`JL-D-Agent.exe`、`JL-D-Console.exe`、`JL-D-Manager.exe`。使用独立 `CARGO_TARGET_DIR` 时，原始 bundle 位于对应 target 目录。

- 版本号维护位置：`package.json` 与 `src-tauri/tauri.conf.json` 的 `version`
- 固定标识（不可变更）：appId `io.livemon.workbench`、产品名 `简流-Desktop Mon`、数据库 `livemon.db`

## 配置说明

运行期监控配置存于控制台本地 SQLite（`livemon.db` 的 settings 表），通过「系统设置」页修改并热生效。账号、设备权威数据、版本/审计和 COS 配置由独立管理机维护。

- 开发环境：控制台数据库位于 Tauri app data 目录（`%APPDATA%\io.livemon.workbench\livemon.db`），管理机使用独立 appData 与 `manager.db`
- 敏感信息：AuthKeys 私钥加密存储，仅控制台主进程内存持有，不进入渲染层与日志；COS SecretId/SecretKey 仅在管理机 UI 输入并由 Rust DPAPI 加密保存

## Veyon 部署（被管客户端）

1. 安装 Veyon 4.11.6
2. 管理端生成 AuthKeys 密钥对，公钥分发到各客户端
3. 各客户端启用 WebAPI：`veyon-cli config set WebAPI/HttpServerEnabled true`（默认端口 11080）
4. 启动 Veyon Service：`veyon-cli service start`

配置要求与已知限制见 `.agentdocs/rules/veyon-integration.md`。

## 目录结构

```
d:\veyon\
├── src\                  # React + TS 前端（UI、状态、IPC 调用）
├── src-tauri\            # 控制台 Rust 主进程（认证客户端、同步、Veyon、SQLite、IPC）
├── manager\              # 独立固定管理机（账号/会话、权威设备库、审计、COS 归档）
├── crates\               # 控制台与管理机共享协议 crate
├── deploy\               # 三程序安装包与 Agent 离线安装资源
├── .agentdocs\           # AI 知识库（架构/规则/ADR）
├── .trae\specs\          # 产品规格与实施计划
└── docs\                 # 工程文档（SKILLS_AUDIT 等）
```

## 部署形态

三个独立安装包均已生成到 `deploy/release/`；本地打包完成不代表现场端到端验收完成：

| 安装包 | 安装对象 | 状态 |
| --- | --- | --- |
| 被监控端 Agent 安装包 | 局域网内每台被监控 PC | 已生成 `deploy/release/JL-D-Agent.exe`（Veyon 客户端 + 公钥 + WebAPI + 服务 + 防火墙），安装器预演通过 |
| 控制台安装包 | 机房控制机 | 已生成 `deploy/release/JL-D-Console.exe`（集中认证、设备同步与 Veyon 监控） |
| 固定管理机安装包 | 唯一权威管理机 | 已生成 `deploy/release/JL-D-Manager.exe`（账号/会话、设备权威库、审计与 COS 归档），含 TCP 47650 / UDP 47651 防火墙安装钩子 |

真实多控制台、真实 COS、断公网恢复、换桶、电源状态及实际提权安装验收仍按 Task 23 执行。COS 真实凭证只由用户在管理机界面输入，不写入仓库或安装包。

重新生成 Agent 安装器：

```powershell
powershell -ExecutionPolicy Bypass -File deploy\agent-installer\build.ps1
```

**关键约束：被监控端不安装 Agent，控制台就无法监控该 PC**——没有 Veyon Server/WebAPI，既拿不到画面也拿不到在线状态。Agent 安装完成后会在桌面生成 `JL-D-Device-<计算机名>.json`，拷到控制机后在「设备管理」→「导入设备」即可，无需手填 IP。安装步骤见 [deploy/agent-installer/README.md](deploy/agent-installer/README.md)。

## 更多文档

- 界面与部署说明：[docs/UI.md](docs/UI.md)
- 面向 AI 代理的项目知识库：[.agentdocs/index.md](.agentdocs/index.md)
- 产品规格与任务：`.trae/specs/veyon-live-monitor-workbench/`
