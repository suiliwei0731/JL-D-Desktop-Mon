# ADR-001：桌面缩略图通过 Veyon WebAPI 获取，首期采用 Local 模式

- **状态**：已决定（方案已定，待代码落地）
- **日期**：2026-12-06
- **类别**：依赖工具 / 架构组织
- **相关文档**：`docs/SKILLS_AUDIT.md` §4.3、`.agentdocs/rules/veyon-integration.md`、`起项.md` §5.3

## 背景

工作台需要在自定义 Tauri UI 的网格中展示每台被管设备的桌面缩略图。`起项.md` §5.3 提出三种路径并要求先评估，且明确禁止「未经验证就假设 Veyon 提供某种 API」、禁止用「截图轮询、窗口嵌入等不稳定方式」。需要确定缩略图的官方支持获取方式与部署模式。

## 方案

经核实 Veyon 官方文档（`docs.veyon.io`，Veyon 4.11.6）：

- **Veyon 4.5+ 提供 WebAPI 插件**，其中 `GET /api/v1/framebuffer?format=jpeg&quality=&width=` 返回桌面帧图像（带 `Connection-Uid` 头），`GET /api/v1/hoststate/<HOST>` 返回在线状态。这是官方支持的 HTTP 接口，非外部截图。
- Veyon Master 是独立 Qt 应用，**无官方嵌入组件/SDK**，排除「直接嵌入原生监控界面」。
- `veyon-cli remoteaccess view <ip>` 可打开原生实时窗口，用于「单机大图查看」，但不适合多设备网格。

### 决定

1. **多设备缩略图数据源 = Veyon WebAPI `/framebuffer`**（方案 C 的官方支持版本），由 Rust 主进程轮询抓取，通过 Tauri 事件下发前端渲染。
2. **单机实时查看/控制 = `veyon-cli remoteaccess view/control`**（方案 B），打开 Veyon 原生窗口。
3. **首期部署模式 = Local**：每台客户端启用 WebAPI（`WebAPI/HttpServerEnabled=true`，默认端口 11080），管理端直连各客户端 HTTP。理由：10–50 台规模下部署简单、易验证；可信局域网内 HTTP 明文可接受。
4. **100+ 规模化时重新评估 Proxy 模式**：管理端跑 `veyon-cli webapi runserver` 作为单点代理，便于连接池/限流/凭证集中，降低管理端连接数。该决策在规模化压测前以新 ADR 确认。

## 原因

- WebAPI 是官方插件、走 Veyon 原生帧缓冲编码（Qt 图像格式），比外部截图稳定高效，且可参数化画质/尺寸。
- Local 模式避免了每客户端部署 TLS 证书的负担（HTTPS 启用时的要求），首期落地最快。
- 保留 Proxy 模式作为规模化升级路径，不在首期过度设计。

## 禁止

- 禁止用外部截图（如 PrintWindow、BitBlt 轮询）或窗口嵌入（SetParent）替代 WebAPI——除非后续 ADR 重新评估并批准。
- 禁止虚构 Veyon API；所有调用必须能溯源到官方文档。
- 禁止用静态图片/动画冒充真实桌面缩略图作为交付。
- 禁止在未压测的情况下宣称支持 100+ 台。

## 待验证项

- Local 模式下 10 台真实设备的抓帧稳定性与管理端资源占用（Task 11）。
- connection-uid 3h 过期与 60s 空闲断开的自动重连可靠性（Task 9）。
- 100+ 台时 Local 模式是否成为瓶颈，是否切换 Proxy（后续阶段）。
