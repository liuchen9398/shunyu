# 瞬语 iOS App（`ios/Shunyu/`，0.10.6）

> 对讲机式语音输入器的 iPhone 端：按住说话 → 松开得到整理好的文字 → 预览确认或直发 → 文字出现在 Windows 当前输入框。
> 界面按 `design/` 的复古对讲机 × 水晶风格设计稿实现。

## 基本信息

| 项目 | 值 |
|---|---|
| 显示名 | 瞬语 |
| Bundle ID | `com.shunyu.voiceinput` |
| 版本 | 0.10.6（build 14，体验版） |
| 最低系统 | iOS 17.0（仅 iPhone / 竖屏） |
| 构建 | XcodeGen + `xcodebuild`（无 Mac：GitHub Actions `ios-m1-build.yml`，监听 `ios/Shunyu/Shunyu/**`、`Shared/**`、`ShunyuShare/**`、`project.yml` 与 workflow 文件；`README.md` 等文档不触发） |
| 产物 | Artifact `Shunyu-unsigned-ipa` → `Shunyu-unsigned.ipa`（未签名，Sideloadly 免费签名安装） |

## 目录

```
ios/Shunyu/
├─ project.yml              XcodeGen 工程定义（主 App + ShunyuShare 扩展、Info.plist 权限/ATS/版本、App Group）
├─ prepare_assets.py        从 design/assets 生成 Assets.xcassets（图标/背景/PTT 图）
├─ README.md
├─ Shared/
│  └─ SharedStore.swift     主 App 与扩展共享存储（App Group：配对/设备 ID/outbox，旧数据迁移，无权限回退 standard）
├─ ShunyuShare/
│  ├─ ShareViewController.swift  分享扩展：文本/链接/图片/PDF → PC
│  └─ ShunyuShare.entitlements   App Group entitlement
└─ Shunyu/
   ├─ ShunyuApp.swift       入口（在 RootView.swift 内）
   ├─ Shunyu.entitlements   App Group entitlement
   ├─ RootView.swift        根视图、页面层与切换动画、背景、Toast、GlassCard、Chip/Pill；主页保持暗色复古皮肤，设置/记录/发送/重扫码配对等原生页面跟随系统外观（Toast 在原生页用系统材质）
   ├─ AppModel.swift        状态机（idle/recording/processing/preview/sent/error）、录音、网络、设置、历史、模板、导航、文字/媒体投送与离线队列、OCR、IP 变化自动重连；`AudioLevelModel` 独立电平对象、常驻触觉生成器、Toast 序号/时长、`soundEnabled`/`sound(_:)`
   ├─ Feedback.swift        音效反馈 `SoundFeedback`（运行时合成 5 组短 WAV：end/preview/sent/error/cancel；`AVAudioPlayer` 预加载，`.ambient` 与系统混音、尊重静音开关）
   ├─ BonjourDiscovery.swift 局域网 mDNS 发现（`_shunyu._tcp.`；仅返回候选地址，身份由已保存 Token 调 `/api/health` 验证）
   ├─ APIClient.swift       URLSession 客户端（health / utterance / sendText / uploadMedia / commit / cancel；带 template 参数）
   ├─ Models.swift          PairConfig、PairURI、TemplateInfo、HistoryItem、OutboxItem、接口模型、错误类型
   ├─ Theme.swift           调色板（Palette）、字体扩展、`Motion` 动效曲线、`PressableButtonStyle`、`BackButton`
   ├─ HomeView.swift        对讲机主界面（顶栏/格栅/状态行/显示屏/操作区/PTT 区/电平条；自适应缩放与状态转场；显示屏状态边框脉冲、`SentResultView` 成功勾号/光环；0.10.6 精简重复文案）
   ├─ SendView.swift        发送页（原生 Form 分组表单，随系统外观；文本编辑/粘贴/发送、相册、扫描、识别文字、待发送计数；底部主发送按钮）
   ├─ DocumentScanner.swift 系统文档扫描器（VisionKit VNDocumentCameraViewController）
   ├─ PTTButtonView.swift   PTT 主键（素材图 + 按下态换文案 + 手势）
   ├─ PairingView.swift     扫码配对页 + 手动输入回退 + GlassField；首次配对保留复古皮肤，`reScan` 重新扫码配对为原生 Form
   ├─ QRScannerView.swift   AVFoundation 二维码扫描（UIViewControllerRepresentable）
   ├─ SettingsView.swift    设置页（原生 iOS 分组表单 NavigationStack + Form，系统语义色/字体，白底/暗色随系统；发送模式/整理强度/场景模板用原生 Picker 子页，体验开关用原生 Toggle；0.10.6 关于版本 `0.10.6 · 体验版`）
   ├─ HistoryView.swift     记录页（原生 List，保留历史记录 Toggle，长文本 6 行截断，点按复制、右侧删除按钮 + 左滑删除 + 长按菜单单条删除）
   └─ Assets.xcassets/      AppIcon / bg-metal / ptt-idle / ptt-pressed
```

## 功能（对应规划 FR-IOS-01…15 + M2）

- **扫码配对**：相机扫电脑端“配对新设备…”二维码（`shunyu://pair?host=…&port=…&token=…&name=…`），解析后保存；也可展开“手动输入连接信息”填 IP/端口/Token
- **连接状态与重连**：
  - 启动 / 回前台刷新 `/api/health`；未连接时每 6 秒自动重试；已连接时每 30 秒轻量心跳；网络失败自动重试 1 次（0.45 秒间隔）
  - 状态行文字/颜色：`连接中…` / `已连接 · 电脑名` / `已连接 · 电脑名 · 已暂停` / `配对已失效 · 点此重扫` / `未连接 · 点此重试`；点击状态行刷新，配对失效时直接进入重新扫码页
  - 空闲状态显示卡右侧药丸：`需重新配对`（红）/ `电脑已暂停`（琥珀）
  - **IP 变化 / 换 Wi-Fi 自动重连（0.10.0，0.10.5 增强）**：健康检查传输失败时，通过 Bonjour 浏览 `_shunyu._tcp.`（PC 端 mDNS 广播，TXT 只含 PC 名/版本/协议，不含 Token），解析候选 IPv4 地址与端口后逐个用已保存 Token 请求 `/api/health`（1.5 秒超时）；验证通过即更新配对地址并重连（同时刷新模板/暂停状态/离线队列）；发现节流 15 秒（上传前与失败重试可 `force` 跳过），`NSBonjourServices`（`_shunyu._tcp`）已在 `project.yml` 声明。**0.10.5**：`refreshHealth` 第一次传输失败即尝试 mDNS 重发现（不再等第二次 4 秒超时，`health` 默认超时 4→2.5 秒）；语音/文本/媒体上传前先 `ensureReachableForUpload()`（2 秒 `health` 探活 → 失败则强制重发现并验证 → 仍失败立即报 `未连接到电脑…` 并可点重试），上传途中网络错误且重发现成功会重试一次，避免在旧 IP 上等满 120 秒 `utterance` 超时
- **按住说话**：PTT 按住开始（16kHz/16bit/单声道 WAV），松手上传；最长 60 秒自动停止；过短（<0.35 秒）提示
- **上滑取消**：按住后上滑超过 70pt 进入取消区（触觉 + 文案/电平变化），松手不发送
- **录音反馈**：TX 红灯、REC、计时、12 根电平条；开始/取消区/成功/失败触觉（可关）；**音效反馈（0.10.3，可关）**：松手结束短促音、识别完成提示音、发送成功上行三音、失败/取消提示音（运行时合成短 WAV，`.ambient` 尊重静音开关）；松手结束加中等触觉
- **预览确认（默认）**：显示整理结果（可长按选择复制）→【重说】【发送】；发送 = `POST /api/commit`
- **直发**：首页分段切到“直发”，松手后直接写入电脑（`auto_send=1`）；结果仍显示在屏幕上
- **整理强度**：轻整理 / 原样直发（`mode=light|raw`）
- **场景模板（M2）**：模板列表来自电脑端 `/api/health` 的 `templates`；设置页「输入 → 场景模板」用确认弹窗选择（不套用/各模板），选择持久化；上传时带 `template=<id>`；显示卡 meta 仅在预览/发送态显示模板名与字数（如 `待办 · 20 字`，无模板时 `20 字`）；空闲态不显示整理模式/语言标签（0.10.6）
- **错误处理**：未连接、超时、401 配对失效、503 已暂停、409 忙、422 未识别/整理后为空等中文提示；可重试/重说或重新扫码
- **文本投送（0.5.0）**：顶栏纸飞机按钮 → 发送页：输入/粘贴文本 → `POST /api/text?mode=raw&auto_send=1` 直达 PC；网络失败入离线队列并自动补发；`待发送 N 条` 状态
- **图片 / 扫描 / OCR（0.6.0）**：发送页 `相册`（选图 → PNG → `POST /api/media?paste=1`）、`扫描`（系统文档扫描器，单页 PNG / 多页 PDF → `/api/media`）、`识别文字`（Vision 本地 OCR 中文/英文 → 填入发送框）；分享扩展（0.5.1/0.6.0）可从任意 App 分享文本/链接/图片/PDF 直达 PC
- **可编辑预览与长语音（0.7.0）**：预览结果显示为可编辑文本框，点`发送`带编辑后文本提交 `/api/commit`（`text` 字段，历史同步为最终文本）；编辑时收起格栅与 PTT 区、发送/重说按钮保持在键盘上方。录音上限按电脑 `/api/health` 的 `long_max_seconds`（长语音最长 300 秒，旧电脑回退 `max_seconds`），超长语音由 PC 自动分段识别合并成一条成稿；`audio_too_large` 提示为 5 分钟
- **录音动效（0.7.1）**：录音时显示屏的电平竖线随音量与行波相位起伏流动（`TimelineView` + `Canvas`，60 fps）；上方喇叭格栅的孔洞透出琥珀背光，随音量与错相闪烁的暖光/光晕亮灭（30 fps 分档绘制）；取消区或停止时恢复静态；两个动效均遵循「减弱动态效果」；`AppModel` 电平改为快起慢落平滑
- **历史**：最近 20 条（文本/时间/是否已发送/模式），点按文本复制，可清空，可在记录页关闭保留（页面标题“记录”，空状态“暂无记录”，长文本 6 行截断）；**单条删除（0.10.2）**：卡片右下角红色垃圾桶按钮（44pt 命中）或长按卡片菜单 `删除`，删除后 toast `已删除`（仅删手机本地历史，不影响电脑端）
- **设置**（0.10.4 起原生系统分组表单；0.10.6 起设置与所有二级页面统一原生样式，浅色/暗色随系统）：
  - 已连接电脑：设备信息 + 在线状态点、`重新扫码配对`、`移除配对`（红色 + 确认弹窗）
  - 输入：`发送模式`、`整理强度`、`场景模板`（原生 Picker 子页选择，模板为空时点击提示）、`语言`、`语音口令`（说明弹窗）
  - 体验：`保持屏幕常亮`、`触觉反馈`、`音效反馈`（原生 Toggle，默认绿色；音效开启时播放试听）、`保留历史记录`（进入记录页）
  - 关于：版本（`0.10.6 · 体验版`）、型号；footer 灰字 `语音识别在局域网完成`；左上角系统返回按钮 `返回`、导航标题 `设置`
- **常亮与中断**：默认前台保持常亮；来电/音频中断或切后台自动取消录音并提示；录音/处理中同样防息屏
- **界面交互（M2）**：
  - 首页只保留 PTT 两侧的「记录 / 设置」两个侧键（已移除顶栏重复的设置圆钮）
  - Home ↔ 设置 ↔ 历史 ↔ 重新扫码配对 全部带 0.28 秒滑入滑出 + 透明度过渡；0.10.6 起记录/发送/重扫配对等原生二级页使用不透明系统分组背景（设置页自身为原生 Form 背景），不再铺 `MetalBackground`；层级：Home 0 / 设置 3 / 历史 4 / 发送 5 / 重扫配对 10 / Toast 20
  - 显示卡与操作区随状态机有轻过渡（0.2 秒）
- **动画与交互打磨（0.10.1）**：
  - 统一动效曲线 `Motion`（tap/state/quick/page/panel）；`PressableButtonStyle` 按压反馈覆盖各页面按钮、设置行、历史卡片；返回按钮统一 `BackButton`（视觉 36pt / 命中区 44pt）
  - PTT：常态/按下素材交叉淡入、按下 spring 缩放、按下浮层 transition；取消区文案/浮层/卡片/格栅暖光/`pttCaption` 过渡
  - 状态转场：显示卡内容与操作区 `.id(phase)` + opacity/scale；状态行连接/阶段过渡、计时数字 `.contentTransition(.numericText())`；Toast 同文案可重触发（`toastSeq`）且时长随字数 1.9–4 秒
  - 性能：录音电平单独 `AudioLevelModel`（仅格栅/电平条观察），首页不再 20Hz 重算；`elapsed` 按整秒发布；常驻触觉生成器 `prepare()` 预热
  - 自适应：`GeometryReader` 按可用高度等比压缩格栅/显示屏/PTT（SE/mini 不溢出）；预览编辑时显示屏高度随可用高度伸缩
  - 发送页：OCR `isRecognizing`（按钮禁用、`识别中…`）、`ScrollView` 避免键盘溢出、空草稿占位 `输入要发送的文字`；配对页：从系统设置返回刷新相机权限、扫码框扫描线动画、手动区 chevron 旋转与展开过渡
  - 减弱动态效果：Grille/LevelBars 停动画、页面转场改纯淡入淡出、扫描线关闭
  - 记录单条删除（0.10.2）：卡片拆分“文本区点按复制 + 右下角删除按钮”，并支持长按菜单 `删除`；`AppModel.deleteHistory(id:)` 以 `Motion.state` 从本地历史移除并持久化，toast `已删除`
- **音效与视觉反馈（0.10.3）**：
  - 音效（`Feedback.swift`）：`SoundFeedback` 运行时合成 `end`/`preview`/`sent`/`error`/`cancel` 五组短 WAV（44.1kHz/16bit，正弦 + 二次谐波 + 起音/指数衰减），无素材文件；播放前切 `AVAudioSession` 到 `.ambient` + `.mixWithOthers`（静音时无声，由触觉与动效补充）；`AppModel.soundEnabled`（默认开，`UserDefaults` `soundEnabled`）控制。
  - 触发：松手结束录音 `end` + 中等触觉；录音太短 `cancel` + warning；上滑取消 `cancel` + light；识别完成进预览 `preview`；直发成功/提交成功/文本/图片/扫描/队列补发/配对成功 `sent`；粘贴失败/发送失败/上传失败/OCR 无文本/各类错误 `error`；OCR 成功 `preview`；网络排队 `cancel`。
  - 视觉：`DisplayCardView` 状态变化边框脉冲（preview 琥珀 / sent 绿 / error 红，0.7 秒淡出，减弱动态效果时关闭）；`.sent` 使用 `SentResultView`（勾号 spring 弹入 + 绿色光环扩散，减弱动态效果时直接显示静态结果）。
  - 设置：体验区 `触觉反馈` 后新增 `音效反馈`（`开启/关闭`）；版本行 `0.10.3 · 体验版`。通知类开关只做在 PC 设置页（手机端不新增通知开关）。
- **设置页原生样式（0.10.4，build 12）**：
  - `SettingsView` 重写为 `NavigationStack` + `Form`（系统 inset grouped 分组表单），使用系统语义色（`.primary`/`.secondary`/`Color(.systemGroupedBackground)`/`Color(.tertiaryLabel)`）与系统字体，不再使用 `Palette`/`GlassCard`/`BackButton`/复古头部（`SETTINGS` 副标题）与 `SHUNYU · 2026` 页脚。
  - 导航栏标题 `设置`（inline），左上角系统 toolbar 返回按钮 `返回`；Section 保留 `已连接电脑`、`输入`、`体验`、`关于`。
  - `发送模式`/`整理强度`/`场景模板` 改为原生 `Picker` + `.navigationLink` 子页（选择后自动返回；保留原触觉反馈；模板列表为空时点击行仍 toast 提示）；`语言`/`版本`/`型号` 用 `LabeledContent`；`保持屏幕常亮`/`触觉反馈`/`音效反馈` 改为原生 `Toggle`（系统默认绿色开关；音效开启经 `toggleSound()` 试听）；`保留历史记录` 点击进入记录页；`重新扫码配对` 蓝色文字按钮、`移除配对` 红色 destructive 按钮（原 alert 保留）。
  - `RootView`：设置页不再套 `MetalBackground`，保留原滑入转场；`.preferredColorScheme` 动态化——仅当设置页显示且其上没有记录/重扫配对/发送页时传 `nil`（跟随系统浅色/暗色，系统浅色为白底/浅灰卡片，暗色为黑底/深灰卡片），其它页面仍强制 `.dark`（复古页面状态栏/键盘保持暗色）。
  - 验证：云构建 run `53121400644` 成功；IPA 2,587,814 字节、SHA-256 `283512ED0BD8A7358E46038D603D7DA5FD7B66FE785F1D4797EE0BFBFEE371A1`，Info.plist `0.10.4/12`；浅色/暗色实际渲染与子页交互待真机确认。
- **连接超时排查与自动重连改进（0.10.5，build 13）**：
  - 背景：用户真机反馈录音后一直显示“正在识别”，约 120 秒后提示“电脑响应超时，请检查电脑端是否正常运行”；PC 端排查（`docs/0.10.1-打磨记录.md` 4.4）确认服务正常、请求未到达电脑，`devices.json` 的 `last_seen` 停在 11:36；原逻辑上传不会重发现、`refreshHealth` 要等两次 4 秒超时后才重发现，且 `utterance` 超时为 120 秒。
  - **最终根因（USB 真机取证 + 管理员修复）**：不是电脑 IP 变化，而是 Windows 防火墙存在程序级**阻止**入站规则 `Shunyu`（公用配置文件、TCP/UDP、程序 `dist\shunyu.exe`）及旧 `shunyu-0.10.8-native.exe` 阻止规则，当前网络为“公用”时阻止规则优先于端口允许规则 `Shunyu PC M0 (TCP 17890)`；手机 `pymobiledevice3 pcap` 显示 SYN 已发到电脑网卡 MAC（`192.168.1.104 → 192.168.1.201:17890`）但无应答，`syslog` 显示 `NSURLErrorTimedOut (-1001)` 每 5–6 秒重试。管理员删除两条阻止规则后 ≤6 秒自动连上（`devices.json last_seen = 2027-01-02 01:00:57`，设置页显示 `DESKTOP-57JJIRK / 192.168.1.201:17890` 绿点「在线」）。
  - 改动：`rediscoverPairedPC(force:)`（可跳过 15 秒节流）；`ensureReachableForUpload()`（2 秒 `health` 探活 → 等待进行中的发现 → 强制 mDNS 重发现并用已保存 Token 验证 → 失败置 `connected=false`）；`performUpload` 先探活（失败立即 `未连接到电脑，请确认手机与电脑在同一 Wi‑Fi，并检查电脑端是否正常运行`，保留 `.upload(data)` 重试）并把成功处理抽为 `handleUploadResult(_:data:mode:direct:)`；`sendDraftText`/`uploadMedia` 同样先探活（文本不可达立即入离线队列，媒体上传途中网络错误重发现后重试一次）；`refreshHealth` 第一次失败即重发现；`APIClient.health(timeout:)` 默认 2.5 秒。效果：连不上时 2.5 秒内失败并每 5–6 秒自动重试，不再等 120 秒；mDNS 重连作为电脑 IP 变化时的备用路径保留。
  - 构建：run `53165194779`（commit `8349bb9`），attempt 1 因 macOS hosted runner 容量不足未分配而失败，`gh run rerun` 后 attempt 2 成功；IPA 2,593,279 字节、SHA-256 `238C18CC97D31559B5D295A59A8B4EB8D6C34E6C3AF2410C3B7E0CF4A6180E4E`，Info.plist `0.10.5/13`。真机验证：0.10.5 已安装、防火墙阻止规则删除后自动重连成功（覆盖安装保留配对，无需重新扫码）；验证中还确认 0.10.4 设置页原生分组表单在系统暗色外观下显示正常（黑底、深灰卡片、系统绿色 Toggle、蓝色链接/红色移除）。

- **非主页统一原生 UI 与主页文案精简（0.10.6，build 14）**：
  - `RootView`：`preferredColorScheme` 在设置/记录/发送/重新扫码配对任一显示时返回 `nil`（跟随系统浅色/暗色），仅主页（及首次配对）强制 `.dark`；`pageLayer` 背景由 `MetalBackground` 改为系统分组背景 `Color(.systemGroupedBackground)`；`ToastOverlay` 在原生页面改用 `.regularMaterial` 胶囊 + 系统主色文字，主页保留复古胶囊。
  - `HistoryView`：重写为原生 `NavigationStack + List`——`保留历史记录` Toggle、状态标签（`✓ 已发送` / `… 预览`）与模式/日期、正文 6 行截断、点按文本复制、右侧垃圾桶按钮 + 左滑删除 + 长按菜单删除、`清空历史` 红色按钮 + 确认 alert、空态 `暂无记录`。
  - `SendView`：重写为原生 `NavigationStack + Form`——`TextEditor` 草稿与占位 `输入要发送的文字`、`相册`/`扫描`/`识别文字`/`粘贴` 行按钮、底部 `safeAreaInset` 主发送按钮（`发送` / `发送中…`）、`待发送 N 条`；相册 `PhotosPicker` 与 VisionKit 文档扫描保持系统原生；`onAppear` 自动聚焦草稿。
  - `PairingView`：`reScan` 模式改为原生 `Form`（当前电脑信息与在线状态、相机扫码区/权限占位与 `去系统设置`、`手动输入连接信息` 展开 `电脑 IP`/`端口`/`配对 Token`/`保存并连接`、系统 toolbar 返回 `重新扫码配对`）；首次配对 `.initial` 保留与主页一致的复古皮肤（`GlassField` 仅用于此）。
  - 主页文案精简：删除空闲态显示屏右上 `轻整理 · 中文`（`AppModel.metaText` 仅预览/发送态显示 `模板 · N 字`）、删除空闲态 `按住下方按键说话 · 松手上滑取消`、删除最底部 `pttCaption`（`松手上滑取消 · 默认预览确认/直发模式` 等，PTT 区底部留 14pt 间距）；错误态删除与按钮重复的 `请重新扫描电脑端二维码`；按住说话时保留按压态按钮 `松开结束/松开取消` 与显示屏 `松手结束 · 上滑取消`（取消区 `松手不发送 · 上滑回可继续`）。
  - 用户可见文案变化：仅删除上述重复文案，无新增文案；`轻整理/原样`、`中文` 从空闲显示卡移除，设置页仍保留相应选项。
  - 构建：run `53177480361`（commit `72de137`），attempt 1/2 各排队 15 分钟因 macOS hosted runner 容量不足被取消，attempt 3 成功（job 07:40:48Z → 07:42:22Z）；IPA 2,598,717 字节、SHA-256 `4005D8E2860DDAE388CDFBDEEEE112D20A9F200D0344B6C8194DBC3A8A3FB324`，Info.plist 主 App 与 Share 扩展 `0.10.6/14`；主二进制含 `BonjourDiscovery` 与 `SoundFeedback`；已覆盖 `ios/Shunyu/build-out/Shunyu-unsigned.ipa`；实际外观与交互待真机确认。

## 构建与安装（无 Mac）

1. 修改 `ios/Shunyu/` 下源码或工程文件（`Shunyu/**`、`Shared/**`、`ShunyuShare/**`、`project.yml`）并 `git push` → GitHub Actions 自动运行 `iOS M1 · Build unsigned IPA`（workflow 文件名沿用 `ios-m1-build.yml`；`README.md`、`prepare_assets.py`、`build-out/**` 等不触发构建，也可在 Actions 页手动 `workflow_dispatch`）
2. 下载 artifact `Shunyu-unsigned-ipa`（或 `gh run download <RunID> -n Shunyu-unsigned-ipa -D ios\Shunyu\build-out`，下载前如已有同名 IPA 需先删除/换目录）
3. Windows 上用 Sideloadly（+ 免费 Apple ID）签名安装 `Shunyu-unsigned.ipa`；详见 `../无Mac构建IPA.md`
   - 安装时若 Sideloadly 报 `Mux error (-8)` / 找不到设备：解锁 iPhone、重新插拔数据线并点“信任”；仍不行则重启 `Apple Mobile Device Service`（管理员 PowerShell：`Restart-Service "Apple Mobile Device Service"`）
4. 免费签名约 7 天有效，到期用 Sideloadly 对同一 IPA 重签

## 与电脑端联调

1. 电脑启动托盘客户端：`cd pc; .\run_tray.ps1`（真实粘贴模式）
2. 右键托盘图标 → **配对新设备…** → 选与手机同一网络的 IP（默认推荐有线/Wi‑Fi）
3. 手机打开「瞬语」→ 允许相机/麦克风/本地网络权限 → 扫描二维码（或手动输入）→ 状态行显示“已连接 · DESKTOP-57JJIRK”
4. 电脑鼠标点目标输入框 → 手机按住 PTT 说话 → 松手 → 预览点“发送”或直发模式直接写入
5. 场景模板：电脑端 `rules.yaml` 的 `templates`（默认 待办 / 邮件 / 引用 / 需求整理 / 会议纪要；后两项 `engine: llm`，在线或本地模型整理）；模板列表由电脑端 `/api/health` 下发，手机设置页选择后生效
6. 词典/热词：托盘「词典与热词」里添加（如 `sidely → Sideloadly`）保存即可生效
7. 说“换行 / 新段落 / 删除上一句”使用语音口令（独立出现时生效）

## 说明

- M0/M1 实测记录见 `../../docs/M0-验证记录.md`、`../../docs/M1-验证记录.md`；M2 交付与验证见 `../../docs/M2-验证记录.md`
- App 端历史与电脑端历史互相独立；电脑端历史在托盘“记录”里
- 资源更新：修改 `design/assets` 后运行 `python ios/Shunyu/prepare_assets.py` 重新生成 `Assets.xcassets`
- 各版本验证记录见 `../../docs/`（M2、0.5.0、0.5.1、0.6.0、0.7.0、0.7.1、0.8.0、0.9.0、0.10.0、0.10.1 打磨）
- 当前未签名 IPA：0.10.6 build 14，位于 `ios/Shunyu/build-out/Shunyu-unsigned.ipa`（2,598,717 字节，SHA-256 `4005D8E2860DDAE388CDFBDEEEE112D20A9F200D0344B6C8194DBC3A8A3FB324`）；云端构建号见 `../../docs/0.10.1-打磨记录.md`
