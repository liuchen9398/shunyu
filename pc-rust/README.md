# 瞬语 — Windows 原生客户端（Rust，`0.10.15-native`）

> 用 **Rust + egui/eframe** 重写的原生 Windows 桌面客户端，替代 Python 托盘版作为当前主客户端。
> 兼容 iOS「瞬语」0.5–0.10.5 的语音（含长语音）、文字、媒体投送与编辑预览协议；配置/规则/历史/设备/Token 全部沿用 `%APPDATA%\shunyu`，**无需重新配对**。

## 特点

- **单文件 exe**：`dist\Shunyu.exe`（约 33.0 MB，已嵌入多尺寸应用图标与全套界面图标（Segoe MDL2 Assets）；静态链接 sherpa-onnx/onnxruntime，运行不依赖 Python / .NET / 安装包；本地极小模型与 llama.cpp **不内嵌**，由用户自行下载放置）。
- **快速启动**：启动即显示 HTTP 服务与原生窗口/托盘图标，模型在后台线程加载（图标状态点琥珀色 → 就绪变绿）；启动期间的识别请求会等待模型就绪（最多 30 秒）而不是直接失败。
- **Win11 Fluent 风格原生界面**（egui 自绘，GPU 加速）：
  - 单窗口 + 左侧导航（带 Segoe MDL2 线性图标）：**概览 / 配对新设备 / 词典与热词 / 记录 / 设置**
  - 跟随系统深浅色与系统强调色（`AppsUseLightTheme` / `AccentColor`，每 1.5 秒检测一次变化）
  - 系统微软雅黑中文字体、DWM 暗色标题栏与 Win11 圆角窗口、卡片/按钮/输入框/下拉/复选框统一主题；侧栏/卡片标题/按钮/状态行带 Segoe MDL2 Assets 图标
  - 概览：三张状态卡（`连接状态` / `语音模型` / `智能整理`）、快捷操作（暂停/恢复、配对新设备、词典与热词、记录）、最近记录 5 条
  - 配对页：网卡友好名（`以太网 / WLAN`，自动映射 GUID）、推荐排序、二维码居中、Token 显示/复制/重置、已配对设备移除、防火墙状态（端口允许规则 + 程序级阻止规则）/一键修复（启动检查失败 1.2s 重试一次，进入配对页再查；检测到阻止规则时显示 `检测到阻止规则（N 条），手机可能连不上` 与 `修复防火墙规则…`，提权清理阻止规则并重建端口允许规则；检测与修复全部后台静默执行，不弹 cmd/终端窗口）
  - 词典页：词条列表、增改删（未选中时删除禁用）、保存并生效（只替换 `rules.yaml` 的 `dictionary:` 段并保留注释）、重新读取、打开文件
  - 记录页：统一按时间倒序展示历史（语音/文本）与收件箱（图片/PDF）——保留历史开关、打开收件箱文件夹、类型筛选 chips（全部/语音/文本/图片/PDF）+ 搜索、每页 40 条「显示更多」、文本截断 100（概览）/200 字（记录页）、卡头 `共 N 条` + 清空历史/清空收件箱（模态确认）；每行 `复制`/`打开` + `删除`（单条删除：历史移除索引条目，媒体同时删除 `inbox/` 文件；成功 toast `已删除`）；概览「最近记录」合并显示前 5 条（同样可复制/打开/删除）
  - 设置页（三个 Tab + 顶部固定保存栏）：`常规`（粘贴、整理与历史、**接收提醒**（`Windows 系统通知` / `桌面浮层通知` / `提示音` / `任务栏闪烁` / `应用内提示` 五项独立开关））/ `智能整理`（**智能润色** + **在线整理**）/ `服务与关于`（监听地址/端口、诊断与日志、关于与退出）；固定栏含 `保存设置`、`重新载入当前设置`、`有未保存更改` 提示；保存时未改动的「保留历史」以运行时最新值为准
  - 确认框：全屏半透明遮罩 + 弹窗（点击遮罩或 Esc 取消），危险操作带删除图标
- **原生系统托盘**（`tray-icon` + `muda`，独立 Win32 消息线程）：
  - 状态点：绿=服务中 / 灰=已暂停 / 琥珀=正在加载模型 / 红=异常（服务启动失败或模型加载失败）
  - 菜单：打开主窗口、暂停接收（`Ctrl+Alt+Space`，勾选）、记录（N 条新）、配对新设备、词典与热词、设置、导出诊断日志、打开日志目录、开机自动启动（勾选）、退出
  - 左键单击/双击托盘图标打开主窗口；**关闭主窗口 = 隐藏到托盘**，托盘「退出」才真正退出；`--minimized` 启动时只显示托盘
  - 单实例（与 Python 版共用 `Local\ShunyuTrayMutex`）：再次启动会唤起已有窗口
- **全局快捷键**：`Ctrl+Alt+Space` 暂停/恢复接收、`Ctrl+Alt+R` 重贴最近一条（可在设置里关闭）
- **手机文字投送**：`POST /api/text`（默认原样，仅裁剪首尾空白；`mode=light` 走规则整理）；iOS 顶栏发送入口（粘贴/发送）、离线队列自动重试
- **手机图片/文件投送**：`POST /api/media`（PNG/PDF ≤20 MB）保存到 `%APPDATA%\shunyu\inbox` 并记录到 `inbox.json` 索引（最多 200 条，启动加载时过滤已删除文件）；PNG 可同时写入剪贴板（`CF_DIB`）供直接 Ctrl+V；iOS 相册、系统文档扫描、OCR、分享扩展可发；`GET/DELETE /api/inbox` 查看/清空
- **接收提醒（0.10.9–0.10.12；0.10.15 调整触发时机）**：语音/文本仅在**真正发送成功**后触发一次提醒（直发 `auto_send=1` 注入成功，或预览确认后 `/api/commit` 注入成功；摘要取最终提交文本，编辑后按编辑文本）；预览确认松手识别完成只暂存待发送、**不提醒**，注入失败转待发送、取消均不提醒；图片/PDF（`/api/media` 保存成功，直接写入收件箱/图片剪贴板）仍触发提醒（`Runtime` 回调 → `SharedUi` 队列 → 托盘线程）：
  - **桌面浮层通知**：自绘 Win32 置顶小窗（`notify.rs::NoticeWindow`；`WS_POPUP` + `WS_EX_TOPMOST|WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE`，`WM_MOUSEACTIVATE → MA_NOACTIVATE` 不抢焦点、不占任务栏），430×104 逻辑像素（按 DPI 放大），显示在主显示器工作区右下角；左侧琥珀条、标题 `收到文本/语音/图片/文件`、摘要/文件名（≤36 字，超出 `…`）、右上角 `瞬语`；显示 5 秒（新通知更新文本并重新计时），点击浮层打开并置前主窗口；不依赖系统通知设置；
  - **Windows 系统通知**：复用托盘图标显示 `Shell_NotifyIconW(NIM_MODIFY, NIF_INFO)` 气泡（`NIIF_INFO|NIIF_NOSOUND|NIIF_RESPECT_QUIET_TIME`；uID 运行时用 `Shell_NotifyIconGetRect` 在 1..=32 探测，实测 `tray-icon` 0.29 为 2，失败回退 1）；
  - **提示音**：`PlaySoundW` 异步播放 `%SystemRoot%\Media\Windows Notify System Generic.wav`（`SND_FILENAME|SND_ASYNC|SND_NODEFAULT`），缺失回退 `MessageBeep(MB_ICONASTERISK)`；
  - **任务栏闪烁**：窗口可见且非前台时 `FlashWindowEx(FLASHW_ALL, uCount=3)`；
  - **应用内提示**：窗口可见时底部 toast `收到文本：<摘要>` / `收到语音：<摘要>` / `收到图片：<文件名>` / `收到文件：<文件名>`；
  - 设置页「常规 → 接收提醒」开关（`config.json` 布尔字段，缺省 `true`，旧配置缺字段按开启处理）：`notify_balloon`（Windows 系统通知）、`notify_popup`（桌面浮层通知）、`notify_sound`（提示音）、`notify_flash`（任务栏闪烁）、`notify_toast`（应用内提示）；托盘线程每轮读取当前配置即时生效；日志 `[notify] kind=... chars=... toast=... popup=... balloon=Some(...) sound=Some(...) flash=... shown=...`（不记录正文）。
- **防火墙阻止规则检测与修复（0.10.13）**：启动与进入配对页时在后台检查两类防火墙状态——端口允许规则（`Shunyu PC` / 旧 `Shunyu PC M0 (TCP 17890)`，端口 17890）与**针对当前 exe 的程序级入站阻止规则**（Windows 安全中心弹窗被取消/关闭时自动生成，规则名通常为 `Shunyu`，公用/专用配置文件，TCP/UDP 各一条，Block 优先于端口 Allow）。`firewall.rs` 解析 `netsh advfirewall firewall show rule name=all dir=in verbose`（支持中文 GBK / 英文输出；程序路径比较忽略大小写并尝试 canonicalize）；检测到阻止规则时配对页/设置页显示黄色警告 `检测到阻止规则（N 条），手机可能连不上` 与 `修复防火墙规则…` 按钮（日志 `[firewall] 入站允许规则 ... · 检测到程序级阻止规则 [...]`）。点击按钮提权执行的 PowerShell 脚本先清理当前 exe 的入站 Block 规则（`Get-NetFirewallRule -Direction Inbound` 筛 `Action=Block` + `Get-NetFirewallApplicationFilter.Program -ieq $exe` → `Remove-NetFirewallRule -Name`），再删除/重建 `Shunyu PC` 允许规则（TCP 17890、`Profile Private,Public`、`RemoteAddress LocalSubnet`）；完成后刷新状态、日志 `[firewall] 修复完成 ...：无程序级阻止规则`。`blocking_rules_for_current_exe()` 在 netsh 失败/空输出时返回 `None`（保留旧状态，避免误报无阻止规则）。**0.10.14 隐藏窗口**：所有 `netsh` 与 PowerShell 子进程加 `CREATE_NO_WINDOW`（不再每次启动/进配对页闪出 cmd 黑窗）；提权流程改为隐藏 PowerShell → UAC → `wscript.exe`（VBS，UTF-16LE）→ `WshShell.Run(..., 0, True)` 隐藏运行修复脚本，不再出现 PowerShell/Windows Terminal 窗口；脚本文件分别以 UTF-8 BOM / UTF-16LE BOM 写入（兼容中文路径）。
- **局域网自动发现（mDNS）**：HTTP 服务启动后广播 `_shunyu._tcp.local.`（`mdns-sd 0.23`）——实例名为电脑名，主机 `shunyu-<主机名>.local.`，TXT 仅 `name` / `version` / `proto`（**不包含 Token**）；`0.0.0.0` 自动广播本机地址，绑定特定 IP 时只广播该 IP；失败只记日志；退出时注销；`health.features` 含 `mdns`
- **长语音分段**：`POST /api/utterance` 支持最长 300 秒 WAV（请求体 ≤12 MB）；>60 秒按静音切 ≤28 秒片段逐段识别、按序合并成一条成稿后统一走一次规则整理，整条语音只记一条历史；响应带 `segments`
- **预览可编辑**：`POST /api/commit` 支持可选 `text`（手机预览编辑后的文本），同步更新待发送、历史条目与 `Ctrl+Alt+R` 重贴内容；旧请求不带 `text` 行为不变
- **自动粘贴**：剪贴板 + Ctrl+V（智能恢复：仅当剪贴板仍是本次文本才恢复），失败回退 SendInput Unicode 逐字；失败诊断（管理员目标窗口 `elevated_target` / `sendinput_failed`、前台进程、文本保留在剪贴板）
- **粘贴保护**：自动粘贴前检测前台，命中则不写剪贴板、不发送按键，返回 `ok:false, error:"protected", protection:"…"`，文本照常进入历史/待发送并提示 `自动粘贴失败：…已跳过自动粘贴`：
  - 密码框：原生编辑控件 `EM_GETPASSWORDCHAR` + UI Automation（`IUIAutomation::GetFocusedElement` → `CurrentIsPassword`，覆盖浏览器 / Electron / WPF 等；`windows 0.101`，线程内 `CoInitializeEx(MTA)`）；
  - 敏感程序名单（密码管理器与系统凭据界面：KeePass / KeePassXC / 1Password / Bitwarden / LastPass / Dashlane / Keeper / Enpass / RoboForm / LogonUI / LockApp / consent / CredentialUIBroker）；
  - 管理员窗口（瞬语自身未提权时）；无焦点/桌面/任务栏（`secure_desktop`）；
  - 已知限制：.NET WinForms `UseSystemPasswordChar` 密码框实测两者均无法识别
- **规则整理**：口头禅（含弱填充词）、重复合并（叠词白名单）、改口保留后半句（“不对，我是说…”）、保护词、语音口令 `换行 / 新段落 / 删除上一句`、词典纠错、自定义正则 `replacements`、中文百分比 ITN、规范清洗（全半角/中文标点/省略号/重复句折叠）、轻结构化（第一/第二、首先/其次/最后、1. 2. 3. → 分行编号）、场景模板（`engine: rule|llm` 与 `prompt`，缺省 rule）、中英空格、异常语种字符清理、句末句号、超长回退原文不截断；正则带缓存（回归样本平均约 1 ms 内）；`rules.yaml` 缺失自动生成、旧版自动补齐（`max_chars` 500→3000、补齐 `replacements`）
- **第二层本地极小模型润色（可选，默认关闭）**：
  - 模型清单内嵌 `pc-rust/models/llm-models.json`：Qwen2.5-0.5B-Instruct GGUF（主模型 Q4_K_M 491,400,032 字节；可选 Q4_0 428,730,208 字节；均 ≤500 MB、Apache-2.0、记录大小/SHA-256/ModelScope + Hugging Face 链接）；exe 不内嵌模型与推理运行时；
  - 模型导入：设置页「选择模型文件」选本地 `.gguf` → 后台复制到 `%APPDATA%\shunyu\models\llm\<id>.gguf` → 校验大小 → 流式 SHA-256 → 与清单不符则删除临时文件并报错 → 写 `verified.json`；「重新扫描」重算/校验目录中模型；「打开下载页」打开 ModelScope 模型页；「运行环境下载页」（缺 `llama-server.exe` 时显示）打开 llama.cpp Windows CPU x64 zip；
  - 推理运行时：外置 `llama-server.exe`（查找 `%APPDATA%\shunyu\llm\` → exe 同目录 → exe 同目录 `llm\`；环境变量 `SHUNYU_LLAMA_SERVER` 可覆盖）；首次请求懒启动常驻子进程（`127.0.0.1` 空闲端口，`-t <润色线程数> -c 2048 -np 1`，`CREATE_NO_WINDOW`，加载上限 10 秒）；Windows Job Object（`KILL_ON_JOB_CLOSE`）保证瞬语退出、崩溃或被强杀时自动结束 llama-server；
  - 润色调用：OpenAI 兼容 `/v1/chat/completions` 非流式（`max_tokens≤256`、`temperature=0.2`）；仅 `mode=light` 且启用时对规则整理后的 `base`（≤240 字）调用；默认短润色提示词含 3 条 few-shot（去口语/口头改书面/补标点、保留原意/数字/英文/专名/列表）；自定义 `engine: llm` 模板使用其 `prompt` 后用 `format` 包装，`rule` 模板则润色 `base` 后套 `format`；
  - 超时独立线程等待（`llm_timeout_ms` 默认 9 秒，可配 1500–20000 ms），超时/传输失败停止子进程并回退，下次请求懒重启；输出校验：空 / >320 字 / 扩写比例异常 / 解释性拒绝语 / **丢失输入中的英文或数字关键 token（长度≥2）** 均视为不合格；未下载、缺运行环境、超长、超时、输出异常全部回退第一层规则结果；
  - 响应新增 `llm` 状态对象（`used/status/model?/reason?/ms/template_engine?`）与 `timings.llm_ms`；`/api/health` 新增 `llm` 状态对象、`features` 含 `llm_local`、`templates[].engine`；旧 iOS 忽略未知字段；
  - 实测（4 线程，本机 CPU）：常驻短润色约 0.3–0.6 秒/次，首次含加载约 1.3–2.3 秒；未下载/缺运行环境/超长 <3 ms 回退；默认关闭不影响基础语音输入。
- **第三层在线 API 整理（可选，默认关闭）**：
  - 预设 **DeepSeek**（`https://api.deepseek.com` / `deepseek-flash`，请求带 `thinking: {"type":"disabled"}` 关闭思考；若服务端 400/422 且响应含 `thinking` 则去掉该字段重试一次）；**自定义** OpenAI 兼容 `接口地址`（`https://…/v1` 或完整 `…/chat/completions`）/`模型`/`Key`；
  - **API Key 只存 Windows 凭据管理器**（Generic，目标 `Shunyu/OnlineApiKey`，`CRED_PERSIST_LOCAL_MACHINE`）；不写入 `config.json`、日志、诊断 zip、`/api/health`、响应，也不传给手机；失败日志 detail 中的 Key 替换为 `***`；自定义服务允许空 Key（不带 `Authorization`）；
  - 请求只含 `system`（提示词）+ `user`（规则整理后的 `base`，≤3000 字），`temperature 0.2`、`max_tokens 1024`、`stream false`；固定 10 秒超时；输出清理（复用本地润色前缀清理）并校验空 / >4000 字 / 拒绝语 → `invalid_output`；
  - **三层调度**：仅 `mode=light`；在线启用 → 对 `cleaned.base` 调用在线，成功套模板 `format` 返回（`llm={used:false,status:"skipped"}`）；失败/超时/限流/余额不足/输出异常 → 若本地润色启用则尝试第二层 → 否则回退第一层规则结果；`raw` 不调用；
  - **用量与上限**：`%APPDATA%\shunyu\online-usage.json` 按本地日期记录 `{date,calls,prompt_tokens,completion_tokens,cache_hit_tokens,cost_yuan}`，跨日归零；每日调用上限默认 100（1–10000），HTTP 200 解析成功即计数（输出校验失败也计，HTTP 错误/超时/本地拦截不计）；DeepSeek 估算费用（工作日高峰 9–12/14–18 翻倍，缓存命中/未命中/输出分价，本地时区未区分法定节假日；自定义不计费用）；
  - 响应新增 `online` 对象与 `timings.online_ms`；`/api/health` 新增 `online` 对象（enabled/provider/model/state/daily_limit/today/last，不含 Key 与 base_url）与 `features` 的 `online_api`；
  - 默认模板新增 `req` 需求整理 / `minutes` 会议纪要（`engine: llm`，prompt 生成 Markdown 小节），旧默认三项 `rules.yaml` 启动自动追加（幂等，自定义模板不动）；手机端从 `health.templates` 自动显示；
  - 实测（真实 DeepSeek）：默认润色/rule 模板/`req`/`minutes` 端到端 0.46–0.94 秒（空闲），高峰约 0.42–0.68 秒；402/429/500/非 JSON/拒绝语/空/超长输出/超时/401/超 3000 字均回退规则结果并记录原因。
- **模型**：SenseVoiceSmall int8（sherpa-onnx 官方 Rust API `sherpa-onnx = 2.0.4`，静态链接）；预热（0.5 s 静音解码）默认开启
- **诊断导出**：桌面生成 `shunyu-diag-YYYYMMDD-HHMMSS.zip`（脱敏 `summary.txt` + 轮转日志；不含 Token/历史文本/设备 ID/词典原文）
- **其他**：开机自启（HKCU Run，可自动把旧 pythonw 自启项更新为当前 exe）、防火墙检测（允许规则 + 程序级阻止规则）/提权修复（添加规则并清理阻止规则）、日志轮转（2 MB × 3）、配置兼容读取并补全 M2 新字段

## 运行

```powershell
# 直接运行（当前已在本机运行）
D:\Claude project\shunyu\pc-rust\dist\Shunyu.exe

# 只显示托盘不弹窗口（自启用）
.\dist\Shunyu.exe --minimized
```

- 数据目录：`%APPDATA%\shunyu`（与 Python 版共用）：`config.json`、`rules.yaml`、`history.json`、`devices.json`、`online-usage.json`（在线用量，按日）、`inbox.json`（收件箱索引）、`logs\shunyu.log`、手机投送的图片/PDF 在 `inbox\`；本地润色模型在 `models\llm\`（含 `verified.json`），推理运行时 `llama-server.exe` 放 `llm\`（或 exe 同目录 / 同目录 `llm\`）；在线 API Key 在 Windows 凭据管理器 `Shunyu/OnlineApiKey`（不在数据目录）；mDNS 仅在局域网广播（不落盘）。
- 模型目录来自 `config.json` 的 `model_dir`（本机为 `pc\models\sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17`）；若未配置则依次查找 `exe目录\models\…`、上级、上上级及项目 `pc\models\…`。
- 从 Python 版切换：先结束 `pythonw run_tray.py` / `python run_tray.py` 进程，再启动 `Shunyu.exe`（两者互斥，端口/Token/数据不变）。
- 回退到 Python 版：托盘退出或结束 `Shunyu.exe`，再运行 `pc\run_tray.ps1`。

## 构建（开发者）

### 云构建（推荐，零本地 `target`）

仓库公开，标准 runner 免费。push 到 `pc-rust` 构建相关路径（`src/**`、`models/**`、`Cargo.toml`、`Cargo.lock`、`build.rs`、`VERSION`）或 workflow 文件会触发 `.github/workflows/pc-rust-build.yml`（`windows-latest`）：

1. `cargo test --release`（**89 项**：规则 28 + 本地润色 `llm` 11 + 在线整理 `online` 10 + 收件箱 `inbox` 2 + 局域网发现 `discovery` 1 + 粘贴保护 `inject` 1 + 提醒 `notify` 2 + WAV/长语音分段 7 + HTTP 集成 19 + 自启/防火墙/单实例 8）；
2. `cargo build --release`（thin LTO + strip；首次会从 GitHub Releases 下载 sherpa-onnx 官方静态库）；
3. 读取 `VERSION`（如 `0.10.15-native`）并把 exe 带上版本号：`build.rs` 注入程序 `VERSION`、Windows 版本资源（`FileVersion`/`ProductVersion`）与图标资源（`assets/shunyu.ico`），产物命名 `Shunyu-<VERSION>.exe`；
4. 上传 artifact `Shunyu-windows-exe`（内含 `Shunyu-0.10.15-native.exe`，保留 30 天）。

云构建成功后把产物下载到 `dist`（agent 每次自动执行）：

```powershell
gh run download <run-id> -n Shunyu-windows-exe -D pc-rust\dist
# 得到 pc-rust\dist\Shunyu-0.10.15-native.exe；需要更新运行版本时停掉 Shunyu.exe 后复制为 dist\Shunyu.exe
```

### 版本号

- 唯一来源：`pc-rust/VERSION`（当前 `0.10.15-native`）；每次推送 `pc-rust/**` 改动前把补丁号 +1（下一次 `0.10.16-native`…）。
- `build.rs` 读取该文件：`SHUNYU_VERSION` 注入程序常量（界面、`/api/health` 的 `version`、日志/诊断），并生成 Windows 版本资源（文件属性里显示 `0.10.15-native`）。
- 版本号字符串只影响展示与 `version` 字段值，不改变 HTTP 协议结构。

### 本地构建（仅在明确需要时）

环境：Rust stable（本机 1.97）+ MSVC 工具链（VS Build Tools + Windows SDK，本机 `G:\vs-buildtools`）。`[profile.dev] debug = 0` 让本地测试不生成调试信息；`cargo test --release` 与发布产物共用 release 依赖，`target` 更小。

```powershell
cd "D:\Claude project\shunyu\pc-rust"

# 测试（89 项）
cargo test --release

# 发布构建
cargo build --release
Copy-Item .\target\release\Shunyu.exe .\dist\Shunyu.exe -Force

# 完成后务必清理
cargo clean
```

- 当前产物：`dist\Shunyu.exe` 与带版本副本 `dist\Shunyu-0.10.15-native.exe` 均来自云构建 run `53177690271`：33,086,976 字节，SHA-256 `c0457805f0515bb8cf5c14752250e163f81acdc055f7b6865633d532d8445254`，exe 文件属性 FileVersion/ProductVersion = `0.10.15-native`、已嵌入应用图标（同一版本不同次云的字节可能不同；`target/`、`dist/` 已 gitignore，可随时重建）。
- **发布后清理构建缓存**：`cargo clean`（本项目 debug + release + sherpa-onnx 预编译缓存曾占约 **9.5 GB**；清理只删 `target/`，不影响已复制到 `dist/` 的发布 exe，下次构建会自动重新下载/编译）。
- 依赖：`eframe/egui 0.31`（glow，图标混排用 `egui::text::{LayoutJob, TextFormat}`）、`sherpa-onnx 2.0.4`、`axum 0.8 + tokio 1.55`、`tray-icon 0.29 + muda 0.22`、`global-hotkey 0.11`、`windows-sys 0.101`（含 `Win32_UI_Controls_Dialogs` 文件选择框、`Win32_System_JobObjects`、`Win32_Security_Credentials` 凭据管理器、`Win32_Graphics_Gdi` 自绘桌面浮层、`Win32_Media_Audio`/`Win32_System_Diagnostics_Debug` 提示音等）、`windows 0.101`（仅 `Win32_UI_Accessibility` + `Win32_System_Com`，UI Automation 密码框检测）、`mdns-sd 0.23`（禁默认 async，仅 `logging`）、`sha2 0.11`、`ureq 2.12`、`serde/serde_json/serde_yaml`、`fancy-regex`、`qrcode`、`image`、`zip`、`chrono`、`winreg`、`winit`(经 eframe) 等；构建依赖 `embed-resource 3`（版本资源 + 图标）。界面图标使用系统自带 `C:\Windows\Fonts\segmdl2.ttf`（Segoe MDL2 Assets，无需额外依赖）。

## HTTP 协议（兼容 0.5–0.7.1 手机端）

基址 `http://<ip>:17890`，请求头 `X-Pair-Token`（常量时间比较），可选 `X-Device-Id` / `X-Device-Name`（percent-encoded UTF-8）。

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/health` | `ok/version("0.10.15-native")/model/model_load_ms/model_warmup_ms/model_ready/model_error/paused/pc_name/max_seconds(60)/long_max_seconds(300)/default_mode/dry_run/features(["text","media","long_audio","edit_preview","llm_local","online_api","mdns"])/llm/enabled…/online/enabled…/text_max_chars(10000)/media_max_bytes(20971520)/audio_max_bytes(12582912)/templates[{id,name,engine}]`；`llm` = `{enabled, model, state(not_imported\|missing\|corrupt\|ready\|runtime_missing\|running\|failed\|verifying\|loading), model_ready, loaded, runtime, last_ms, last_error}`（`missing`=有校验记录但模型文件缺失，`corrupt`=文件大小或校验记录不匹配）；`online` = `{enabled, provider(deepseek\|custom), model, state(disabled\|missing_key\|daily_limit\|ready), daily_limit, today:{calls,prompt_tokens,completion_tokens,cache_hit_tokens,cost_yuan}, last:null\|{status,reason,model,ms,at}}`（不含 Key 与 base_url） |
| POST | `/api/utterance?mode=light\|raw&auto_send=0\|1&template=<id>` | 请求体 = `audio/wav`（≤300 秒、≤12 MB）；>60 秒自动按静音切段逐段识别并合并成一条成稿（整条只记一条历史）；返回 `id/raw_text/text/mode/auto_send/sent/segments/timings/changes/online/llm`（使用模板时带 `template`；直发失败带 `message` 诊断与精简 `inject`）；`timings` 含 `audio_ms/asr_ms/clean_ms/online_ms/llm_ms/total_ms/segments` |
| POST | `/api/text?mode=raw\|light&auto_send=0\|1&template=<id>` | 请求体 = JSON `{"text":"…"}`（上限 10000 字）；`raw`（默认）仅裁剪首尾空白原样发送、`light` 走规则整理（并按配置依次尝试在线/本地润色）；返回结构同上，`id` 前缀 `t_`；文本记录进历史。错误：`422 invalid_json/empty_text`、`413 text_too_large`、`503 paused`、`409 busy`；不走语音模型 |
| POST | `/api/media?paste=0\|1` | 请求体 = 原始文件字节；`Content-Type` 仅 `image/png` / `application/pdf`（≤20 MB）；`X-File-Name`（percent-encoded UTF-8）可选；保存到 `%APPDATA%\shunyu\inbox\`（清洗文件名、重名 `-1` 编号）；`paste=1`（默认）且为 PNG 时写入剪贴板 `CF_DIB`（不恢复旧剪贴板）。返回 `ok/id(m_...)/kind/name/path/size/pasted`。错误：`415 unsupported_media_type`、`422 invalid_media`、`413 media_too_large`、`500 save_failed`、`503 paused` |
| POST | `/api/commit` | `{"id":"...", "text":"..."}`：`text` 可选（预览编辑后的文本，trim 后非空且 ≤10000 字；不带则用原文）；120 秒内有效；失败保留（编辑后的）待发送可重试；返回 `ok/id/sent/text/inject`（失败带 `message`）。编辑文本同步更新历史与重贴最近一条 |
| POST | `/api/cancel` | `{"id":"..."}`；丢弃待发送并从历史移除 |
| GET | `/api/inbox` | 需 `X-Pair-Token`；返回 `{ok:true, items:[{id, kind(image\|pdf), name, size, ts, pasted}]}`（最新在前；不暴露本地 `path`/`file`） |
| DELETE | `/api/inbox` | 需 `X-Pair-Token`；不带参数时删除 `inbox\` 目录下全部文件并清空索引，返回 `{ok:true, cleared:N}`；带 `?id=<id>` 时只删除该条（索引 + `inbox\` 下对应文件），返回 `{ok:true, removed:true|false}`，`?id=` 为空返回 422 `缺少 id` |

错误：`401 bad_token`、`409 busy`、`410 expired`、`413 audio_too_large / text_too_large / media_too_large`、`415 unsupported_media_type`、`422 invalid_audio / empty_text / invalid_json / invalid_media`、`503 paused / model_loading / model_failed`、`500 save_failed`。

**第二层本地润色（可选，默认关闭）**：`llm_enabled=true` 且模型/运行环境就绪时，`mode=light` 会先做规则整理，再用本地 `llama-server` 对规则结果 `base` 润色后套模板格式；响应 `llm = {used, status:"ok"|"disabled"|"fallback", model?, reason?, ms, template_engine?}`，`reason ∈ not_imported | runtime_missing | too_long | timeout | error | no_model | output_invalid`。任何缺失/损坏/超时（默认 9 秒）/超过 240 字/输出不合格都回退第一层规则结果（`text` 不变规则成稿）；`raw` 模式不调用（`llm.status="disabled"`）。`rules.yaml` 模板用 `engine: llm` + `prompt` 指定用本地模型润色；`rule`（默认）模板则在润色后套 format。

**第三层在线 API 整理（可选，默认关闭）**：`online_enabled=true` 时，`mode=light` 对规则整理后的 `base`（≤3000 字）调用在线 API（DeepSeek `deepseek-flash` 或自定义 OpenAI 兼容），成功套模板 `format` 并返回（本地层 `llm={used:false,status:"skipped"}`）；失败时回退第二层（若启用）或第一层规则结果。响应顶层 `online`：成功 `{used:true, status:"ok", provider, model, ms, usage:{prompt_tokens, completion_tokens, total_tokens, cache_hit_tokens, cache_miss_tokens, cost_yuan}, template_engine?}`；失败 `{used:false, status:"fallback", reason ∈ missing_key|daily_limit|too_long|timeout|auth|insufficient_balance|rate_limit|http_error|invalid_response|invalid_output|network|error, provider, model, ms, template_engine?}`；未启用 `{used:false, status:"disabled"}`；`raw` 不调用（`online.status="disabled"`）。API Key 只存 Windows 凭据管理器 `Shunyu/OnlineApiKey`；日志仅记录状态/耗时/tokens/费用。

**收件箱（0.10.0）**：`/api/media` 保存成功后写入 `inbox.json` 索引（`{id,kind,name,file,size,ts,pasted}`，最多 200 条；启动/加载时过滤已删除文件）；`GET/DELETE /api/inbox`；PC 「记录」页将历史（语音/文本）与收件箱（图片/PDF）按时间合并显示。

**粘贴保护（0.10.0）**：所有自动粘贴路径（`/api/utterance`、`/api/text` 的 `auto_send=1`、`/api/commit`、`Ctrl+Alt+R` 重贴）先检测前台；命中保护时返回 `inject={ok:false, method:"protected", error:"protected", protection:"password_field|sensitive_process|elevated_target|secure_desktop", detail, message, clipboard_fallback:false}` 且 `sent=false`，文本保留在待发送/历史，**不改写剪贴板**。检测：原生编辑控件 `EM_GETPASSWORDCHAR`、UI Automation（浏览器/Electron/WPF 等 `CurrentIsPassword`）、敏感进程名单、管理员窗口（瞬语未提权）、无焦点/桌面/任务栏。.NET WinForms `UseSystemPasswordChar` 密码框暂无法识别（已知限制）。

**局域网发现（0.10.0）**：HTTP 服务实际 bind 成功后注册 mDNS 服务 `_shunyu._tcp.local.`（实例名电脑名、主机 `shunyu-<hostname>.local.`、TXT `name/version/proto`，无 Token）；绑定特定 IP 时只广播该 IP；退出时注销。iOS 0.10.0 在健康检查传输失败后浏览此服务并用已保存 Token 验证后重连。

语音请求时限：`/api/utterance` 最多 300 秒且请求体 ≤12 MB（`AUDIO_MAX_BYTES` 常量，不再受旧配置 `max_audio_bytes` 默认 2 MB 影响）；`/api/health` 的 `max_seconds=60` 仅为旧版 iOS 保留兼容，新 iOS 读取 `long_max_seconds=300`。

模型加载中收到 `/api/utterance` 会等待最多 30 秒（不阻塞 `/api/health` 等其他请求）；加载失败返回 503 `model_failed`。

## 目录

```
pc-rust/
├─ Cargo.toml / Cargo.lock
├─ VERSION                  PC 版本号唯一来源（0.10.15-native；下一次改动 0.10.16-native）
├─ build.rs                 读取 VERSION：注入 SHUNYU_VERSION + 生成 Windows 版本资源与图标资源（assets/shunyu.ico）
├─ assets/shunyu.ico        多尺寸应用图标（16–256，来自 design/assets/app-icon.png）
├─ README.md
├─ models/llm-models.json   本地极小模型清单（≤500 MB；名称/参数/量化/大小/SHA-256/许可证/下载链接；编译期内嵌）
├─ dist/Shunyu.exe          最新运行用 exe；dist/Shunyu-<VERSION>.exe 为云构建带版本产物（gitignore）
└─ src/
   ├─ main.rs               入口：日志 → 单实例 → 配置 → Runtime（后台模型）→ HTTP → UI+托盘
   ├─ config.rs             Config（与 Python 字段/默认/校验兼容；含 llm_* 与 online_* 字段）、路径、本机 IP（友好网卡名）
   ├─ logger.rs             轮转日志（2MB × 3）
   ├─ rules.rs              rules.yaml 默认模板/解析（structured/replacements/词典/模板 engine+prompt，默认含 req/minutes 长模板）、旧版升级（旧默认三项追加 req/minutes）、词典读写（保留注释）
   ├─ text.rs               规则整理引擎（规范清洗/改口/ITN/替换/轻结构化；CleanResult.base；含 28 个单元测试与 58 条回归样本）
   ├─ llm.rs                第二层本地润色：清单/模型验证（size+SHA-256，完整性 NotImported/Ok/Missing/Corrupt）/llama-server 懒启动常驻 + Job Object/HTTP 调用/提示词与输出校验（11 个测试）
   ├─ online.rs             第三层在线整理：凭据管理器 Key（CredRead/CredWrite/CredDelete）/DeepSeek 预设与自定义 OpenAI 兼容/thinking 关闭重试/超时/输出校验/用量与限额/DeepSeek 费用估算/最近状态（10 个测试）
   ├─ inbox.rs              收件箱索引（inbox.json：添加/加载过滤缺失文件/清空目录与索引；2 个测试）
   ├─ discovery.rs          局域网 mDNS 广播（_shunyu._tcp.local.，TXT 无 Token，1 个测试）
   ├─ asr.rs                SenseVoice（sherpa-onnx）封装 + WAV 解析 + 长语音切段/合并/编码 + 预热（7 个测试）
   ├─ store.rs              HistoryStore（20 条，含编辑后更新文本）/ DeviceStore
   ├─ inject.rs             Win32 剪贴板（文本/PNG→CF_DIB 图片）+ SendInput + 智能恢复 + 失败诊断 + 粘贴保护（EM_GETPASSWORDCHAR/UI Automation/敏感名单/管理员/无焦点，1 个测试）
   ├─ runtime.rs            共享运行时 + 协议处理（utterance/text 的三层调度：在线→本地→规则与回退、长语音分段/media 索引/commit 编辑文本/cancel/health/收件箱/mDNS 启动与退出）
   ├─ server.rs             axum HTTP 服务（含 18 个集成测试，真实 TCP + HTTP；在线测试用本机假 OpenAI 兼容服务；`/api/inbox`）
   ├─ theme.rs              系统深浅色/强调色、微软雅黑字体、Segoe MDL2 Assets 图标字体（icons 字体族，回退默认字体）、Fluent 视觉、DWM 标题栏
   ├─ tray.rs               独立线程托盘（图标状态点、菜单、未读、动作）+ 共享 UI 状态 + 手机内容到达提醒分发（浮层/气泡/提示音/闪烁/toast）；菜单文案与主界面一致
   ├─ notify.rs             收到手机内容的提醒：事件摘要与文案、托盘气泡（uID 探测）、提示音、任务栏闪烁、自绘右下角置顶桌面浮层 NoticeWindow（2 个测试）
   ├─ ui.rs                 egui 原生界面（5 个页面 + Segoe MDL2 图标 + 记录页统一展示/筛选/搜索/分页 + 设置三 Tab 与固定保存栏 + 模态确认框 + Toast + GGUF 文件选择框；文案走查）
   ├─ diag.rs               诊断 zip 导出（脱敏；含本地润色/在线整理/收件箱/局域网发现/粘贴保护状态，不含 API Key 与 Token）
   ├─ autostart.rs          开机自启（HKCU Run）
   ├─ firewall.rs           防火墙检测（端口允许规则 + 程序级阻止规则，System32 绝对路径 netsh + 查询日志）/提权修复（添加端口允许规则并清理程序级阻止规则）（6 个测试）
   └─ single_instance.rs    互斥量 + 唤起已有窗口
```

## 已知限制 / 待人工确认

- 托盘菜单点击、托盘左键打开窗口、`--minimized` 启动、管理员窗口粘贴失败提示这几条代码路径已实现，但自动化未模拟真实鼠标点击托盘菜单；建议人工点一次确认。
- exe 已嵌入版本资源（FileVersion/ProductVersion 来自 `VERSION`）与多尺寸应用图标（`assets/shunyu.ico`，资源管理器可能缓存旧图标，刷新/复制后可显示）。
- 单文件未签名，首次运行可能触发 SmartScreen；模型不内嵌，需保留模型目录（或修改 `config.json` 的 `model_dir`）。
- 监听地址/端口/线程数/预热修改保存后需重启 `Shunyu.exe` 生效（界面会提示）；全局快捷键固定 `Ctrl+Alt+Space`（暂停/恢复）与 `Ctrl+Alt+R`（重贴最近一条），可一起开关。
- 场景模板/更多口令仍通过编辑 `rules.yaml` + 「重新加载规则」配置；词典有可视化界面；`structured` 与 `replacements` 目前也通过 `rules.yaml` 配置。
- 轻结构化暂未做口令扩展（「分点 / 列表 / 代码块」）与繁简转换；数字/单位补漏仅做中文百分比（时间/金额等保持保守，避免误改）。
- 长语音切段参数固定（>60 秒触发，目标 23 秒 / 上限 28 秒 / 最小 8 秒、静音阈值 RMS 0.012）；段间无标点时仅按静音时长补「。」或「，」。
- `rules.yaml` 旧版自动升级：缺失 `replacements` 时追加空列表，`max_chars: 500` 升为 3000；`templates` 缺失时追加新默认（含 `req`/`minutes`），恰为旧默认三项（todo/email/quote 无 engine/prompt）时追加 `req`/`minutes` 并重新解析校验（幂等），自定义模板不动；`max_chars` 超限时回退压缩空白后的原文且不截断。
- 本地极小模型只做短句轻度润色与短模板（≤240 字输入、≤256 tokens 输出）；复杂改写/长结构化由在线 API（第三层）承担；本地模型/运行环境需用户自行下载并放到约定目录（设置页提供打开下载页/选择模型文件/重新扫描/运行环境下载页），不自动下载大文件。
- 在线 API：只对 `mode=light` 生效、输入 ≤3000 字、输出 ≤4000 字，固定 10 秒超时；DeepSeek 费用为本地估算（高峰按本地时区工作日 9–12/14–18 翻倍，未区分法定节假日，以官网账单为准），自定义服务不估算费用；用量按本地日期归零，限额按成功调用次数；DeepSeek 模型名/价格可能调整；自定义服务当前只支持 `Authorization: Bearer <key>`（空 Key 则不带）；真实 DeepSeek 实测 0.42–0.94 秒/次（本机网络、空闲/高峰）。
- 粘贴保护（0.10.0）：.NET WinForms `UseSystemPasswordChar` 密码框实测无法被 `EM_GETPASSWORDCHAR` 或 UI Automation 识别（列为已知限制）；敏感程序名单为固定列表（可继续补充）；UIA 首次调用可能增加约 50–200 ms 延迟；管理员窗口/敏感程序/无焦点保护由单元测试验证（未 live 模拟）。
- 收件箱与记录（0.10.0）：索引保留最近 200 条，文件不自动删除；`清空收件箱` 删除 `inbox\` 目录下全部文件；`打开` 使用系统默认程序；手机端 0.10.0 未新增收件箱页面（`GET/DELETE /api/inbox` 供后续使用）。
- 单条删除（0.10.8）：记录行 `删除` 不弹确认、无撤销；媒体单条删除会同时删除 `inbox\` 下对应文件（不可恢复；`InboxStore::remove` 仅允许纯文件名，防路径穿越）；PC 与 iOS 记录互相独立，删除不同步（iOS 0.10.2 仅删手机本地历史）；`DELETE /api/inbox?id=` 与旧 `DELETE /api/inbox` 清空语义并存（空 `id` 返回 422，不会误清空）。
- 接收提醒（0.10.9–0.10.12）：Windows 托盘气泡（`Shell_NotifyIcon` `NIF_INFO`）在本机环境/关闭系统通知或专注助手时可能不弹出（本机实测不弹，`Shell_NotifyIconW` 返回成功；独立 C# 同 API 复现同样不弹），桌面浮层为可见提醒兜底；气泡点击不打开主窗口（托盘图标可打开），浮层点击可打开主窗口；浮层仅显示在主显示器工作区右下角，覆盖 5 秒（新通知续期），不写入 Windows 通知中心；提示音固定播放系统 `Windows Notify System Generic.wav`（不受系统“通知声音”单独开关控制，受系统音量/静音影响）；气泡 uID 依赖 `tray-icon 0.29` 内部计数动态探测（实测 uID=2，升级需复测）；0.10.15 起预览确认（`auto_send=false`）识别完成不提醒，点击发送且真正注入成功后按原来源（语音/文本）提醒一次；直发仅注入成功时提醒；注入失败/取消/待发送不提醒；此前版本（≤0.10.14）在识别完成到达时即提醒，`/api/commit` 不重复提醒；窗口隐藏到托盘时无应用内 toast 与任务栏闪烁（浮层/气泡/提示音仍生效）；自动启动后在未点击/输入前本环境首次截屏可能白屏、点击后正常（0.10.8 对照同样复现，未修改，若用户端复现再排查）。
- 防火墙阻止规则（0.10.13；窗口隐藏与提权方式改进 0.10.14）：检测依赖解析本地化的 `netsh` 文本输出，支持中文（GBK）与英文 Windows；其它语言系统可能检测不到阻止规则（端口允许规则检测不受影响）。检测在后台执行（全量入站规则扫描本机约 1.1 秒），启动后约 2 秒内更新状态；每次进入配对页会重新检查（设置页显示启动时或最近一次检查结果）。Windows 在替换 exe 或新网络配置下仍可能再次弹「Windows 安全中心警报」（程序级阻止规则随即可能重新生成）——若点了取消/关闭，程序会检测到并可用「修复防火墙规则…」一键清理；`Shunyu PC` 新规则与旧 `Shunyu PC M0 (TCP 17890)` 可并存。只清理当前 exe 路径对应的入站 Block 规则（不清理已删除旧版本的规则，如 `shunyu-0.10.8-native.exe`）。0.10.14 起子进程全部使用 `CREATE_NO_WINDOW` 或 `wscript` 隐藏运行（窗口监测 0 个新可见窗口）；提权流程依赖系统 `wscript.exe`/VBS 未被禁用（被禁用时会退回失败提示），并在 `%TEMP%` 写入 `shunyu_fw_add_rs.ps1`、`shunyu_fw_add_rs.vbs`、`shunyu_fw_launch_rs.ps1`（含本机 exe 路径，不含 Token）。
- 接收提醒开关（0.10.12）：`config.json` 新增 `notify_balloon` / `notify_popup` / `notify_sound` / `notify_flash` / `notify_toast`（默认 `true`）；旧配置缺字段按 `true` 处理；通知类开关仅在 PC 端（iOS 0.10.5 只有触觉/音效反馈开关）。0.10.15：提醒事件仅在真正发送成功后触发（预览确认松手不提醒，点击发送并注入成功后按原来源提醒；直发仅注入成功才提醒；注入失败/取消不提醒）。
- mDNS（0.10.0）：VPN/虚拟网卡环境可能广播多个地址，由 iOS 端逐个候选验证（每候选 1.5 s 超时）；配置/端口/电脑名修改需重启后生效（mDNS 随 HTTP 服务启动注册）；mDNS 失败只记日志不影响其他功能；`_shunyu._tcp` 的服务名/主机名规则见 `discovery.rs`。
- UI 打磨（0.10.1 批次，PC 0.10.2→0.10.7）：界面图标依赖系统 `segmdl2.ttf`（Windows 10/11 自带；缺失时按钮文字仍在、图标为空白）；记录筛选为文本/文件名子串匹配，无日期分组；无键盘快捷键（切页/保存）与即改即存；toast 无进出动画/类型色，窗口隐藏时后台操作反馈不可见；关闭到托盘无托盘气泡；词典无搜索/脏标记（切页保留、退出丢失）；主按钮/选中态仍跟随系统强调色（未固定品牌琥珀）；防火墙提示可能在新 exe 首次监听时由 Windows 弹出（系统行为）；设置页控件、文件选择框、浏览器下载页、记录页打开/复制/筛选、确认框与托盘菜单通过键盘/鼠标脚本截图验证关键路径，仍建议人工点一次确认。
- 设置页「智能润色」的按钮点击（文件选择框、浏览器打开下载页）、「在线整理」的开关/下拉/输入/`清除 Key`、记录页的 `打开`/`打开收件箱文件夹`/清空确认弹窗与托盘菜单未在自动化中模拟真实鼠标点击，建议人工点一次确认；模型导入/校验/扫描/完整性、Key 凭据读写/脱敏/回退/限额、`/api/inbox`、粘贴保护（WinForms 普通框 + WPF PasswordBox）由单元测试与 live 脚本验证。
- 依赖 GPU/OpenGL（egui glow 后端）；极端无 OpenGL 驱动的远程桌面环境可能无法渲染界面；本机验证环境曾观察到自动启动后未交互前窗口首帧不重绘（点击/输入后正常，0.10.8 与 0.10.12 均复现，属环境/OpenGL 首帧现象，未在代码层修改）。
