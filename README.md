# 瞬语 · Shunyu

**把 iPhone 变成 Windows 的无线语音键盘。**

按住手机说话，松开手，文字就出现在电脑当前光标处。语音识别与文本整理都在你自己的电脑上完成——不用账号、不走云端、没有遥测。

![platform](https://img.shields.io/badge/Windows%2010%2F11%20%C2%B7%20iOS%2017%2B-0f1512?style=flat-square)
![local-first](https://img.shields.io/badge/Local--first-ff9b3d?style=flat-square)
![windows-client](https://img.shields.io/badge/Windows%20client-0.10.15--native-1d2922?style=flat-square)
![ios-app](https://img.shields.io/badge/iOS%20app-0.10.6%20build%2014-1d2922?style=flat-square)

<img src="design/screenshots/00-overview.png" width="720" alt="瞬语界面设计总览：待机、按住说话、预览确认、已发送与设置">

> 上图为界面设计稿（`design/`，复古对讲机 × 水晶质感）。iOS App 按此实现，Windows 端为原生 Fluent 风格界面。

## 为什么是瞬语

- **按住说，松手出字**：对讲机式 PTT（Push-to-Talk），不切换输入法、不打断当前应用；预览确认或直发模式可选，上滑即可取消。
- **本地识别与整理**：Windows 上运行 SenseVoiceSmall 本地语音识别；文本整理分三层——规则整理、本地小模型润色、可选在线 API，不开在线就完全不出局域网。
- **不只是语音**：手机文字一键投送；相册、文档扫描、OCR 识别文字直接发到电脑；图片/PDF 收件箱；iOS 分享扩展可从任意 App 投送文本、图片或文件。
- **局域网直连**：扫码配对，mDNS 自动发现与 IP 变化重连；不需要注册账号，没有公网穿透、中继或端口映射。
- **两端原生**：Windows 端为 Rust + egui 的单文件 exe，托盘常驻、全局快捷键、粘贴保护、记录管理一应俱全；iOS 端为 SwiftUI 原生 App，带触觉、合成音效与动画反馈。
- **隐私优先**：配对 Token 只在本机；在线整理 API Key 存在 Windows 凭据管理器；不收集任何数据，也没有遥测。

## 功能一览

### 语音输入
- 按住说话、松手识别，上滑取消；最短 0.35 秒，最长 300 秒长语音自动按静音切段、合并为一条成稿。
- 默认「预览确认」：结果先显示在手机上，可编辑后再发送；也可切换「直发」：松手直接写入电脑光标处。
- 12 根实时电平条 + 复古喇叭格栅随音量发光（iOS），松手、识别完成、发送成功、失败均有音效与触觉反馈。
- 场景模板：待办、邮件、引用、需求整理、会议纪要，可在手机设置页切换。
- 语音口令：`换行`、`新段落`、`删除上一句`。

### 文本整理（三层，逐层可选）
1. **规则整理**：去口头禅、重复与改口，中文标点与 ITN、词典纠错与热词、自定义替换、轻结构化列表；配置在 `rules.yaml`，词典可在客户端里可视化维护。
2. **本地小模型润色**：可选 Qwen2.5-0.5B-Instruct（GGUF，≤500 MB），外置 `llama-server` 常驻推理，超时或输出异常自动回退规则结果。
3. **在线 API 整理**：可选 DeepSeek（`deepseek-flash`）或任意 OpenAI 兼容接口，用于长文本模板整理；Key 只存 Windows 凭据管理器。

### Windows 客户端
- 单文件 `Shunyu.exe`（约 33 MB），不依赖 Python / .NET / 安装包；启动即出窗口与托盘，模型后台加载。
- 概览 / 配对新设备 / 词典与热词 / 记录 / 设置五个页面，跟随系统深浅色，全套 Segoe MDL2 图标。
- 系统托盘常驻；`Ctrl+Alt+Space` 暂停/恢复，`Ctrl+Alt+R` 重贴最近一条。
- 记录页合并展示语音、文本、图片与 PDF：类型筛选、搜索、分页、单条删除、清空历史/收件箱。
- **粘贴保护**：前台是密码框、敏感程序、管理员窗口或无焦点时，不写剪贴板、不发按键，文本照常保留在历史/待发送。
- **接收提醒**：手机发来的语音或文字在真正发送成功后、图片或文件到达时提醒（预览确认松手不提醒，注入失败或取消不提醒），可独立开关「Windows 系统通知」「桌面浮层通知」「提示音」「任务栏闪烁」「应用内提示」——默认全部开启。
- **防火墙自检与修复**：启动和进入「配对新设备」时同时检查端口放行规则与程序级阻止规则；检测到阻止规则会给出提示，可一键清理并重建端口规则，避免“服务正常但手机连不上”；所有检查与修复都在后台静默执行，不弹命令行窗口。

### iPhone App
- 复古对讲机风格主界面：喇叭格栅、黄铜铭牌、TX 指示灯、PTT 大键；适配小屏与键盘弹出。
- 发送页：原生 iOS 表单样式（文本、相册、系统文档扫描、Vision OCR、粘贴与发送）；网络断开时进入离线队列，连上电脑自动补发。
- 触觉反馈、合成提示音（松手 / 识别完成 / 发送成功 / 失败 / 取消）与成功动效均可感知；音效可在设置里关闭。
- 记录页为原生列表：点按复制、右侧删除按钮、左滑删除与长按菜单；保留最近 20 条。
- 设置、记录、发送与重新扫码配对均采用原生 iOS 样式（浅色/暗色随系统）；只有主界面保留复古对讲机风格（首次配对页同主页皮肤）。
- 连接异常快速反馈：上传前先探活，旧地址不可达时通过局域网 mDNS 找回已配对电脑并自动切换；连不上时约 2.5 秒内提示并可点击重试。

## 工作原理

```mermaid
flowchart LR
    A["iPhone · 瞬语<br/>按住说话 / 文本 / 图片 / OCR / 分享扩展"] -->|"局域网 HTTP + X-Pair-Token"| B["Windows · 瞬语客户端"]
    B --> C["本地语音识别<br/>SenseVoiceSmall (sherpa-onnx)"]
    C --> D["三层文本整理<br/>规则 → 本地小模型 → 可选在线 API"]
    D --> E["预览确认 / 写入当前光标<br/>（粘贴保护）"]
    B --> F["本地数据 %APPDATA%\shunyu<br/>配置 / 历史 / 收件箱 / 词典"]
```

- 电脑端是本地 HTTP 服务（默认 `:17890`），手机与电脑需在同一 Wi‑Fi 局域网。
- 所有历史、收件箱文件、规则与模型都保存在本机；在线整理仅在手动启用并填写自己的 Key 后才会访问外网。

## 快速开始

### 准备
- Windows 10 / 11（x64）电脑，iPhone（iOS 17 及以上），两者连接同一 Wi‑Fi。
- **语音识别模型（必须，不随仓库分发）**：SenseVoiceSmall int8（约 239 MB）。从 sherpa-onnx 模型发布页（GitHub `k2-fsa/sherpa-onnx` Releases，tag `asr-models`）下载 `sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17.tar.bz2`，解压到 `pc\models\`；或在 `%APPDATA%\shunyu\config.json` 的 `model_dir` 指定目录。
- 可选：本地润色模型与 `llama-server.exe`（客户端设置页提供下载入口与导入向导）、在线整理 API Key。

### 运行电脑端

当前版本通过 GitHub Actions 云构建分发：

1. 打开仓库 **Actions → `PC Rust · Test & Build Windows exe`**（workflow 文件 `.github/workflows/pc-rust-build.yml`），选择最新一次成功的运行；
2. 下载 artifact **`Shunyu-windows-exe`**，解压得到 `Shunyu-<版本>.exe`；
3. 双击运行。首次启动会在 `%APPDATA%\shunyu\` 生成配置、Token 与日志，托盘图标变绿即表示服务就绪；
4. 首次运行或替换 exe 后 Windows 防火墙可能弹出安全中心警报：勾选「专用网络」「公用网络」后点「允许访问」即可；若误点取消/关闭，客户端会在启动或「配对新设备」页提示「检测到阻止规则」，点「修复防火墙规则…」即可一键清理并放行端口（也可在配对页手动添加防火墙规则）。

也可以从源码构建：

```powershell
cd pc-rust
cargo test --release
cargo build --release
# 产物：target\release\Shunyu.exe
```

### 安装 iPhone 端

1. 打开 **Actions → `iOS M1 · Build unsigned IPA`**（workflow 文件 `.github/workflows/ios-m1-build.yml`），选择最新一次成功的运行，下载 artifact **`Shunyu-unsigned-ipa`**；
2. 在 Windows 上用 [Sideloadly](https://sideloadly.io/) 加自己的 Apple ID 对 `Shunyu-unsigned.ipa` 免费签名并安装（免费签名约 7 天有效，到期重签同一 IPA 即可）；
3. 详细步骤与常见问题见 [无 Mac 构建 iOS IPA](ios/无Mac构建IPA.md)。

### 配对并开始使用

1. 右键电脑托盘图标 → **配对新设备**，选择与手机同一局域网的 IP，显示二维码；
2. 手机打开「瞬语」，允许相机/麦克风/本地网络权限，扫描二维码（或手动输入 IP、端口、Token）；
3. 在电脑上把光标放到要输入的位置；
4. 手机按住 PTT 说话，松手结束：
   - **预览确认**：在手机上检查/编辑识别结果，点「发送」写入电脑；
   - **直发**：松手后直接写入电脑当前光标处，并显示「已发送到电脑」。
5. 按住后上滑到取消区再松手，不会发送；手机顶栏纸飞机进入发送页，可投送文字、图片、扫描件或 OCR 文本。

## 当前版本

| 组件 | 技术栈 | 版本 | 分发方式 |
|---|---|---|---|
| Windows 客户端 | Rust · egui（glow）· 单文件 exe | `0.10.15-native` | GitHub Actions artifact `Shunyu-windows-exe` |
| iOS App | SwiftUI · iOS 17+（含 `ShunyuShare` 分享扩展） | `0.10.6`（build 14） | GitHub Actions artifact `Shunyu-unsigned-ipa`（需自行签名） |

- 协议兼容 iOS 0.5–0.10.6 与 PC 0.5–0.10.15；旧 Python 客户端保留在 `pc/`，可作回退参考。
- 当前为自用体验版，不上架 App Store；下一阶段为 `1.0.0` 冻结发布（只修 bug、验收、GitHub Release 附 exe 与 IPA、CHANGELOG）。

## 仓库结构

```
pc-rust/      Windows 原生客户端（Rust + egui，当前主用）
ios/Shunyu/   iPhone App（SwiftUI）与 ShunyuShare 分享扩展
pc/           旧 Python 客户端（M2 体验版，回退/参考）
design/       界面设计稿、素材与总览图
docs/         产品规划、1.0 路线、各版本验证记录与交接文档
.github/      GitHub Actions 云构建（Windows exe 与 macOS 未签名 IPA）
```

- 客户端细节：[Windows 客户端说明](pc-rust/README.md)（协议、配置、构建、已知限制）· [iOS App 说明](ios/Shunyu/README.md) · [界面设计说明](design/README.md) · [旧 Python 客户端](pc/README.md)
- 本地 HTTP 协议（默认 `:17890`，请求头 `X-Pair-Token`）：`/api/health`、`/api/utterance`、`/api/text`、`/api/media`、`/api/commit`、`/api/cancel`、`/api/inbox`；字段与错误码详见 [pc-rust/README.md](pc-rust/README.md)。

## 构建

- **Windows 客户端**：推送 `pc-rust/**` 自动触发 `.github/workflows/pc-rust-build.yml`（`windows-latest`），运行 `cargo test --release`（89 项）与 release 构建，产物 `Shunyu-<VERSION>.exe`，版本唯一来源为 `pc-rust/VERSION`。本地构建需要 Rust stable + MSVC 工具链。
- **iOS App**：推送 `ios/Shunyu/` 下的源码与工程文件（`Shunyu/`、`Shared/`、`ShunyuShare/`、`project.yml`）自动触发 `.github/workflows/ios-m1-build.yml`（macOS runner，XcodeGen + `xcodebuild`），产物 `Shunyu-unsigned.ipa`，无需 Mac 即可构建；改 `ios/Shunyu/README.md` 等文档不会触发构建。

## 路线与已知限制

- **已完成**：0.5.0 文字投送 → 0.5.1 分享扩展 → 0.6.0 图片/扫描/OCR → 0.7.0 长语音与可编辑预览 → 0.7.1 录音动效 → 0.8.0 本地小模型润色 → 0.9.0 在线 API 整理 → 0.10.0 连接可靠与粘贴保护 → 0.10.1–0.10.12 界面打磨、单条删除、接收提醒与音效反馈；iOS 0.10.4 设置页改为原生系统分组表单（浅色/暗色随系统）；iOS 0.10.5 连接异常快速反馈与自动重连（上传前探活 + mDNS 重发现 + 重试，连不上时约 2.5 秒即提示，不再等 120 秒）；PC 0.10.13 防火墙阻止规则检测与一键修复（启动/配对页提示阻止规则，修复时清理并重建端口允许规则）；PC 0.10.14 隐藏防火墙检测/修复子进程窗口（不再闪 cmd/终端黑窗）；PC 0.10.15 接收提醒仅在真正发送成功后触发（预览确认松手只暂存不提醒，点击发送并注入成功后才按来源提醒）；iOS 0.10.6 非主页统一原生 UI（设置/记录/发送/重新扫码配对）并精简主页重复文案（空闲显示卡、显示屏说明与底部提示）。
- **下一步**：`1.0.0` 冻结发布，详见 [1.0 迭代规划](docs/1.0-规划.md)。
- **已知限制（摘要）**：
  - 体验版，不上架 App Store；iOS 需自备签名，免费签名 7 天有效。
  - 不做公网穿透/中继/端口映射、账号/云同步/遥测与通用大文件互传；手机与电脑需同一局域网。
  - Windows 端依赖 OpenGL（egui glow）；Windows 系统通知可能被系统通知设置或专注助手隐藏，此时以桌面浮层提醒为准。
  - Windows 防火墙在替换 exe 或网络变化后可能再次弹出安全中心警报，误点取消/关闭会生成程序级阻止规则；PC 0.10.15 会检测并提示，可一键修复（检测仅支持中文/英文 Windows；检查与修复后台静默，不弹命令行窗口）。
  - `.NET WinForms UseSystemPasswordChar` 密码框无法识别，粘贴保护对这类控件不生效。
  - iOS 与 Windows 历史记录互相独立，删除不同步。
  - 完整列表见 [0.10.1 打磨记录 · 已知限制](docs/0.10.1-打磨记录.md) 与各目录 README。
- **许可证**：仓库暂未附带开源许可证文件；如需转载或复用代码，请先联系作者。

## 文档

- 规划与设计：[产品规划 v1.1](docs/产品规划-v1.md) · [1.0 迭代规划与三层处理架构](docs/1.0-规划.md) · [界面设计说明](design/README.md) · [交接文档](docs/交接文档.md)
- 里程碑与验证记录：[M0](docs/M0-验证记录.md) · [M1](docs/M1-验证记录.md) · [M2](docs/M2-验证记录.md) · [原生客户端](docs/原生客户端-验证记录.md) · [0.5.0](docs/0.5.0-验证记录.md) · [0.5.1](docs/0.5.1-验证记录.md) · [0.6.0](docs/0.6.0-验证记录.md) · [0.7.0](docs/0.7.0-验证记录.md) · [0.7.1](docs/0.7.1-验证记录.md) · [0.8.0](docs/0.8.0-验证记录.md) · [0.9.0](docs/0.9.0-验证记录.md) · [0.10.0](docs/0.10.0-验证记录.md) · [0.10.1 打磨记录（含 0.10.2–0.10.13）](docs/0.10.1-打磨记录.md)
- 构建与安装：[无 Mac 构建 iOS IPA](ios/无Mac构建IPA.md) · [Windows 客户端](pc-rust/README.md) · [iOS App](ios/Shunyu/README.md)

欢迎通过 GitHub Issues 反馈问题与建议。
