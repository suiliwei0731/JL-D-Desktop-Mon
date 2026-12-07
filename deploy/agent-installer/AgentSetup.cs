using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using System.Reflection;
using System.Text;
using System.Threading;

// 简流-Desktop Mon 被监控端安装器
// 将 Veyon 客户端、控制机公钥与配置步骤打包为单个 EXE，安装时自动请求管理员权限。
internal static class AgentSetup
{
    private const string VeyonCli = @"C:\Program Files\Veyon\veyon-cli.exe";
    private const int WebApiPort = 11080;
    private const int RfbPort = 11100;
    private const string FirewallRule = "JL-D Desktop Mon WebAPI";
    private const string RfbFirewallRule = "JL-D Desktop Mon RFB";
    private const string LegacyFirewallRule = "LiveMon Veyon WebAPI";

    private static int Main(string[] args)
    {
        try { Console.OutputEncoding = Encoding.UTF8; } catch { }
        bool dryRun = HasArg(args, "--dry-run");
        bool force = HasArg(args, "--force");
        bool noPause = HasArg(args, "--no-pause");
        bool jsonOnly = HasArg(args, "--json-only");

        string workDir = null;
        try
        {
            Banner();

            if (jsonOnly)
            {
                string onlyPath = WriteDeviceJson();
                Log("设备信息文件：" + onlyPath);
                Log("请把该文件拷贝到控制机，在「设备管理」中点击「导入设备」。");
                return Finish(0, noPause);
            }

            workDir = Path.Combine(Path.GetTempPath(), "JLDAgent_" + Guid.NewGuid().ToString("N").Substring(0, 8));
            Directory.CreateDirectory(workDir);

            Log("[1/6] 释放安装文件 ...");
            string setupExe = Extract("VeyonSetup", Path.Combine(workDir, "veyon-setup.exe"));
            string publicKey = Extract("PublicKey", Path.Combine(workDir, "teacher_public_key.pem"));
            Log("      完成：" + workDir);

            if (dryRun)
            {
                PrintPlan(setupExe, publicKey);
                return Finish(0, noPause);
            }

            if (File.Exists(VeyonCli) && !force)
            {
                Log("[2/6] 已检测到 Veyon，跳过安装（如需重装请加 --force）");
            }
            else
            {
                Log("[2/6] 静默安装 Veyon 4.11.6（仅客户端）...");
                Run(setupExe, "/S /NoMaster", 600000, false);
                if (!File.Exists(VeyonCli))
                    throw new Exception("Veyon 安装失败，未找到 " + VeyonCli);
                Log("      完成");
            }

            Log("[3/6] 启用 WebAPI 与 KeyFile 认证 ...");
            Run(VeyonCli, "config set WebAPI/HttpServerEnabled true", 60000, false);
            Run(VeyonCli, "config set WebAPI/HttpServerPort " + WebApiPort, 60000, false);
            Run(VeyonCli, "config set WebAPI/ConnectionLimit 32", 60000, false);
            Run(VeyonCli, "config set Authentication/Method 1", 60000, false);
            Log("      完成");

            Log("[4/6] 导入控制机公钥 teacher/public ...");
            Run(VeyonCli, "authkeys delete teacher/public", 60000, true);
            Run(VeyonCli, "authkeys import teacher/public \"" + publicKey + "\"", 60000, false);
            Log("      完成");

            Log("[5/6] 注册并重启 Veyon 服务 ...");
            Run(VeyonCli, "service register", 60000, true);
            Run(VeyonCli, "service stop", 60000, true);
            Thread.Sleep(2000);
            Run(VeyonCli, "service start", 60000, false);
            Log("      完成");

            Log("[6/6] 放行防火墙 TCP " + WebApiPort + "（WebAPI）与 " + RfbPort + "（RFB）...");
            Run("netsh", "advfirewall firewall delete rule name=\"" + LegacyFirewallRule + "\"", 60000, true);
            Run("netsh", "advfirewall firewall delete rule name=\"" + FirewallRule + "\"", 60000, true);
            Run("netsh", "advfirewall firewall delete rule name=\"" + RfbFirewallRule + "\"", 60000, true);
            Run("netsh", "advfirewall firewall add rule name=\"" + FirewallRule + "\" dir=in action=allow protocol=TCP localport=" + WebApiPort, 60000, false);
            Run("netsh", "advfirewall firewall add rule name=\"" + RfbFirewallRule + "\" dir=in action=allow protocol=TCP localport=" + RfbPort, 60000, false);
            Log("      完成");

            PrintIps();
            string jsonPath = WriteDeviceJson();
            Log("");
            Log("设备信息文件：" + jsonPath);
            Log("请把该文件拷贝到控制机，在「设备管理」中点击「导入设备」，无需手动填写 IP。");
            Log("");
            Log("安装完成。");
            return Finish(0, noPause);
        }
        catch (Exception ex)
        {
            Log("");
            Log("[错误] " + ex.Message);
            if (workDir != null) Log("       安装临时目录保留在：" + workDir);
            return Finish(1, noPause);
        }
    }

    private static void Banner()
    {
        Log("============================================================");
        Log("  简流-Desktop Mon - 局域网 PC 被监控端安装器");
        Log("  安装内容：Veyon 客户端 + WebAPI + 控制机公钥 + 防火墙");
        Log("============================================================");
        Log("");
    }

    private static void PrintPlan(string setupExe, string publicKey)
    {
        Log("");
        Log("[预演模式] 未做任何修改。将执行：");
        Log("  1. " + setupExe + " /S /NoMaster");
        Log("  2. veyon-cli config set WebAPI/HttpServerEnabled true");
        Log("  3. veyon-cli config set WebAPI/HttpServerPort " + WebApiPort);
        Log("  4. veyon-cli config set Authentication/Method 1");
        Log("  5. veyon-cli authkeys import teacher/public \"" + publicKey + "\"");
        Log("  6. veyon-cli service register / stop / start");
        Log("  7. netsh advfirewall 放行 TCP " + WebApiPort + "（WebAPI）与 " + RfbPort + "（RFB）");
        Log("  8. 在桌面生成设备信息 JSON（JL-D-Device-" + Environment.MachineName + ".json）");
    }

    private static void PrintIps()
    {
        Log("");
        Log("本机 IPv4 地址（多网卡时选择与控制机同网段的地址）：");
        foreach (NetworkInterface nic in NetworkInterface.GetAllNetworkInterfaces())
        {
            if (nic.OperationalStatus != OperationalStatus.Up) continue;
            if (nic.NetworkInterfaceType == NetworkInterfaceType.Loopback) continue;
            foreach (UnicastIPAddressInformation info in nic.GetIPProperties().UnicastAddresses)
            {
                if (info.Address.AddressFamily != AddressFamily.InterNetwork) continue;
                IPAddress ip = info.Address;
                byte[] b = ip.GetAddressBytes();
                if (b[0] == 169 && b[1] == 254) continue;
                Log("    " + ip);
            }
        }
    }

    /// <summary>在桌面生成设备信息 JSON，供控制台「导入设备」直接使用。</summary>
    private static string WriteDeviceJson()
    {
        List<string> all;
        string ip = PickPrimaryIPv4(out all);
        if (ip == null) ip = "0.0.0.0";
        string host = Environment.MachineName;

        StringBuilder sb = new StringBuilder();
        sb.Append("{\r\n");
        sb.Append("  \"type\": \"jl-d-device\",\r\n");
        sb.Append("  \"version\": 1,\r\n");
        sb.Append("  \"device_name\": \"").Append(JsonEscape(host)).Append("\",\r\n");
        sb.Append("  \"hostname\": \"").Append(JsonEscape(host)).Append("\",\r\n");
        sb.Append("  \"ip_address\": \"").Append(JsonEscape(ip)).Append("\",\r\n");
        sb.Append("  \"group_name\": \"\",\r\n");
        sb.Append("  \"remark\": \"由 Agent 安装器生成\",\r\n");
        sb.Append("  \"webapi_port\": ").Append(WebApiPort).Append(",\r\n");
        sb.Append("  \"all_ipv4\": [");
        for (int i = 0; i < all.Count; i++)
        {
            if (i > 0) sb.Append(", ");
            sb.Append("\"").Append(JsonEscape(all[i])).Append("\"");
        }
        sb.Append("],\r\n");
        sb.Append("  \"generated_at\": \"").Append(DateTime.Now.ToString("yyyy-MM-ddTHH:mm:sszzz")).Append("\"\r\n");
        sb.Append("}\r\n");

        string desktop = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
        if (string.IsNullOrEmpty(desktop) || !Directory.Exists(desktop))
            desktop = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        string path = Path.Combine(desktop, "JL-D-Device-" + SanitizeFileName(host) + ".json");
        File.WriteAllText(path, sb.ToString(), new UTF8Encoding(false));
        return path;
    }

    /// <summary>优先选择有网关、私网网段的 IPv4。</summary>
    private static string PickPrimaryIPv4(out List<string> all)
    {
        all = new List<string>();
        string best = null;
        int bestScore = -100;
        foreach (NetworkInterface nic in NetworkInterface.GetAllNetworkInterfaces())
        {
            if (nic.OperationalStatus != OperationalStatus.Up) continue;
            if (nic.NetworkInterfaceType == NetworkInterfaceType.Loopback) continue;

            IPInterfaceProperties props = nic.GetIPProperties();
            bool hasGateway = false;
            foreach (GatewayIPAddressInformation g in props.GatewayAddresses)
            {
                if (g.Address != null && !g.Address.Equals(IPAddress.Any)) hasGateway = true;
            }

            foreach (UnicastIPAddressInformation info in props.UnicastAddresses)
            {
                if (info.Address.AddressFamily != AddressFamily.InterNetwork) continue;
                string ip = info.Address.ToString();
                if (ip.StartsWith("169.254.") || ip.StartsWith("127.")) continue;
                all.Add(ip);

                int score = hasGateway ? 4 : 0;
                if (ip.StartsWith("192.168.") || ip.StartsWith("10.")) score += 3;
                else if (ip.StartsWith("172.")) score += 2;
                if (score > bestScore)
                {
                    bestScore = score;
                    best = ip;
                }
            }
        }
        return best;
    }

    private static string JsonEscape(string value)
    {
        StringBuilder sb = new StringBuilder();
        foreach (char c in value)
        {
            switch (c)
            {
                case '\\': sb.Append("\\\\"); break;
                case '"': sb.Append("\\\""); break;
                case '\r': sb.Append("\\r"); break;
                case '\n': sb.Append("\\n"); break;
                case '\t': sb.Append("\\t"); break;
                default: sb.Append(c); break;
            }
        }
        return sb.ToString();
    }

    private static string SanitizeFileName(string value)
    {
        StringBuilder sb = new StringBuilder();
        foreach (char c in value)
        {
            if (char.IsLetterOrDigit(c) || c == '-' || c == '_') sb.Append(c);
            else sb.Append('_');
        }
        return sb.ToString();
    }

    private static string Extract(string resourceName, string targetPath)
    {
        using (Stream input = Assembly.GetExecutingAssembly().GetManifestResourceStream(resourceName))
        {
            if (input == null) throw new Exception("安装包缺少资源：" + resourceName);
            using (FileStream output = File.Create(targetPath))
            {
                input.CopyTo(output);
            }
        }
        return targetPath;
    }

    private static void Run(string file, string arguments, int timeoutMs, bool ignoreError)
    {
        ProcessStartInfo psi = new ProcessStartInfo(file, arguments);
        psi.UseShellExecute = false;
        psi.CreateNoWindow = true;
        psi.RedirectStandardOutput = true;
        psi.RedirectStandardError = true;
        psi.WorkingDirectory = Path.GetDirectoryName(file);

        using (Process p = new Process())
        {
            p.StartInfo = psi;
            p.OutputDataReceived += delegate(object s, DataReceivedEventArgs e) { if (e.Data != null) Log("      " + e.Data); };
            p.ErrorDataReceived += delegate(object s, DataReceivedEventArgs e) { if (e.Data != null) Log("      " + e.Data); };
            p.Start();
            p.BeginOutputReadLine();
            p.BeginErrorReadLine();
            if (!p.WaitForExit(timeoutMs))
            {
                try { p.Kill(); } catch { }
                throw new Exception("命令超时：" + Path.GetFileName(file) + " " + arguments);
            }
            p.WaitForExit();
            if (!ignoreError && p.ExitCode != 0)
                throw new Exception("命令执行失败（退出码 " + p.ExitCode + "）：" + Path.GetFileName(file) + " " + arguments);
        }
    }

    private static bool HasArg(string[] args, string name)
    {
        foreach (string a in args) if (string.Equals(a, name, StringComparison.OrdinalIgnoreCase)) return true;
        return false;
    }

    private static int Finish(int code, bool noPause)
    {
        Log("");
        Log(code == 0 ? "按任意键退出 ..." : "安装未完成，请根据上面的错误处理后重试。");
        if (!noPause)
        {
            try { Console.ReadKey(true); } catch { }
        }
        return code;
    }

    private static void Log(string message)
    {
        Console.WriteLine(message);
    }
}
