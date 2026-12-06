using System;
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
    private const string FirewallRule = "JL-D Desktop Mon WebAPI";
    private const string LegacyFirewallRule = "LiveMon Veyon WebAPI";

    private static int Main(string[] args)
    {
        try { Console.OutputEncoding = Encoding.UTF8; } catch { }
        bool dryRun = HasArg(args, "--dry-run");
        bool force = HasArg(args, "--force");
        bool noPause = HasArg(args, "--no-pause");

        string workDir = null;
        try
        {
            Banner();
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

            Log("[6/6] 放行防火墙 TCP " + WebApiPort + " ...");
            Run("netsh", "advfirewall firewall delete rule name=\"" + LegacyFirewallRule + "\"", 60000, true);
            Run("netsh", "advfirewall firewall delete rule name=\"" + FirewallRule + "\"", 60000, true);
            Run("netsh", "advfirewall firewall add rule name=\"" + FirewallRule + "\" dir=in action=allow protocol=TCP localport=" + WebApiPort, 60000, false);
            Log("      完成");

            PrintIps();
            Log("");
            Log("安装完成。请在控制机「简流-Desktop Mon」中添加设备，填入上面的 IP。");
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
        Log("  7. netsh advfirewall 放行 TCP " + WebApiPort);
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
