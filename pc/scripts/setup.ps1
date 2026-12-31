# 瞬语 — 一键环境准备（检查/创建 .venv、安装依赖、检查 ASR 模型）
# 用法（在 pc 目录下）：
#   .\scripts\setup.ps1          只准备环境
#   .\scripts\setup.ps1 -Start   准备完成后启动托盘客户端
param([switch]$Start)
$ErrorActionPreference = "Stop"

$pcDir = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
Set-Location $pcDir
Write-Host "瞬语环境准备：$pcDir"

$venvPy = Join-Path $pcDir ".venv\Scripts\python.exe"
if (-not (Test-Path $venvPy)) {
    $py = Get-Command python -ErrorAction SilentlyContinue
    if (-not $py) {
        Write-Host "未找到 python，请先安装 Python 3.11+ 并勾选 Add to PATH。" -ForegroundColor Red
        exit 1
    }
    Write-Host "创建虚拟环境 .venv ..."
    & python -m venv --system-site-packages .venv
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "安装/检查依赖 ..."
& $venvPy -m pip install --disable-pip-version-check -q -r (Join-Path $pcDir "requirements.txt")
if ($LASTEXITCODE -ne 0) {
    Write-Host "依赖安装失败，请检查网络/代理后重试。" -ForegroundColor Red
    exit $LASTEXITCODE
}

$modelDir = Join-Path $pcDir "models\sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17"
if ((Test-Path (Join-Path $modelDir "model.int8.onnx")) -and (Test-Path (Join-Path $modelDir "tokens.txt"))) {
    Write-Host "ASR 模型已就绪：$modelDir"
} else {
    Write-Host "警告：未找到 SenseVoiceSmall 模型文件：$modelDir" -ForegroundColor Yellow
    Write-Host "请把模型放到上述目录（model.int8.onnx、tokens.txt 等）；否则托盘启动后服务无法识别。"
}

Write-Host "环境就绪。启动托盘客户端：.\run_tray.ps1（或重新运行 .\scripts\setup.ps1 -Start）"
if ($Start) {
    & (Join-Path $pcDir "run_tray.ps1")
}
