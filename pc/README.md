# 瞬语 M0 — Windows 客户端（技术验证版）

> 阶段 0（M0）的 PC 端原型：HTTP 服务接收 WAV → SenseVoiceSmall 本地识别 → 规则整理 → 自动粘贴当前焦点输入框。
> 不含托盘 UI / 二维码配对 / 安装包（M1 再做）。对应规划：`../docs/产品规划-v1.md` 第 5.5、7、8 节。

## 目录结构

```
pc/
├─ app/
│  ├─ server.py        FastAPI 服务 + 路由 + 处理流程
│  ├─ asr.py           SenseVoiceSmall（sherpa-onnx）离线识别封装
│  ├─ text_cleaner.py  规则整理引擎（不依赖小模型）
│  ├─ injector.py      剪贴板 + Ctrl+V / SendInput Unicode 注入
│  └─ config.py        配置（config.json 自动生成，含随机 token）
├─ scripts/
│  ├─ make_tts_wav.ps1        用 Windows SAPI 中文语音生成测试 WAV（16k/16bit/mono）
│  ├─ asr_check.py            不起 HTTP 直接测 ASR + 规则整理 → samples/asr_result.json
│  ├─ smoke_test.py           HTTP 端到端冒烟（服务需 --dry-run）
│  ├─ test_inject_tk.py       Tk 窗口注入自测（剪贴板 / SendInput Unicode）
│  └─ test_inject_notepad.py  记事本真实应用注入测试（剪贴板 / SendInput）
├─ tests/test_text_cleaner.py 规则整理单元测试（pytest）
├─ samples/                   测试 WAV + 测试输出记录
├─ models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17/
│  ├─ model.int8.onnx  (~228 MB)
│  └─ tokens.txt
├─ config.json                运行配置（首次启动自动生成；含配对 token）
├─ run_server.ps1             启动脚本
├─ requirements.txt
└─ .venv/                     虚拟环境（已有 fastapi/uvicorn/sherpa-onnx 等）
```

## 快速开始

```powershell
cd "D:\Claude project\shunyu\pc"

# 真实模式（会真正把文字粘贴到当前焦点窗口）
.\run_server.ps1

# 测试模式（只识别不粘贴，供 smoke_test / 手机联调验证链路）
.\run_server.ps1 --dry-run
```

启动后控制台会打印：本机 IP、端口（默认 17890）、配对 Token、模型路径。
Token 也保存在 `config.json`（可改，或启动时 `--token xxx` 临时覆盖）。

首次启动如果 Windows 防火墙弹窗：勾选允许「专用网络」。

## 自测命令

```powershell
cd "D:\Claude project\shunyu\pc"

# 1) 规则整理单元测试
.\.venv\Scripts\python.exe -m pytest tests -q

# 2) 生成测试语音（需要已安装 ffmpeg 与 Windows 中文语音）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\make_tts_wav.ps1

# 3) 不起 HTTP，测 ASR + 规则整理（写入 samples\asr_result.json）
.\.venv\Scripts\python.exe scripts\asr_check.py

# 4) 启动服务（另开窗口）后跑 HTTP 端到端冒烟（dry-run 下不会乱粘贴）
.\run_server.ps1 --dry-run        # 窗口 A
.\.venv\Scripts\python.exe scripts\smoke_test.py --auto-send   # 窗口 B

# 5) 粘贴注入自测（会短暂抢占前台焦点）
.\.venv\Scripts\python.exe scripts\test_inject_tk.py
.\.venv\Scripts\python.exe scripts\test_inject_notepad.py
```

## API 摘要（M0 实现）

所有接口都需要请求头 `X-Pair-Token: <token>`。

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/health` | 健康检查（版本、模型、是否暂停、PC 名称） |
| POST | `/api/utterance?mode=light\|raw&auto_send=0\|1` | 请求体 = `audio/wav` 原始字节（16kHz/16bit/单声道，≤60s，≤2MB）；返回 id / raw_text / text / timings |
| POST | `/api/commit` | JSON `{"id": "..."}`；预览模式下确认发送，执行粘贴（120 秒内有效） |
| POST | `/api/cancel` | JSON `{"id": "..."}`；丢弃预览 |

状态码约定：`401 bad_token`、`409 busy`（M0 暂用串行锁不返回）、`410 expired`、`413 audio_too_large`、`422 invalid_audio|empty_text`、`503 paused`。

错误响应统一：`{"ok": false, "error": "机器码", "message": "中文说明"}`。

## 重要说明与已知限制（M0）

- **真实粘贴的前提**：目标输入框必须处于前台焦点（用户先用鼠标点一下）。`SendInput` 对管理员权限窗口（UIPI）无效；游戏全屏/安全桌面/锁屏不支持。
- **剪贴板恢复**：粘贴后默认 250ms 恢复原剪贴板文本（文本类）。对读取很慢的应用可能来不及恢复；可在 `config.json` 调 `restore_delay_ms` 或 `restore_clipboard: false`。
- **`mode`**：`light` 走规则整理；`raw` 只清特殊标记/表情。
- **识别**：SenseVoiceSmall int8、语言固定 `zh`、`use_itn=true`（数字/时间会规范化，如“三点半”→“3点半”、“三零二”→“302”）。
  中英混说时英文专有名词可能被识别错（如 ChatGPT→checkGPT），M0 暂不处理热词（M1/v1.1 计划）。
- **模型加载**约 1.4s；首个请求不会额外热身（M2 可预热）。
- **单并发**：处理时持有锁，串行执行；M0 只针对单手机串行使用。
- **`dry_run`**：不执行实际粘贴；`commit` / `auto_send` 返回 `inject: {"method": "dry_run"}`，用于自动化测试。
- **安全**：仅局域网自用；HTTP 明文 + token；不要把端口暴露到公网。
- **iOS 端**：见 `../ios/README.md`（M0 最小工程源码，需 Mac/云 Mac 构建真机测试）。

## 实测结果

见 `../docs/M0-验证记录.md` 与 `samples/` 下的 JSON/TXT 记录。
