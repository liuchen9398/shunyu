# Shunyu - start the tray client without a console window (uses pythonw.exe)
$ErrorActionPreference = "Stop"
$dir = Split-Path -Parent $MyInvocation.MyCommand.Path
$pyw = Join-Path $dir ".venv\Scripts\pythonw.exe"
if (-not (Test-Path $pyw)) { $pyw = Join-Path $dir ".venv\Scripts\python.exe" }
Start-Process -FilePath $pyw -ArgumentList "`"$(Join-Path $dir 'run_tray.py')`"" -WorkingDirectory $dir
