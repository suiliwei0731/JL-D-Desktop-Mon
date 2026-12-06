# 测试与调试规范

## 测试范围

### 单元测试
- 前端：设备数据处理、状态转换、筛选/分组逻辑、配置校验（Vitest）
- Rust：devices/groups/settings repository CRUD、IP/主机名校验、Veyon 错误码映射、连接状态机（`cargo test`）

### 集成测试
- Veyon 环境检测（已装/未装分支）
- WebAPI 客户端：认证获取 connection-uid、framebuffer 抓取（用 mock HTTP 服务，不依赖真机）
- IPC 命令端到端（前端 invoke → 主进程 → DB）
- 设备信息持久化（写后重启读）

### 回归测试
- 设备管理 CRUD、分组移动、搜索筛选、监控总览渲染、单机查看、设置保存

### 异常测试（真机/仿真）
- 设备断网、Veyon Service 停止、IP 变更、连接超时、认证失败、管理端重启、客户端异常退出
- 验证：仅影响单设备、不全局崩溃、异常记入 alerts、恢复后自动重连

## 调试闭环

定位问题必须遵循：
1. **复现**：明确步骤与环境
2. **收集日志**：Rust `tracing` 日志 + 前端 console + （必要时）Veyon 自身日志
3. **分析调用链**：前端 → IPC → 适配层 → WebAPI/CLI/DB
4. **确认根因**：不得在根因不明时大面积改代码
5. **最小修复**：只改根因相关
6. **验证修复**：复现步骤不再出现
7. **回归测试**：相关功能不被破坏

新踩的坑：验证后写入 `.agentdocs/rules/pitfalls.md`（症状→根因→预防→关联文件）。

## 真机验证记录

首期必须用真实设备验证（≥10 台），不得以虚拟设备或静态图片代替。记录：设备数、运行时长、断网/恢复、异常与恢复、管理端 CPU/内存。格式见 Task 11。

## 命令

- 前端测试：`npm run test`（Vitest）
- 类型检查：`npx tsc --noEmit`
- Rust 测试：`cargo test`（在 `src-tauri`）
- Rust 检查：`cargo clippy -- -D warnings`、`cargo fmt --check`
