# 瞬语 M0 — 启动 Windows 客户端
# 用法:  .\run_server.ps1               （真实粘贴）
#        .\run_server.ps1 --dry-run     （只识别，不真正粘贴，测试用）
$ErrorActionPreference = "Stop"
$dir = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $dir
& "$dir\.venv\Scripts\python.exe" -m app.server @args
