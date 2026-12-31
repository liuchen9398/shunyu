# 瞬语 — Windows 客户端（M1 体验版）

> 阶段 1（M1）：托盘常驻客户端 + 配对二维码 + 设置/历史/日志 + 规则配置（rules.yaml）+ 本地识别/整理/粘贴。
> 对应规划：`../docs/产品规划-v1.md` 第 5.2、5.4、5.5、6.3、7、8 节。

## 快速开始

```powershell
cd "D:\Claude project\shunyu\pc"

# 托盘客户端（无控制台窗口，后台常驻；图标在任务栏右下角，可能在 ^ 溢出面板里）
.\run_tray.ps1

# 或者前台控制台调试（不含托盘）
.\.venv\Scripts\python.exe -m app.server

# 测试模式：只识别不粘贴（供 smoke_test / 手机联调）
.\.venv\Scripts\python.exe -m app.server --dry-run
```

首次启动会把 M0 的 `pc\config.json` 自动迁移到 `%APPDATA%\shunyu\config.json`（**保留原 token**，旧手机无需重新配对）。

## 配置与数据目录（`%APPDATA%\shunyu`）

| 文件 | 说明 |
|---|---|
| `config.json` | 运行配置（端口、token、粘贴方式、默认整理强度、保留历史等） |
| `rules.yaml` | 规则整理配置（可编辑；设置里可打开/重载） |
| `history.json` | 最近 20 条输出文本（可在设置里关闭保留） |
| `devices.json` | 已配对设备（手机通过 `X-Device-Id` / `X-Device-Name` 请求头自动登记） |
| `logs\shunyu.log` | 轮转日志（单文件 2 MB × 3；不记录完整文本） |

可用环境变量 `SHUNYU_APP_DIR` 覆盖数据目录（测试用）。

## 托盘客户端（`run_tray.py` / `app/tray.py`）

- 托盘图标：App 图标 + 右下角状态点 —— **绿=服务中 / 灰=已暂停 / 红=服务启动失败**
- 菜单：
  - 标题行：`瞬语 — 服务中 :17890`
  - **暂停接收**（勾选；暂停时新请求返回 503 `paused`，图标变灰）
  - **配对新设备…**：IP 下拉（自动过滤虚拟网卡，推荐顺序：Wi‑Fi → 有线 → 其他）+ 二维码 + 地址/Token + 复制 + 重置 Token + 已配对设备（移除）+ 防火墙状态/一键添加规则
  - **最近历史**：最近 8 条（✓ 已发送 / … 预览），点击复制到剪贴板；或打开全部历史窗口
  - **设置…**：监听地址/端口、粘贴方式（自动 / 剪贴板 / SendInput 逐字）、恢复剪贴板与延迟、默认整理强度、保留历史、规则文件（打开/重载）、开机自启、防火墙
  - **打开日志**：打开日志目录
  - **开机自启**（HKCU Run；写入 `pythonw.exe run_tray.py --minimized`）
  - **退出**
- 单实例：重复启动会提示“瞬语已在运行”。
- 端口/监听地址修改后可在设置里确认立即重启服务。
- 防火墙：启动时检测 `Shunyu PC`（兼容 M0 的 `Shunyu PC M0 (TCP 17890)`）入站规则，不存在时托盘通知 + 配对/设置窗口可一键提权添加（`New-NetFirewallRule`，Private/Public，LocalSubnet）。

> 找不到托盘图标？Windows 10 新图标默认收在任务栏右下角的 **^（显示隐藏的图标）** 里，可把它拖到任务栏常驻。

## 配对二维码

配对窗口生成的二维码内容（iOS 端解析）：

```
shunyu://pair?host=<电脑IP>&port=17890&token=<32位hex>&name=<PC名>
```

- 切换 IP 会立即重绘二维码；“复制配对链接”可把同一内容发到别处（如微信文件传输助手）让手机手动打开，但 iOS 端主要用扫码。
- “重置 Token”会生成新 token 并清空已配对设备，旧手机会收到 401 `bad_token`，需重新扫码。

## 规则整理（`rules.yaml`）

默认模板见 `app/rules.py` 的 `DEFAULT_RULES_YAML`。字段：

| 字段 | 说明 |
|---|---|
| `fillers` | 列表：句首/标点后/空白后会被去掉的口头禅 |
| `protect_words` | 列表：不被去填充词/重复合并误改的片段 |
| `commands` | 映射：`换行: "\n"`、`新段落: "\n\n"`，可自定义（如 `回车一下: "\n"`） |
| `dictionary` | `[{from, to}]`：精确词典纠错（如 `checkGPT → ChatGPT`、`react → React`） |
| `numbers.enable` | 保留开关（数字/时间规范化依赖 SenseVoice ITN） |
| `punctuation.add_final_period` | 句末补句号 |
| `punctuation.space_between_cjk_and_ascii` | 中文与英文字母/数字之间加空格（默认开） |
| `strip_emoji` / `max_chars` | 去表情；超过字数回退原文 |

修改后在 **设置 → 重新加载规则** 立即生效（设置窗口顶部有按钮），无需重启。解析失败会回退内置默认并在日志记录警告。

## API 摘要（M1，版本 `0.2.0-m1`）

所有接口需请求头 `X-Pair-Token: <token>`；可选 `X-Device-Id`（设备唯一 ID）与 `X-Device-Name`（percent-encoded UTF-8 设备名），用于配对窗口的“已配对设备”。

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/health` | 返回 `ok/version/model/model_load_ms/paused/pc_name/max_seconds/default_mode/dry_run` |
| POST | `/api/utterance?mode=light\|raw&auto_send=0\|1` | 请求体 = `audio/wav` 原始字节；返回 `id/raw_text/text/mode/auto_send/sent/timings/changes`；直发时 `sent:true` |
| POST | `/api/commit` | `{"id":"..."}`；预览模式下确认发送；120 秒内有效；失败可重试（内容保留） |
| POST | `/api/cancel` | `{"id":"..."}`；丢弃预览并从历史移除 |

错误响应统一 `{"ok":false,"error":"机器码","message":"中文说明"}`：

- `401 bad_token`（重置 token 后旧手机）
- `409 busy`（上一条还在处理/粘贴，并发请求直接拒绝）
- `410 expired`（commit 的 id 不存在/已过期）
- `413 audio_too_large`、`422 invalid_audio`、`422 empty_text`（带 timings）、`500 asr_failed`
- `503 paused`（电脑端暂停接收）

## 自测

```powershell
cd "D:\Claude project\shunyu\pc"

# 1) 单元测试（规则引擎 + M1 模块/协议；共 30 项）
.\.venv\Scripts\python.exe -m pytest tests -q

# 2) 窗口冒烟：临时数据目录里打开 配对/设置/历史 窗口并截图到 samples\ui\
.\.venv\Scripts\python.exe scripts\ui_check_m1.py

# 3) 规则/ASR（不启动 HTTP；写 samples\asr_result.json）
.\.venv\Scripts\python.exe scripts\asr_check.py

# 4) HTTP 端到端冒烟（先另开窗口启动 --dry-run + 指定 token）
.\run_tray.ps1                     # 或 .\.venv\Scripts\python.exe -m app.server --dry-run --token m0-test-token
.\.venv\Scripts\python.exe scripts\smoke_test.py --token m0-test-token --auto-send

# 5) 注入自测（会短暂抢占前台焦点）
.\.venv\Scripts\python.exe scripts\test_inject_tk.py
.\.venv\Scripts\python.exe scripts\test_inject_notepad.py
```

> `smoke_test.py` 是基于 M0 的脚本（默认按 401/200/413/422/410 检查）；M1 新增的 409、设备登记、历史、token 重置在 `tests/test_m1.py` 中覆盖。

## 目录结构（M1）

```
pc/
├─ run_tray.ps1            托盘启动脚本（pythonw，无控制台）
├─ run_tray.py             托盘入口
├─ app/
│  ├─ server.py            FastAPI 服务与路由
│  ├─ runtime.py           运行时：模型/规则/历史/设备/暂停/注入
│  ├─ tray.py              pystray 托盘客户端
│  ├─ windows.py           Tk 窗口：配对二维码 / 设置 / 历史
│  ├─ pairing.py           shunyu://pair 链接生成与解析
│  ├─ rules.py             rules.yaml 模板/读取/转换
│  ├─ history.py           HistoryStore（最近 20 条）
│  ├─ devices.py           DeviceStore（已配对设备）
│  ├─ firewall.py          防火墙规则检测/提权添加
│  ├─ autostart.py         开机自启（HKCU Run）
│  ├─ config.py            配置与数据路径（%APPDATA%\shunyu）
│  ├─ asr.py               SenseVoiceSmall（sherpa-onnx）封装
│  ├─ text_cleaner.py      规则整理引擎
│  └─ injector.py          剪贴板 + Ctrl+V / SendInput Unicode
├─ scripts/                make_tts_wav / asr_check / smoke_test / 注入测试 / ui_check_m1 / tray_probe
├─ tests/                  test_text_cleaner.py + test_m1.py
├─ samples/                测试 WAV 与输出记录（ui/ 为本地截图，已 gitignore）
└─ models/                 SenseVoiceSmall int8（239 MB，已 gitignore）
```

## 已知限制（M1）

- 粘贴到管理员权限窗口（UIPI）不支持；游戏全屏/锁屏不支持。
- 剪贴板恢复对读取极慢的应用可能来不及（可在设置里关闭恢复或加大延迟）。
- 设置里修改端口/监听地址需要重启服务/客户端才生效。
- 托盘图标可能被 Windows 收进 `^` 溢出面板。
- 未做安装包（PyInstaller 等）；当前用 `pc\.venv` 的 Python 运行。
- 模型/规则识别限制同 M0（英文专名可用 `dictionary` 纠正；短停顿逗号不自动补）。
