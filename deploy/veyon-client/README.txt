简流-Desktop Mon —— Veyon 被监控端离线安装包
================================================

适用系统：Windows 10 / 11 64 位
网络要求：目标机与控制机在同一局域网，且目标机能被控制机访问 TCP 11080。

一、包内文件
------------
veyon-4.11.6.0-win64-setup.exe   Veyon 4.11.6 官方离线安装包（无需联网）
teacher_public_key.pem           控制机公钥（只含公钥，可安全分发）
install-client.bat               一键安装脚本
README.txt                       本说明

二、使用方法（U 盘部署）
------------------------
1. 将整个 veyon-client 文件夹拷贝到 U 盘。
2. 在目标电脑上打开该文件夹，双击 install-client.bat。
3. Windows 弹出“用户账户控制”时点击“是”（脚本需要管理员权限）。
4. 等待脚本执行完毕，窗口会显示本机 IP，请记录下来。
5. 在控制机的简流-Desktop Mon 中点击“添加设备”，
   填写设备名称与该 IP 即可开始监控。

三、脚本做了什么
----------------
- 静默安装 Veyon 4.11.6（不安装 Veyon Master 主控端）
- 启用 Veyon WebAPI，监听 TCP 11080
- 导入控制机公钥 teacher/public
- 注册并重启 Veyon 服务
- 添加防火墙入站规则“LiveMon Veyon WebAPI”

四、常见问题
------------
1. 控制机显示离线：
   - 确认目标机 IP 填写正确、与控制在同一网段；
   - 在控制机执行 ping <目标机IP> 测试连通性；
   - 在目标机“服务”中确认 “Veyon Service” 正在运行。
2. 连接超时 / 无画面：
   - 检查防火墙是否放行 TCP 11080；
   - 浏览器访问 http://<目标机IP>:11080/api/v1/hoststate/<目标机IP>
     应返回包含 "online" 的 JSON。
3. 公钥更换：
   - 用新的 teacher_public_key.pem 覆盖本目录文件，重新运行脚本。
4. 卸载：
   - 控制面板 → 程序和功能 → Veyon → 卸载；
   - 如需同时清除配置，执行：
     "C:\Program Files\Veyon\uninstall.exe" /S /ClearConfig

五、安全说明
------------
客户端只包含公钥，私钥仅保存在控制机的简流-Desktop Mon 应用中（Windows DPAPI 加密），
不会写入本安装包，也不会出现在目标机磁盘上。
