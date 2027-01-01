# 瞬语（Shunyu）

手机对讲机式语音输入器：iPhone 按住说话，Windows 电脑光标处自动出字。

- 手机端：原生 iOS App（SwiftUI）
- 电脑端：**Windows 原生客户端（Rust + egui，`pc-rust/`，`0.10.12-native`）**；旧 Python 客户端保留在 `pc/` 作为回退
- 识别与整理：Windows 本地（sherpa-onnx + SenseVoiceSmall + 规则整理 + 可选本地极小模型润色），可选在线 API 整理（第三层，默认关闭）
- 连接方式：同一 Wi‑Fi 局域网，二维码配对；PC 端 mDNS 广播（`_shunyu._tcp.`），手机 IP 变化 / 换 Wi‑Fi 自动重连
- 目标：先做体验版自用验证，不上架

## 文档

- [产品规划 v1.1](docs/产品规划-v1.md) — 产品定位、范围、功能、架构、协议、里程碑、风险
- [界面设计 v0.1](design/README.md) — 复古对讲机 × iOS 16 水晶风格初版
  - 总览稿：`design/mockup.html`（或 `design/screenshots/00-overview.png`）
  - 单屏截图：`design/screenshots/01-idle.png` … `05-settings.png`
  - 素材：`design/assets/`（背景、App 图标、PTT 键、12 个图标）
- [M0 技术验证记录](docs/M0-验证记录.md) — PC 端链路实测结果与遗留项
- [M1 MVP 体验版交付与验证记录](docs/M1-验证记录.md) — 托盘客户端、iOS 正式 App、真机实测数据与待补项
- [M2 体验打磨交付与验证记录](docs/M2-验证记录.md) — 界面交互修复、词典/模板/口令、粘贴诊断、热键、诊断导出、预热、iOS M2 构建与待验收项
- [Windows 原生客户端（Rust）交付与验证记录](docs/原生客户端-验证记录.md) — `pc-rust/` 0.4.0-native：原生界面/托盘、启动性能、测试与切换实测
- [1.0 迭代规划与三层处理架构](docs/1.0-规划.md) — 1.0 定位与范围、三层文本处理（规则 / ≤500 MB 本地小模型 / 在线 API）、0.5–1.0 版本路线与验收标准
- [0.5.0 验证记录](docs/0.5.0-验证记录.md) — 手机文字直达 PC：`/api/text`、发送页、离线队列、`Ctrl+Alt+R` 重贴；云构建与 live 实测
- [0.5.1 验证记录](docs/0.5.1-验证记录.md) — iOS 分享扩展（文本/链接）与 App Group 共享存储/离线队列；CI 构建与 IPA 结构检查
- [0.6.0 验证记录](docs/0.6.0-验证记录.md) — 扫描与图片投送 + OCR：PC `/api/media`（PNG/PDF 收件箱 + 图片剪贴板）、iOS 相册/扫描/OCR、分享扩展图片/PDF；云构建与 live 实测
- [0.7.0 验证记录](docs/0.7.0-验证记录.md) — 长语音分段（≤300 秒、成稿一条历史）、预览可编辑（`/api/commit` 可选 `text`）、规则整理增强（规范清洗/改口/ITN/自定义替换/轻结构化）+ 58 条回归样本；云构建与 live 实测
- [0.7.1 验证记录](docs/0.7.1-验证记录.md) — iOS 录音动效：电平竖线行波律动、复古喇叭格栅随音量背光闪烁；CI 构建与 IPA 更新
- [0.8.0 验证记录](docs/0.8.0-验证记录.md) — 第二层本地极小模型润色：模型清单/导入校验 SHA-256、llama.cpp 常驻推理（Job Object）、`engine: llm` 模板、超时/缺失/超长回退与真实模型实测（PC `0.8.5-native`）
- [0.9.0 验证记录](docs/0.9.0-验证记录.md) — 第三层在线 API 整理：DeepSeek `deepseek-flash` 预设（关闭思考）+ 自定义 OpenAI 兼容、Key 存 Windows 凭据管理器（失败日志脱敏）、用量与每日上限、三层调度回退、在线长模板（需求整理/会议纪要）与真实 DeepSeek 实测（PC `0.9.1-native`）
- [0.10.0 验证记录](docs/0.10.0-验证记录.md) — 连接可靠与正式版收尾：PC mDNS 广播 + iOS 自动发现/IP 变化重连、粘贴保护（密码框/敏感程序/管理员窗口/无焦点，UI Automation + EM_GETPASSWORDCHAR）、收件箱与记录统一 + `/api/inbox`、模型缺失/损坏检测、exe 图标、全量 UI 文案走查（PC `0.10.1-native` / iOS `0.10.0` build 8）
- [0.10.1 打磨记录](docs/0.10.1-打磨记录.md) — UI/UE 与动画评审整改、记录单条删除、**接收提醒与手机端音效/动效反馈**：iOS 按压反馈/PTT 过渡/状态转场/电平独立对象/自适应布局/触觉预热/OCR 状态/相机权限刷新、合成音效与发送成功光环/勾号弹入；PC 设置分页与固定保存栏、模态确认框、记录筛选/搜索/分页、概览重排、Segoe MDL2 全套界面图标、托盘文案统一；单条删除（PC 0.10.8 / iOS 0.10.2 build 10）；PC 手机内容到达提醒（0.10.9–0.10.12：右下角桌面浮层 + 托盘气泡 + 提示音 + 任务栏闪烁 + 应用内提示，设置页五项独立开关；iOS 0.10.3 build 11：音效 + 视觉反馈）
- [无 Mac 构建 iOS IPA](ios/无Mac构建IPA.md) — GitHub Actions（macOS runner）出未签名 IPA + Sideloadly 装真机

## 代码

- `pc-rust/` — **Windows 原生客户端（当前主用，Rust + egui，`0.10.12-native`）**
  - 单文件 `pc-rust\dist\Shunyu.exe`（约 33.0 MB，无 Python 依赖，已带 exe 图标与全套 Segoe MDL2 界面图标）；启动即出 HTTP/窗口/托盘，模型后台加载
  - 原生 Fluent 风格单窗口（概览 / 配对新设备 / 词典与热词 / 记录 / 设置）+ 原生系统托盘；协议兼容 iOS，配置/规则/历史/Token 共用 `%APPDATA%\shunyu`
  - 可选第二层本地极小模型润色：`pc-rust/models/llm-models.json` 清单（Qwen2.5-0.5B-Instruct Q4_K_M 491 MB / Q4_0 429 MB，≤500 MB，SHA-256 校验），外置 `llama-server.exe`（`%APPDATA%\shunyu\llm\` 或 exe 同目录/`llm\`），模型放 `%APPDATA%\shunyu\models\llm\<id>.gguf`；设置页「智能润色」开关/模型/状态/打开下载页/选择模型文件/重新扫描/运行环境下载页/润色线程数；模型文件缺失/损坏在状态行提示；缺失/损坏/超时/超长/输出异常全部回退规则结果
  - 可选第三层在线 API 整理（默认关闭）：DeepSeek `deepseek-flash` 预设（非思考）+ 自定义 OpenAI 兼容 `base_url/model/key`；API Key 只存 Windows 凭据管理器（不写 config/日志/诊断/手机）；10 秒超时、每日上限（默认 100）、今日用量与 DeepSeek 估算费用；设置页「在线整理」开关/服务/模型/接口地址/API Key/清除 Key/状态/每日上限/今日调用；在线成功套模板格式并跳过本地层，失败回退本地模型或规则结果；默认模板新增 `需求整理`（`req`）与 `会议纪要`（`minutes`，`engine: llm`），旧 `rules.yaml` 自动升级
  - 连接可靠与收尾（0.10.0）：mDNS 广播 `_shunyu._tcp.local.`（TXT 仅 PC 名/版本/协议，无 Token）；「记录」页统一按时间展示语音/文本/图片/PDF 记录（类型标签、打开媒体、打开收件箱文件夹、分别清空历史/收件箱）；`GET/DELETE /api/inbox`；粘贴保护（原生密码框 `EM_GETPASSWORDCHAR` + UI Automation `IsPassword`（浏览器/Electron/WPF 等）+ 敏感进程名单 + 管理员窗口 + 无焦点，保护时不写剪贴板不发按键，文本照常入记录/待发送）；模型缺失/损坏检测；exe 多尺寸图标；全量 UI 文案走查
  - UI/UE 打磨（0.10.1 批次，PC `0.10.2`→`0.10.7`）：设置页拆为「常规 / 智能整理 / 服务与关于」三个 Tab + 固定保存栏（`保存设置`、`重新载入当前设置`、`有未保存更改`）并修复 `keep_history` 旧值覆盖；确认框改为带遮罩的模态（点遮罩/Esc 取消）；记录页类型筛选 chips + 搜索 + 40 条分页、200 字截断、清空按钮移至卡头（`共 N 条`）；概览三卡改为 连接状态/语音模型/智能整理（版本移至设置）；侧栏/卡片/按钮/状态全套 Segoe MDL2 线性图标；配对页二维码居中、左列加宽；托盘文案与主界面统一
  - 记录单条删除（0.10.8）：每条历史/媒体记录行右侧 `删除` 按钮（概览最近记录同样可用）；历史调用 `remove_history` 落盘，媒体调用 `remove_inbox_item` 同时删除 `inbox/` 文件并更新 `inbox.json`；`DELETE /api/inbox?id=<id>` 支持单条删除（返回 `{ok, removed}`，空 id 422，无 id 仍清空全部）；成功 toast `已删除`
  - 接收提醒（0.10.9–0.10.12）：手机文本/语音/图片/PDF 成功到达时触发提醒——右下角置顶桌面浮层（自绘无激活小窗，5 秒/点击打开主窗口，不依赖系统通知设置）、Windows 系统通知托盘气泡（`Shell_NotifyIcon`，uID 运行时探测）、提示音（系统 `Windows Notify System Generic.wav`，缺失回退 `MessageBeep`）、任务栏闪烁（非前台时 3 次）、窗口内 toast（`收到文本：<摘要>` 等，摘要 ≤36 字）；设置页「常规 → 接收提醒」五项独立开关：`Windows 系统通知`、`桌面浮层通知`、`提示音`、`任务栏闪烁`、`应用内提示`（`config.json` 字段 `notify_balloon/notify_popup/notify_sound/notify_flash/notify_toast`，默认全开，旧配置缺字段按开处理）；通知类开关只在 PC 端
  - `pc-rust\README.md`：构建（GitHub Actions 云构建，或本地 `cargo build --release`）、运行、协议、目录与已知限制
  - `.github/workflows/pc-rust-build.yml` — 云构建 Windows exe：GitHub Actions Windows runner 跑 `cargo test --release`（83 项）+ `cargo build --release`，产物 `Shunyu-<VERSION>.exe`（artifact `Shunyu-windows-exe`，监听 `pc-rust` 构建输入；版本号来自 `pc-rust/VERSION`，当前 `0.10.12-native`），构建后下载到 `pc-rust\dist\`
- `pc/` — Windows 客户端（旧 Python M2 版本 `0.3.0-m2`，保留作为参考/回退）
  - 启动：`pc\scripts\setup.ps1`（环境准备）→ `pc\run_tray.ps1`（托盘常驻）；配置/规则/历史/日志在 `%APPDATA%\shunyu`
  - `pc/README.md`：启动、托盘功能、配对二维码、rules.yaml、协议、粘贴策略与自测
- `ios/Shunyu/` — iOS 正式 App「瞬语」（`0.10.3` build 11，SwiftUI，含文本/图片/扫描/OCR 发送页、可编辑预览、长语音上限 300 秒、录音动效、合成音效反馈（松手/识别完成/发送成功/失败，可关）、状态边框脉冲与发送成功勾号光环、mDNS 自动发现/IP 变化重连、统一按压反馈/PTT 与状态转场/自适应布局/记录卡片单条删除与 `ShunyuShare` 分享扩展；见 `ios/Shunyu/README.md`）
  - `.github/workflows/ios-m1-build.yml` — 无 Mac 构建：GitHub Actions macOS runner 编译未签名 IPA（artifact `Shunyu-unsigned-ipa`，监听 `ios/Shunyu/**`）
- `ios/ShunyuM0/` — iOS 最小验证工程（M0 留存，`ios/README.md`；`.github/workflows/ios-m0-build.yml`）
- `.gitignore` — 排除 `.venv`、模型、`pc/config.json`（含 token）、XcodeGen 生成物
- GitHub 公开仓库（origin）：<https://github.com/liuchen9398/shunyu>（公开仓库标准 runner 的 Actions 免费）

## 状态

- 产品名已确认：**瞬语**（2026-12-31）
- 阶段 0（M0）技术验证：**完成** — PC 端链路与 iOS 真机（连上 PC → 按住录音 → 上传识别 → 预览 → 点击发送 → 电脑输入框出现文字）均实测通过，详见 [docs/M0-验证记录.md](docs/M0-验证记录.md)
- 阶段 1（M1）MVP 体验版：**完成并真机跑通** — PC 托盘客户端（配对二维码/设置/历史/日志/防火墙/开机自启/rules.yaml）+ iOS 正式对讲机 App（扫码/手动配对、预览/直发、上滑取消、触觉、设置、历史），真机实测预览/直发/长录音均通过，详见 [docs/M1-验证记录.md](docs/M1-验证记录.md)
- 阶段 2（M2）体验打磨：**完成（PC 端已生效，iOS 待重签安装验证）** — 界面交互修复（去掉重复设置入口、页面切换动画、二级页不再重叠透底）；词典与热词管理、场景模板、删除上一句口令、智能剪贴板恢复、粘贴失败诊断、断线重连增强、全局快捷键 Ctrl+Alt+Space、历史未读提示、诊断日志导出、模型预热、旧 rules.yaml 自动升级、一键环境脚本；PC 48 项测试通过，iOS 构建 run 52959144447（0.3.0 build 2，未签名 IPA 2,469,776 字节），详见 [docs/M2-验证记录.md](docs/M2-验证记录.md)
- 阶段 2.1（PC 原生客户端）：**已完成并切换到原生版运行** — `pc-rust/` Rust + egui 重写：单文件 `Shunyu.exe`（29.6 MB）、原生 Fluent 风格界面与系统托盘、启动约 0.4–0.7 s 出窗口/托盘（模型后台约 1.7 s 就绪）、规则整理 ~2 ms / ASR ~0.2 s；协议/Token/历史/设备与 iOS 完全兼容；`cargo test` 31 项通过；详见 [docs/原生客户端-验证记录.md](docs/原生客户端-验证记录.md)
- 构建方式：仓库已公开；PC 与 iOS 均由 GitHub Actions 云构建（标准 runner 免费），本地不保留 `target/`（详见 `AGENTS.md` 构建约定）
- 1.0 规划：**定稿（尚未进入实现）** — 只做“语音输入 + 手机投送”两条高频主线；文本处理分三层（规则整理默认 / ≤500 MB 本地极小模型润色 / 在线 API 结构化重写）；版本 0.5.0 文字投送 → 0.6.0 扫描与图片 → 0.7.0 长语音与规则增强 → 0.8.0 本地模型 → 0.9.0 在线 API → 0.10.0 收尾 → 1.0.0 发布；详见 [docs/1.0-规划.md](docs/1.0-规划.md)
- 0.5.0（PC `0.5.0-native` / iOS `0.5.0` build 3）：**已实现、云构建通过；PC 已实测并替换运行，iOS 待真机确认** — 手机文字直达 PC：`POST /api/text`（默认原样/`light` 规则整理，上限 10000 字）、顶栏发送入口与发送页（粘贴/发送/待发送状态）、离线队列自动补发、`Ctrl+Alt+R` 重贴最近一条、`/api/health` 增加 `features`；详见 [docs/0.5.0-验证记录.md](docs/0.5.0-验证记录.md)
- 0.5.1（iOS `0.5.1` build 4）：**已实现、CI 云构建通过，待真机确认** — 新增 `ShunyuShare` 分享扩展（从任意 App 分享文本/链接直达 PC 光标；失败入共享离线队列）与 App Group 共享存储（配对/设备 ID/outbox，旧数据自动迁移）；IPA 已含 `ShunyuShare.appex`；详见 [docs/0.5.1-验证记录.md](docs/0.5.1-验证记录.md)
- 0.6.0（PC `0.6.0-native` / iOS `0.6.0` build 5）：**PC 已云构建、实测并替换运行；iOS 云构建通过，待真机确认** — `POST /api/media`（PNG/PDF ≤20 MB，存 `%APPDATA%\shunyu\inbox`，PNG 可写剪贴板）、iOS 发送页「相册 / 扫描 / 识别文字」（Vision OCR）、分享扩展支持图片/PDF；详见 [docs/0.6.0-验证记录.md](docs/0.6.0-验证记录.md)
- 0.7.0（PC `0.7.1-native` / iOS `0.7.0` build 6）：**PC 已云构建、实测并替换运行；iOS 云构建通过，待真机确认** — 长语音（≤300 秒自动分段识别合并为一条成稿）、预览可编辑（`/api/commit` 可选 `text`，历史同步最终文本）、第一层规则整理增强（规范清洗/改口/填充词与重复/百分比 ITN/自定义 `replacements`/轻结构化 `1.` 列表、`max_chars` 3000 且超长不截断）+ 58 条回归样本；PC 测试 50 项通过；详见 [docs/0.7.0-验证记录.md](docs/0.7.0-验证记录.md)
- 0.7.1（iOS `0.7.1` build 7）：**云构建通过，待真机确认** — 录音时显示屏电平竖线随音量与行波相位起伏（60 fps Canvas）、上方喇叭格栅孔洞透出琥珀背光并错相闪烁（30 fps 分档绘制），取消/停止熄灭，遵循减弱动态效果；PC 端未改动；详见 [docs/0.7.1-验证记录.md](docs/0.7.1-验证记录.md)
- 0.8.0（PC 0.8.0 系列迭代至 `0.8.5-native`；iOS 无改动）：**PC 已云构建、实测并替换运行** — 第二层本地极小模型润色：`pc-rust/models/llm-models.json` 清单（Qwen2.5-0.5B-Instruct Q4_K_M 491 MB / Q4_0 429 MB，大小+SHA-256+许可证+ModelScope/HF 链接，不内嵌 exe）；设置页「智能润色」开关、模型、状态、打开下载页 / 选择模型文件 / 重新扫描 / 运行环境下载页、润色线程数；导入复制并校验 SHA-256 → `verified.json`；外置 llama.cpp `llama-server.exe` 懒启动常驻（`-c 2048 -np 1`，4 线程实测常驻约 0.3–0.6 s/次，冷启动约 2.3 s），Job Object 确保退出/强杀不留子进程；`rules.yaml` 模板新增 `engine: rule|llm` 与 `prompt`；默认短润色含 few-shot 与英文数字 token 保留校验；未下载/缺运行环境/超长（>240 字）/超时（默认 9 s）/输出异常全部回退规则结果；响应新增 `llm` 与 `timings.llm_ms`，health 新增 `llm` 与 `features` 的 `llm_local`、`templates[].engine`；PC 测试 63 项通过；详见 [docs/0.8.0-验证记录.md](docs/0.8.0-验证记录.md)
- 0.9.0（PC 0.9.0 系列迭代至 `0.9.1-native`；iOS 无改动）：**PC 已云构建、实测并替换运行** — 第三层在线 API 大模型：DeepSeek `deepseek-flash` 预设（`thinking: disabled`，非思考）+ 自定义 OpenAI 兼容 `base_url/model/key`；API Key 只存 Windows 凭据管理器 `Shunyu/OnlineApiKey`（不写 `config.json`、日志、诊断 zip、health、手机端，失败日志对 Key 脱敏）；固定 10 秒超时、输入 ≤3000 字、输出 ≤4000 字校验；每日调用上限默认 100（1–10000），`online-usage.json` 记录调用次数/tokens/DeepSeek 估算费用（工作日高峰翻倍）按本地日期归零；三层调度（在线启用优先，成功跳过本地层；失败/超时/限流/余额不足/输出异常回退本地第二层或第一层）；`templates` 新增 `req` 需求整理 / `minutes` 会议纪要（`engine: llm`，旧 `rules.yaml` 自动升级追加，手机模板列表自动显示）；设置页「在线整理」区块；响应新增 `online` 与 `timings.online_ms`，health 新增 `online` 与 `features` 的 `online_api`；真实 DeepSeek 实测单次 0.42–0.94 秒（达到 1–4 秒目标），`req`/`minutes` 输出 Markdown 三小节；PC 测试 75 项通过；详见 [docs/0.9.0-验证记录.md](docs/0.9.0-验证记录.md)
- 0.10.0（PC 0.10.0 系列迭代至 `0.10.1-native` / iOS `0.10.0` build 8）：**PC 已云构建、实测并替换运行；iOS 已云构建，待真机确认** — 连接可靠与正式版收尾：PC mDNS 广播 `_shunyu._tcp.local.`（TXT 仅 PC 名/版本/协议，不广播 Token）+ iOS `BonjourDiscovery`（`NetServiceBrowser` 发现、候选地址用已保存 Token 验证后自动切换 IP 重连，节流 15 秒，`NSBonjourServices` 已声明）；粘贴保护（密码框/敏感程序/管理员窗口/无焦点桌面时不自动粘贴、不改剪贴板，文本照常入记录/待发送；`EM_GETPASSWORDCHAR` + UI Automation `IsPassword` 覆盖浏览器/Electron/WPF）；收件箱与记录统一：`inbox.json` 索引、`GET/DELETE /api/inbox`、PC「记录」页按时间合并展示语音/文本/图片/PDF（类型标签、打开媒体、打开收件箱文件夹、清空历史/收件箱确认）；模型缺失/损坏检测（`llm.state=missing|corrupt`、状态行提示、语音模型目录预检）；exe 多尺寸图标（`assets/shunyu.ico`）；全量 UI 文案走查；PC 测试 81 项通过；PC 0.10.0 初测发现 WinForms 密码框不响应 `EM_GETPASSWORDCHAR`/UIA 后追加 0.10.1（UIA 检测 + WPF PasswordBox 实测保护、剪贴板哨兵不变、普通文本框仍正常粘贴）；详见 [docs/0.10.0-验证记录.md](docs/0.10.0-验证记录.md)
- 0.10.1 打磨（PC `0.10.2`→`0.10.12-native` / iOS `0.10.1` build 9 → `0.10.3` build 11）：**PC 已云构建、截图实测并部署运行；iOS 已云构建，待真机确认** — 评审后集中整改 UI/UE/动画：iOS 按压反馈（`PressableButtonStyle`）+ 统一 `Motion` 曲线、PTT 按下/取消区过渡、阶段切换 `opacity/scale` 转场、计时数字过渡、麦克风电平拆为独立 `AudioLevelModel`（首页不再 20Hz 重算）、`GeometryReader` 自适应小屏与键盘、常驻触觉生成器预热、OCR `isRecognizing` 状态、配对页相机权限刷新/扫描线动画、Toast 重入与时长；PC 设置分页 + 固定保存栏 + 未保存提示 + 修复 `keep_history` 覆盖、模态确认框（遮罩/Esc）、记录页筛选/搜索/分页/截断、概览重排、Segoe MDL2 全套界面图标、配对页按钮不换行与防火墙检测重试（0.10.5/0.10.7 修复配对页按钮换行、防火墙启动瞬时检测失败；0.10.3/0.10.5 曾因 `LayoutJob`/`TextWrapMode` 路径错误构建失败后修正）；**记录单条删除**（PC 0.10.8：记录行 `删除` 按钮 + `DELETE /api/inbox?id=`，live 验证 API 与界面删除、toast `已删除`；iOS 0.10.2 build 10：卡片删除按钮 + 长按菜单，仅删手机本地历史）；**手机内容到达提醒**（PC 0.10.9→0.10.12：事件回调 → 托盘线程，右下角自绘桌面浮层（置顶不抢焦点、5 秒/点击打开主窗口）、Windows 系统通知托盘气泡、提示音、任务栏闪烁、窗口内 toast；设置页「常规 → 接收提醒」五项独立开关 `Windows 系统通知`/`桌面浮层通知`/`提示音`/`任务栏闪烁`/`应用内提示`，默认全开；live 验证前台文本、开关保存/生效、最小化闪烁+点击浮层开主窗口、图片媒体；0.10.11 修复浮层窗口同名导致定位错误；测试 83 项通过）；**iOS 音效与视觉反馈**（0.10.3 build 11：运行时合成 5 组短 WAV（松手结束/识别完成/发送成功/失败/取消），`AVAudioSession .ambient` 尊重静音；触觉补充中等/轻反馈；`DisplayCardView` 状态边框脉冲与 `SentResultView` 勾号弹入 + 绿色光环；设置页新增 `音效反馈` 开关；通知类开关仅在 PC 端；测试 83 项通过）；详见 [docs/0.10.1-打磨记录.md](docs/0.10.1-打磨记录.md)
- 等待：用 Sideloadly 重签安装最新的 `0.10.3` build 11 未签名 IPA（`ios\Shunyu\build-out\Shunyu-unsigned.ipa`，2,600,792 字节，SHA-256 `53EFB438…`）并在真机确认 0.5.0–0.10.3 的待验项（发送页/分享扩展/App Group、相册/扫描/OCR、预览可编辑与长语音、录音动效、需求整理/会议纪要模板、mDNS 自动发现与换 Wi‑Fi 重连、按压/PTT 动画、自适应布局、记录单条删除、音效反馈音色/音量与静音表现、发送成功光环/勾号动效）；PC 设置页控件、记录页打开/复制/筛选/删除、接收提醒开关与浮层/提示音/任务栏闪烁/系统通知、确认框与托盘菜单建议人工点一次确认
- 下一步：**1.0.0 冻结发布**（只修 bug；测试与验收；版本号 `1.0.0-native` / iOS `1.0.0`；GitHub Release 附云构建 exe 与未签名 IPA；CHANGELOG、已知限制）
