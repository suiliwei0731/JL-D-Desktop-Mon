# 生成被监控端安装器 EXE
# 依赖：Windows 自带的 .NET Framework 4 csc.exe
$ErrorActionPreference = "Stop"

$csc = Join-Path $env:SystemRoot "Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$deploy = Split-Path -Parent $PSScriptRoot
$repo = Split-Path -Parent $deploy
$setup = Join-Path $deploy "veyon-client\veyon-4.11.6.0-win64-setup.exe"
$pubkey = Join-Path $deploy "veyon-client\teacher_public_key.pem"
$icon = Join-Path $repo "src-tauri\icons\icon.ico"
$outDir = Join-Path $deploy "release"
$out = Join-Path $outDir "JL-D-Desktop-Mon-Agent-Setup-0.1.0.exe"

foreach ($f in @($csc, $setup, $pubkey, $icon)) {
    if (-not (Test-Path $f)) { throw "缺少文件: $f" }
}
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

& $csc /nologo /codepage:65001 /target:exe /platform:anycpu /optimize+ `
    /win32icon:"$icon" `
    /win32manifest:"$PSScriptRoot\app.manifest" `
    "/resource:$setup,VeyonSetup" `
    "/resource:$pubkey,PublicKey" `
    /out:"$out" "$PSScriptRoot\AgentSetup.cs"

if ($LASTEXITCODE -ne 0) { throw "编译失败（csc 退出码 $LASTEXITCODE）" }

$size = [math]::Round((Get-Item $out).Length / 1MB, 1)
Write-Host "已生成: $out ($size MB)"
