# 生成中文测试音频（SAPI TTS → ffmpeg 重采样为 16k/16bit/mono WAV）
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Speech

$root = Split-Path -Parent $PSScriptRoot
$outDir = Join-Path $root "samples"
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$ffmpeg = (Get-Command ffmpeg -ErrorAction SilentlyContinue | Select-Object -First 1).Source
if (-not $ffmpeg) { throw "需要 ffmpeg（在 PATH 中）" }

$items = @(
  @{ name = "01_clean";    text = "我觉得这个方案可以，明天再确认一下。" },
  @{ name = "02_fillers";  text = "嗯，我我我觉得这个方案可以，然后明天再确认一下。" },
  @{ name = "03_commands"; text = "第一行，换行，第二行，新段落，第三段。" },
  @{ name = "04_numbers";  text = "请把会议时间改到明天下午三点半，地点在三零二会议室。" },
  @{ name = "05_short";    text = "你好啊。" },
  @{ name = "06_mixed";    text = "帮我打开 ChatGPT 然后搜索最新的 React 文档。" }
)

foreach ($it in $items) {
  $raw = Join-Path $outDir ($it.name + ".raw.wav")
  $final = Join-Path $outDir ($it.name + ".wav")
  $synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
  try {
    $synth.SelectVoice("Microsoft Huihui Desktop")
  } catch {
    Write-Warning "未找到 Huihui 语音，使用默认语音"
  }
  $synth.SetOutputToWaveFile($raw)
  $synth.Speak($it.text)
  $synth.Dispose()

  & $ffmpeg -y -loglevel error -i $raw -ar 16000 -ac 1 -c:a pcm_s16le $final
  Remove-Item -LiteralPath $raw -Force -ErrorAction SilentlyContinue
  $len = [math]::Round((Get-Item $final).Length / 1KB, 1)
  Write-Output ("{0}  ({1} KB)  {2}" -f $it.name, $len, $it.text)
}
