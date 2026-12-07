# 被监控端 Agent 安装器

把 Veyon 客户端、控制机公钥和全部配置步骤打包成单个 EXE，用于局域网内被监控的 PC。

## 生成

在项目根目录执行：

```powershell
powershell -ExecutionPolicy Bypass -File deploy\agent-installer\build.ps1
```

输出：`deploy/release/JL-D-Agent.exe`（约 17 MB）。

依赖：Windows 自带的 .NET Framework 4 `csc.exe`；无需安装额外打包工具。

## 在目标 PC 上安装

1. 把 EXE 拷到被监控 PC（U 盘/共享均可）。
2. 双击运行，UAC 弹窗选择「是」（安装器声明了 requireAdministrator）。
3. 等待 6 个步骤完成。
4. 安装器会在**桌面生成设备信息 JSON**：`JL-D-Device-<计算机名>.json`，窗口里也会显示完整路径。
5. 把这个 JSON 拷到控制机，在「设备管理」→「导入设备」选择它即可，无需手填 IP。

安装器做的事：

1. 静默安装 Veyon 4.11.6（`/S /NoMaster`，不安装主控端界面）
2. 启用 WebAPI（端口 11080）、连接上限 32
3. 认证方式设为 KeyFile（`Authentication/Method=1`）
4. 导入控制机公钥 `teacher/public`
5. 注册并重启 Veyon 服务
6. 防火墙放行 TCP 11080（WebAPI）与 TCP 11100（单机大屏 RFB 推流）
7. 生成桌面设备信息 JSON

## 设备 JSON 格式

```json
{
  "type": "jl-d-device",
  "version": 1,
  "device_name": "PC-01",
  "hostname": "PC-01",
  "ip_address": "192.168.1.23",
  "group_name": "",
  "remark": "由 Agent 安装器生成",
  "webapi_port": 11080,
  "all_ipv4": ["192.168.1.23"],
  "generated_at": "2026-12-06T17:31:01+08:00"
}
```

控制台导入时会读取 `device_name`、`hostname`、`ip_address`、`group_name`、`remark`；`group_name` 匹配已有分组时自动归组。按 IP/主机名去重，重复导入不会产生重复设备。

## 参数

| 参数 | 作用 |
| --- | --- |
| `--dry-run` | 只释放并校验文件、打印将执行的命令，不做任何修改 |
| `--json-only` | 不安装，只在桌面生成设备信息 JSON |
| `--force` | 即使已安装 Veyon 也重新执行安装程序 |
| `--no-pause` | 结束后不等待按键（无人值守） |

## 卸载

1. 控制面板卸载 Veyon
2. 删除防火墙规则 `JL-D Desktop Mon WebAPI`
3. 控制机中删除对应设备

## 注意

- 本安装器只安装被监控端，**不要**在机房控制机上运行（控制机需要 Veyon 主控端与 `veyon-cli`）。
- 控制机侧仍需保证当前用户能读取私钥：
  `icacls "C:\ProgramData\Veyon\keys\private\<key>\key" /grant "<计算机名>\<用户名>:R"`
- 若目标机已有 Veyon 在运行，安装器会跳过安装，只重新下发配置（除非加 `--force`）。
