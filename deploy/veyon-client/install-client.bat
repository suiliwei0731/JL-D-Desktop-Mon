@echo off
setlocal EnableExtensions EnableDelayedExpansion
title 简流-Desktop Mon - Veyon 客户端一键安装

rem ============================================================
rem  简流-Desktop Mon 客户端（被监控端）离线安装脚本
rem  - 静默安装 Veyon 4.11.6（不安装 Veyon Master 主控端）
rem  - 启用 WebAPI（端口 11080）以便控制机抓取桌面画面
rem  - 导入控制机公钥 teacher/public，实现免密认证
rem  - 放行防火墙并重启 Veyon 服务
rem  用法：把整个文件夹拷到目标机，右键“以管理员身份运行”本脚本；
rem        未以管理员运行时脚本会自行请求提权。
rem ============================================================

rem ---------- 自动提权 ----------
net session >nul 2>&1
if errorlevel 1 (
    echo 正在请求管理员权限，请在弹窗中点击“是”...
    powershell -NoProfile -ExecutionPolicy Bypass -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
    exit /b
)

set "ROOT=%~dp0"
set "CLI=C:\Program Files\Veyon\veyon-cli.exe"
set "PUBKEY=%ROOT%teacher_public_key.pem"
set "WEBAPI_PORT=11080"
set "SETUP="
for %%f in ("%ROOT%veyon-*-win64-setup.exe") do set "SETUP=%%~ff"

echo ============================================================
echo   简流-Desktop Mon - Veyon 客户端安装
echo ============================================================
echo.

if not defined SETUP (
    echo [错误] 当前目录未找到 Veyon 安装包 veyon-*-win64-setup.exe
    echo        请确认整个文件夹已完整拷贝。
    goto :fail
)
if not exist "%SETUP%" (
    echo [错误] 未找到安装包：%SETUP%
    goto :fail
)

echo [1/5] 正在静默安装 Veyon 4.11.6 ...
"%SETUP%" /S /NoMaster
if not exist "%CLI%" (
    echo [错误] Veyon 安装失败，未找到 %CLI%
    goto :fail
)
echo       完成。

echo [2/5] 启用 WebAPI 服务（端口 %WEBAPI_PORT%）...
"%CLI%" config set WebAPI/HttpServerEnabled true
"%CLI%" config set WebAPI/HttpServerPort %WEBAPI_PORT%
"%CLI%" config set WebAPI/ConnectionLimit 32
"%CLI%" config set Authentication/Method 1
echo       完成。

echo [3/5] 导入控制机公钥 teacher/public ...
if exist "%PUBKEY%" (
    "%CLI%" authkeys delete teacher/public >nul 2>&1
    "%CLI%" authkeys import teacher/public "%PUBKEY%"
    if errorlevel 1 (
        echo [警告] 公钥导入失败，请检查公钥文件是否有效。
    ) else (
        echo       完成。
    )
) else (
    echo [警告] 未找到 teacher_public_key.pem，已跳过公钥导入。
    echo        控制机将无法免密连接本机，请补齐公钥后重新运行本脚本。
)

echo [4/5] 注册并重启 Veyon 服务 ...
"%CLI%" service register >nul 2>&1
"%CLI%" service stop >nul 2>&1
ping -n 3 127.0.0.1 >nul
"%CLI%" service start
if errorlevel 1 (
    echo [错误] Veyon 服务启动失败，请检查系统日志或手动运行：
    echo        "%CLI%" service start
    goto :fail
)
echo       完成。

echo [5/5] 放行防火墙 TCP %WEBAPI_PORT% ...
netsh advfirewall firewall delete rule name="LiveMon Veyon WebAPI" >nul 2>&1
netsh advfirewall firewall add rule name="LiveMon Veyon WebAPI" dir=in action=allow protocol=TCP localport=%WEBAPI_PORT% >nul
echo       完成。

echo.
echo ============================================================
echo   安装完成！
echo.
echo   本机 IP 地址（请记下，稍后添加到控制机）：
echo   （多网卡时请选择与控制机同网段的地址）
for /f "tokens=2 delims=:" %%a in ('ipconfig ^| findstr /c:"IPv4"') do (
    for /f "tokens=* delims= " %%b in ("%%a") do echo     %%b
)
echo.
echo   下一步：在控制机简流-Desktop Mon 中“添加设备”，
echo   填入上面的 IP 即可自动出现在监控墙。
echo ============================================================
echo.
pause
exit /b 0

:fail
echo.
echo 安装未完成，请根据上面的错误信息处理后重试。
pause
exit /b 1
