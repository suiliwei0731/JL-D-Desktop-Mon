# 外部接口：Veyon WebAPI + CLI

本文件记录监控引擎 Veyon 4.11.6 的外部接口。所有 Veyon 调用必须溯源官方文档（`docs.veyon.io`），不得虚构接口。独立管理机协议和腾讯云 COS 归档不属于 Veyon API，见 `architecture/manager.md`、ADR-004 和 ADR-005。

## Veyon WebAPI（HTTP，默认端口 11080）

- 首期模式：**Local** —— 每台被管客户端启用 WebAPI，管理端直连 `http://<client_ip>:11080`。
- 规模化（100+）时评估切换 **Proxy** 模式（管理端跑 `veyon-cli webapi runserver` 单点代理）。
- 凭据来源：管理端持有的 AuthKeys 私钥（加密存储于主进程配置）。

### 鉴权与连接

| 方法/路径 | 鉴权 | 说明 |
| --- | --- | --- |
| `GET /api/v1/hoststate/<HOST>` | 无 | 返回 `{"state":"online"}` / `{"state":"down"}`；主机 ping 通但 Veyon 不可达返回纯文本 `up` |
| `GET /api/v1/authentication/<HOST>` | 无 | 返回支持的认证方式 UUID 列表 |
| `POST /api/v1/authentication/<HOST>` | 无 | body `{ "method":"<UUID>", "credentials":{...} }` → 返回 `{ "connection-uid":"...", "validUntil":<ts> }` |
| `DELETE /api/v1/authentication/<HOST>` | 带 `Connection-Uid` 头 | 关闭连接 |

**认证方式（首期用 AuthKeys，全版本支持）：**

| 名称 | UUID | 凭据 |
| --- | --- | --- |
| AuthKeys | `0c69b301-81b4-42d6-8fae-128cdd113314` | `{ "keyname":"teacher", "keydata":"<PEM 私钥>" }` |
| AuthLogon | `63611f7c-b457-42c7-832e-67d0f9281085` | `{ "username","password" }` |
| AuthSimple（≥5） | `73430b14-ef69-4c75-a145-ba635d1cc676` | `{ "password":"<主密码>" }` |
| AuthLDAP（≥5） | `6f0a491e-c1c6-4338-8244-f823b0bf8670` | `{ "username","password" }` |

**连接生命周期（默认值，可配置）：** 有效期 3h、空闲 60s 断开、未认证 15s 断开、单主机最大并发连接 32。适配层必须缓存 connection-uid 并在失效/空闲后自动重连。

### 桌面帧（缩略图数据源）

`GET /api/v1/framebuffer?format=jpeg&quality=60&width=480`，请求头带 `Connection-Uid`。

- `format`：png / jpeg（默认 png；缩略图用 jpeg 降体积）
- `quality`：1–100（jpeg，默认 75）
- `compression`：1–9（png，默认 5）
- `width`/`height`：可选，指定一个则另一个按比例计算
- 响应：图像二进制数据

### 其它端点

| 方法/路径 | 说明 |
| --- | --- |
| `GET /api/v1/user` | 当前登录用户 `{login, fullName}` |
| `GET /api/v1/session` | 会话信息（sessionId/uptime/主机名等） |
| `GET /api/v1/feature` | 可用功能列表 |
| `PUT /api/v1/feature/<FEATURE-UID>` | 启停功能（锁屏/重启/关机/发消息等，后续扩展） |

### 错误码

| code | 含义 | HTTP | 适配层处理 |
| --- | --- | --- | --- |
| 0 | NoError | 200 | 正常 |
| 6 | AuthenticationFailed | 401 | 重新认证；连续失败标记设备异常 |
| 7 | ConnectionLimitReached | 429 | 退避重试 |
| 8 | ConnectionTimedOut | 408 | 重连 |
| 10 | FramebufferNotAvailable | 503 | 标记画面获取失败，写 alerts |
| 11 | FramebufferEncodingError | 500 | 重试，仍失败写 alerts |

## Veyon CLI（`veyon-cli`，Windows 还有 `veyon-wcli`）

主进程用 `std::process::Command` 调用。所有命令的参数必须校验，禁止拼接未转义的用户输入（防命令注入）。

| 模块 | 命令 | 用途 |
| --- | --- | --- |
| `service` | `status` / `start` / `stop` / `restart` / `register` | Veyon Service 状态检测与控制 |
| `config` | `get <key>` / `set <key> <val>` / `import` / `export` / `list` | 配置读写（如 `WebAPI/HttpServerEnabled`、`WebAPI/HttpServerPort`） |
| `authkeys` | `create` / `import` / `export` / `list` / `setaccessgroup` | 认证密钥管理 |
| `networkobjects` | `add` / `import` / `export` / `list` / `dump` / `remove` | Veyon 内置设备目录（可选同步） |
| `remoteaccess` | `view <host>` / `control <host>` | 打开原生远程查看/控制窗口（**本项目已不再调用**，单机查看改用应用内大屏模式，见 ADR-003） |
| `feature` | `start/stop <host> <feature>` | 远程功能控制（后续扩展） |
| `webapi` | `runserver` | Proxy 模式独立运行 WebAPI 服务 |
| `plugin` | `list` / `show` | 已装插件（确认 WebAPI 插件存在） |

## 安全约束

- AuthKeys 私钥**不可见于渲染层**：仅主进程内存与加密配置持有。
- `keydata`（PEM 私钥）、`connection-uid` 不得写入日志（Veyon ≥4.11.5 已默认不记录，但本项目仍须自行脱敏）。
- CLI 参数中的 host/IP 必须校验格式（IPv4/主机名白名单），禁止 shell 拼接。
- 首期 LAN 内可用 HTTP 明文；若跨网段或安全要求高，启用 WebAPI HTTPS（每机 TLS 证书）或 Proxy 模式。
