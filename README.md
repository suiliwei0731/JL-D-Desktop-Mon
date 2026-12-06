# 简流-Desktop Mon（局域网 PC 监控工作台）

基于 Veyon 的局域网 PC 桌面集中监控工作台：在一台 Windows 管理工作站上集中预览、管理 100 台级直播电脑的桌面画面与在线状态，支持设备分组、搜索筛选、单机监控。复用 Veyon 原生能力（WebAPI 抓帧 + CLI 远程访问），不重复开发屏幕采集底层。

## 功能

| 功能 | 说明 |
| --- | --- |
| 监控总览 | 每页 30 台分页；固定 260px 卡片、按窗口宽度自适应列数；只刷新当前页，其它页仅做低频状态查询 |
| 设备管理 | 手动增删改、IP/主机名/备注、分组归属、连接测试 |
| 分组管理 | 分组新增与删除、按分组筛选 |
| 单机监控 | 弹 Veyon 原生远程窗口，初始为查看模式，窗口工具栏可切换控制；全局同时只允许一个会话 |
| 异常记录 | 设备离线、连接失败、画面获取失败、服务异常、单机监控打开的落库与展示 |
| 系统设置 | Veyon 路径、WebAPI 端口、画面刷新间隔、JPEG 质量与宽度、AuthKeys 配置 |
| Veyon 集成 | 安装/服务/WebAPI 状态检测、真实桌面缩略图、真实在线状态、原生单机监控 |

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
```

产物位于 `src-tauri/target/release/bundle/`（Windows 安装包）。

- 版本号维护位置：`package.json` 与 `src-tauri/tauri.conf.json` 的 `version`
- 固定标识（不可变更）：appId `io.livemon.workbench`、产品名 `简流-Desktop Mon`、数据库 `livemon.db`

## 配置说明

运行期配置存于本地 SQLite（`livemon.db` 的 settings 表），通过「系统设置」页修改并热生效。

- 开发环境：数据库位于 Tauri app data 目录（`%APPDATA%\io.livemon.workbench\livemon.db`）
- 敏感信息：AuthKeys 私钥加密存储，仅主进程内存持有，不进入渲染层与日志
- 单机监控依赖当前 Windows 用户能读取私钥文件，需管理员执行：
  `icacls "C:\ProgramData\Veyon\keys\private\<key>\key" /grant "<计算机名>\<用户名>:R"`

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
├── src-tauri\            # Rust 主进程（Veyon 适配、SQLite、IPC、调度、图标）
├── deploy\               # 被监控端离线安装包（客户端脚本、公钥、Veyon 安装包）
├── .agentdocs\           # AI 知识库（架构/规则/ADR）
├── .trae\specs\          # 产品规格与实施计划
└── docs\                 # 工程文档（SKILLS_AUDIT 等）
```

## 部署形态

目前被监控端 Agent 安装器已可用，控制机安装包待测试完成后封装：

| 安装包 | 安装对象 | 状态 |
| --- | --- | --- |
| 被监控端 Agent 安装包 | 局域网内每台 PC | 已生成 `deploy/release/JL-D-Desktop-Mon-Agent-Setup-0.1.0.exe`（Veyon 客户端 + 公钥 + WebAPI + 服务 + 防火墙） |
| 工作台安装包 | 机房控制机 | 待封装；当前以源码方式运行（`npm run tauri dev`） |

重新生成 Agent 安装器：

```powershell
powershell -ExecutionPolicy Bypass -File deploy\agent-installer\build.ps1
```

**关键约束：被监控端不安装 Agent，控制台就无法监控该 PC**——没有 Veyon Server/WebAPI，既拿不到画面也拿不到在线状态。Agent 安装完成后会在桌面生成 `JL-D-Device-<计算机名>.json`，拷到控制机后在「设备管理」→「导入设备」即可，无需手填 IP。安装步骤见 [deploy/agent-installer/README.md](deploy/agent-installer/README.md)。

## 更多文档

- 界面与部署说明：[docs/UI.md](docs/UI.md)
- 面向 AI 代理的项目知识库：[.agentdocs/index.md](.agentdocs/index.md)
- 产品规格与任务：`.trae/specs/veyon-live-monitor-workbench/`
