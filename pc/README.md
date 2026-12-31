# 瞬语 — Windows 客户端（M2 体验版，`0.3.0-m2`）

> 阶段 2（M2 体验打磨）：托盘常驻客户端 + 配对二维码 + 设置/历史/日志 + 词典与热词管理 + 场景模板 + 规则整理 `rules.yaml` + 本地识别/整理/粘贴 + 粘贴失败诊断 + 全局快捷键 + 诊断日志导出。
> 对应规划：`../docs/产品规划-v1.md` 的 v1.1 范围（5.2、5.4、5.5、6.3、7、8 节）。

## 快速开始

```powershell
cd "D:\Claude project\shunyu\pc"

# 一键环境准备（检查/创建 .venv、安装依赖、检查模型；可加 -Start 顺便启动托盘）
.\scripts\setup.ps1
.\scripts\setup.ps1 -Start

# 托盘客户端（无控制台窗口，后台常驻；图标在任务栏右下角，可能在 ^ 溢出面板里）
.\run_tray.ps1

# 或者前台控制台调试（不含托盘）
.\.venv\Scripts\python.exe -m app.server

# 测试模式：只识别不粘贴（供 smoke_test / 手机联调）
.\.venv\Scripts\python.exe -m app.server --dry-run
```

首次启动会把 M0 的 `pc\config.json` 自动迁移到 `%APPDATA%\shunyu\config.json`（**保留原 token**，旧手机无需重新配对）。
M1 的旧配置与旧 `rules.yaml` 会**自动补齐 M2 新字段/新规则项**（保留已有自定义内容、注释与 token）。

## 配置与数据目录（`%APPDATA%\shunyu`）

| 文件 | 说明 |
|---|---|
| `config.json` | 运行配置（端口、token、粘贴方式、剪贴板恢复/智能恢复、默认整理强度、保留历史、识别线程数、模型预热、全局快捷键等） |
| `rules.yaml` | 规则整理配置（可编辑；设置里可打开/重载；词典窗口可视化编辑） |
| `history.json` | 最近 20 条输出文本（可在设置里关闭保留） |
| `devices.json` | 已配对设备（手机通过 `X-Device-Id` / `X-Device-Name` 请求头自动登记） |
| `logs\shunyu.log` | 轮转日志（单文件 2 MB × 3；不记录完整文本） |

可用环境变量 `SHUNYU_APP_DIR` 覆盖数据目录（测试用）。

## 托盘客户端（`run_tray.py` / `app/tray.py`）

- 托盘图标：App 图标 + 右下角状态点 —— **绿=服务中 / 灰=已暂停 / 红=服务启动失败**
- 菜单：
  - 标题行：`瞬语 — 服务中 :17890`
  - **暂停接收（Ctrl+Alt+Space）**（勾选；暂停时新请求返回 503 `paused`，图标变灰；全局快捷键切换时发托盘通知）
  - **配对新设备…**：IP 下拉（自动过滤虚拟网卡，推荐顺序：Wi‑Fi → 有线 → 其他）+ 二维码 + 地址/Token + 复制 + 重置 Token + 已配对设备（移除）+ 防火墙状态/一键添加规则
  - **最近历史（N 条新）**：子菜单显示最近 8 条（✓ 已发送 / … 预览），点击复制到剪贴板；打开历史窗口或子菜单里“查看全部历史…”会清零未读
  - **词典与热词…**：管理 `rules.yaml` 的 `dictionary`（见下）
  - **设置…**：监听地址/端口、粘贴方式、恢复剪贴板与延迟、智能恢复、默认整理强度、保留历史、识别线程数、启动时预热模型、规则文件（打开/重载/词典）、开机自启、全局快捷键开关、防火墙；底部“导出诊断日志…”
  - **导出诊断日志…**：在桌面生成脱敏 zip（`summary.txt` + `logs/`），不包含配对 Token、历史文本、设备 ID、词典原文
  - **打开日志目录**
  - **开机自启**（HKCU Run；写入 `pythonw.exe run_tray.py --minimized`）
  - **退出**
- 单实例：重复启动会提示“瞬语已在运行”。
- 端口/监听地址修改后可在设置里确认立即重启服务；线程数/预热修改需重启客户端。
- 防火墙：启动时检测 `Shunyu PC`（兼容 M0 的 `Shunyu PC M0 (TCP 17890)`）入站规则，不存在时托盘通知 + 配对/设置窗口可一键提权添加（`New-NetFirewallRule`，Private/Public，LocalSubnet）。
- 全局快捷键 `Ctrl+Alt+Space`：专用线程注册（`RegisterHotKey`），可在设置里关闭（保存即生效）。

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
| `commands` | 映射：`换行: "\n"`、`新段落: "\n\n"`、`删除上一句: "__delete_last_sentence__"`（独立出现时丢弃刚说的最后一句），可自定义（如 `回车一下: "\n"`） |
| `dictionary` | `[{from, to}]`：精确词典/热词纠错（如 `checkGPT → ChatGPT`、`sidely → Sideloadly`）；可在托盘“词典与热词…”里管理 |
| `templates` | 场景模板：`[{id, name, format}]`，`{text}` 为整理后的文本；默认 `todo 待办 "- [ ] {text}"`、`email 邮件 "主题：{text}"`、`quote 引用 "> {text}"`；手机端在设置里选择 |
| `numbers.enable` | 保留开关（数字/时间规范化依赖 SenseVoice ITN） |
| `punctuation.add_final_period` | 句末补句号 |
| `punctuation.space_between_cjk_and_ascii` | 中文与英文字母/数字之间加空格（默认开） |
| `strip_emoji` | 去表情符号 |
| `strip_other_scripts` | 去识别异常混入的其他语种文字（僧伽罗/印度诸文字/泰/藏/缅甸/高棉等，默认开） |
| `max_chars` | 超过字数回退原文（默认 500） |

修改后在 **设置 → 重新加载规则** 立即生效，无需重启（词典窗口保存时自动重载）。解析失败会回退内置默认并在日志记录警告。
词典窗口的“保存并生效”只替换 `dictionary:` 段，尽量保留文件里的注释与其他配置。

## API 摘要（M2，版本 `0.3.0-m2`，兼容 M1 手机端）

所有接口需请求头 `X-Pair-Token: <token>`；可选 `X-Device-Id`（设备唯一 ID）与 `X-Device-Name`（percent-encoded UTF-8 设备名），用于配对窗口的“已配对设备”。

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/health` | 返回 `ok/version/model/model_load_ms/model_warmup_ms/paused/pc_name/max_seconds/default_mode/dry_run/templates`；`templates` 为 `[{id,name}]` |
| POST | `/api/utterance?mode=light\|raw&auto_send=0\|1&template=<id>` | 请求体 = `audio/wav` 原始字节；返回 `id/raw_text/text/mode/auto_send/sent/timings/changes`（使用模板时加 `template`）；直发成功 `sent:true`；直发失败 `sent:false` + `message` 诊断 + `inject`（精简） |
| POST | `/api/commit` | `{"id":"..."}`；预览模式下确认发送；120 秒内有效；失败保留待发送可重试，返回诊断 `message` 与 `inject` |
| POST | `/api/cancel` | `{"id":"..."}`；丢弃预览并从历史移除 |

错误响应统一 `{"ok":false,"error":"机器码","message":"中文说明"}`：

- `401 bad_token`（重置 token 后旧手机）
- `409 busy`（上一条还在处理/粘贴，并发请求直接拒绝）
- `410 expired`（commit 的 id 不存在/已过期）
- `413 audio_too_large`、`422 invalid_audio`、`422 empty_text`（带 timings；原文为空与整理后为空有不同 message）、`500 asr_failed`
- `503 paused`（电脑端暂停接收）

## 粘贴策略（M2）

1. 主路径：保存原剪贴板文本 → 写入待发送文本 → `Ctrl+V` → 等待恢复延迟（默认 250 ms）。
2. **智能恢复**（默认开）：仅当剪贴板仍是本次写入的文本时才恢复原内容；期间被其他程序改动则不覆盖（返回 `clipboard_restore_skipped`）。
3. 剪贴板写入或 `Ctrl+V` 失败 → 回退 SendInput Unicode 逐字注入；都失败 → 文本尽量保留在电脑剪贴板，并返回失败原因：
   - `elevated_target`：目标窗口以管理员身份运行且瞬语不是管理员（提示以管理员运行瞬语或改用普通窗口）；
   - `sendinput_failed`：无法发送按键（未聚焦/被拦截/剪贴板被占用）。
4. 失败诊断含前台窗口标题/进程/是否管理员，写入日志（不含正文）；返回给手机端的 `inject` 去掉前台细节，只保留提示所需字段。

## 自测

```powershell
cd "D:\Claude project\shunyu\pc"

# 1) 单元测试（规则引擎 + M1 + M2；共 48 项）
.\.venv\Scripts\python.exe -m pytest tests -q

# 2) 窗口冒烟：临时数据目录里打开 配对/设置/历史（M1）或 设置/词典（M2）并截图到 samples\ui\
.\.venv\Scripts\python.exe scripts\ui_check_m1.py
.\.venv\Scripts\python.exe scripts\ui_check_m2.py

# 3) 规则/ASR（不启动 HTTP；写 samples\asr_result.json）
.\.venv\Scripts\python.exe scripts\asr_check.py

# 4) HTTP 端到端冒烟（先另开窗口启动 --dry-run + 指定 token）
.\run_tray.ps1                     # 或 .\.venv\Scripts\python.exe -m app.server --dry-run --token m0-test-token
.\.venv\Scripts\python.exe scripts\smoke_test.py --token m0-test-token --auto-send

# 5) 注入自测（会短暂抢占前台焦点）
.\.venv\Scripts\python.exe scripts\test_inject_tk.py
.\.venv\Scripts\python.exe scripts\test_inject_notepad.py
```

> `smoke_test.py` 是基于 M0 的脚本（默认按 401/200/413/422/410 检查）；M1/M2 新增的 409、设备登记、历史、token 重置、模板、诊断在 `tests/test_m1.py` 与 `tests/test_m2.py` 中覆盖。

## 目录结构（M2）

```
pc/
├─ run_tray.ps1            托盘启动脚本（pythonw，无控制台）
├─ run_tray.py             托盘入口
├─ app/
│  ├─ server.py            FastAPI 服务与路由（0.3.0-m2 协议）
│  ├─ runtime.py           运行时：模型/预热/规则/模板/历史/设备/暂停/注入
│  ├─ tray.py              pystray 托盘客户端（热键、未读、词典/诊断菜单）
│  ├─ windows.py           Tk 窗口：配对二维码 / 设置 / 历史 / 词典与热词
│  ├─ hotkey.py            全局快捷键 Ctrl+Alt+Space（RegisterHotKey 线程）
│  ├─ diagnostics.py       脱敏诊断日志 zip 导出
│  ├─ pairing.py           shunyu://pair 链接生成与解析
│  ├─ rules.py             rules.yaml 模板/读取/转换/词典写回/旧版升级
│  ├─ history.py           HistoryStore（最近 20 条）
│  ├─ devices.py           DeviceStore（已配对设备）
│  ├─ firewall.py          防火墙规则检测/提权添加
│  ├─ autostart.py         开机自启（HKCU Run）
│  ├─ config.py            配置与数据路径（%APPDATA%\shunyu）
│  ├─ asr.py               SenseVoiceSmall（sherpa-onnx）封装 + 预热
│  ├─ text_cleaner.py      规则整理引擎（口令/模板/异常脚本清理）
│  └─ injector.py          剪贴板 + Ctrl+V / SendInput Unicode + 智能恢复/诊断
├─ scripts/                make_tts_wav / asr_check / smoke_test / 注入测试 / ui_check_m1 / ui_check_m2 / setup / tray_probe
├─ tests/                  test_text_cleaner.py + test_m1.py + test_m2.py（共 48 项）
├─ samples/                测试 WAV 与输出记录（ui/ 为本地截图，已 gitignore）
└─ models/                 SenseVoiceSmall int8（239 MB，已 gitignore）
```

## 已知限制（M2）

- 粘贴到管理员权限窗口（UIPI）不支持；M2 会明确诊断并提示以管理员身份运行瞬语，或改用普通窗口。
- 剪贴板恢复对读取极慢的应用可能来不及（可关闭恢复/智能恢复或加大延迟）；原剪贴板非文本（图片等）时无法恢复为原格式。
- 设置里修改端口/监听地址需要重启服务/客户端才生效；识别线程数/模型预热修改需重启客户端。
- 全局快捷键固定 `Ctrl+Alt+Space`，设置里只能开关，不能自定义组合。
- 场景模板为纯字符串 `{text}` 占位，不支持多行逐行前缀或条件模板。
- 未做安装包（PyInstaller 等）；M2 提供一键环境脚本 `scripts\setup.ps1`，仍使用 `pc\.venv` 的 Python 运行。
- 托盘图标可能被 Windows 收进 `^` 溢出面板；未读提示只在最近历史菜单文字上显示。
- 模型/规则识别限制同 M0/M1（英文短句可用词典/热词纠错；短停顿逗号不自动补）。
