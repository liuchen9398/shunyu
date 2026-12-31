# 瞬语 iOS App（M1 正式版，`ios/Shunyu/`）

> 对讲机式语音输入器的 iPhone 端：按住说话 → 松开得到整理好的文字 → 预览确认或直发 → 文字出现在 Windows 当前输入框。
> 界面按 `design/` 的复古对讲机 × 水晶风格设计稿实现。

## 基本信息

| 项目 | 值 |
|---|---|
| 显示名 | 瞬语 |
| Bundle ID | `com.shunyu.voiceinput` |
| 版本 | 0.2.0（体验版） |
| 最低系统 | iOS 17.0（仅 iPhone / 竖屏） |
| 构建 | XcodeGen + `xcodebuild`（无 Mac：GitHub Actions `ios-m1-build.yml`） |
| 产物 | Artifact `Shunyu-unsigned-ipa` → `Shunyu-unsigned.ipa`（未签名，Sideloadly 免费签名安装） |

## 目录

```
ios/Shunyu/
├─ project.yml              XcodeGen 工程定义（Info.plist 权限/ATS/版本）
├─ prepare_assets.py        从 design/assets 生成 Assets.xcassets（图标/背景/PTT 图）
├─ README.md
└─ Shunyu/
   ├─ ShunyuApp.swift       入口（在 RootView.swift 内）
   ├─ RootView.swift        根视图、背景、Toast、GlassCard、Chip/Pill
   ├─ AppModel.swift        状态机（idle/recording/processing/preview/sent/error）、录音、网络、设置、历史
   ├─ APIClient.swift       URLSession 客户端（health / utterance / commit / cancel）
   ├─ Models.swift          PairConfig、PairURI、HistoryItem、接口模型、错误类型
   ├─ Theme.swift           调色板（Palette）与字体扩展
   ├─ HomeView.swift        对讲机主界面（顶栏/格栅/状态行/显示屏/操作区/PTT 区/电平条）
   ├─ PTTButtonView.swift   PTT 主键（素材图 + 按下态换文案 + 手势）
   ├─ PairingView.swift     扫码配对页 + 手动输入回退 + GlassField
   ├─ QRScannerView.swift   AVFoundation 二维码扫描（UIViewControllerRepresentable）
   ├─ SettingsView.swift    设置页
   ├─ HistoryView.swift     历史记录页
   └─ Assets.xcassets/      AppIcon / bg-metal / ptt-idle / ptt-pressed
```

## 功能（对应规划 FR-IOS-01…15）

- **扫码配对**：相机扫电脑端“配对新设备…”二维码（`shunyu://pair?host=…&port=…&token=…&name=…`），解析后保存；也可展开“手动输入连接信息”填 IP/端口/Token
- **连接状态**：启动/回前台 ping `/api/health`；未连接时每 12 秒自动重试；状态行可点重试
- **按住说话**：PTT 按住开始（16kHz/16bit/单声道 WAV），松手上传；最长 60 秒自动停止；过短（<0.35 秒）提示
- **上滑取消**：按住后上滑超过 70pt 进入取消区（触觉 + 文案/电平变化），松手不发送
- **录音反馈**：TX 红灯、REC、计时、12 根电平条；开始/取消区/成功/失败触觉（可关）
- **预览确认（默认）**：显示整理结果（可长按选择复制）→【重说】【发送】；发送 = `POST /api/commit`
- **直发**：首页分段切到“直发”，松手后直接写入电脑（`auto_send=1`）；结果仍显示在屏幕
- **整理强度**：轻整理 / 原样直发（`mode=light|raw`）
- **错误处理**：未连接、超时、401 配对失效、503 已暂停、409 忙、422 未识别到语音等中文提示；可重试/重说或重新扫码
- **历史**：最近 20 条（文本/时间/是否已发送），点击复制，可清空，可在历史页关闭保留
- **设置**：设备卡片、重新扫码、移除配对、发送模式、整理强度、语音口令说明、保持屏幕常亮、声音与触觉、保留历史记录、版本/型号
- **常亮与中断**：默认前台保持常亮；来电/音频中断或切后台自动取消录音并提示；录音/处理中同样防息屏

## 构建与安装（无 Mac）

1. 修改 `ios/Shunyu/**` 并 `git push` → GitHub Actions 自动运行 `iOS M1 · Build unsigned IPA`（或网页 Actions → Run workflow）
2. 下载 artifact `Shunyu-unsigned-ipa`（或 `gh run download <RunID> -n Shunyu-unsigned-ipa -D ios\Shunyu\build-out`）
3. Windows 上用 Sideloadly（+ 免费 Apple ID）签名安装 `Shunyu-unsigned.ipa`；详见 `../无Mac构建IPA.md`
   - 安装时若 Sideloadly 报 `Mux error (-8)` / 找不到设备：解锁 iPhone、重新插拔数据线并点“信任”；仍不行则重启 `Apple Mobile Device Service`（管理员 PowerShell：`Restart-Service "Apple Mobile Device Service"`）
4. 免费签名约 7 天有效，到期用 Sideloadly 对同一 IPA 重签

## 与电脑端联调

1. 电脑启动托盘客户端：`cd pc; .\run_tray.ps1`（真实粘贴模式）
2. 右键托盘图标（可能在任务栏 `^` 溢出面板）→ **配对新设备…** → 选与手机同一网络的 IP（默认推荐有线/Wi‑Fi）
3. 手机打开「瞬语」→ 允许相机/麦克风/本地网络权限 → 扫描二维码（或手动输入）→ 状态行显示“已连接 · DESKTOP-57JJIRK”
4. 电脑鼠标点目标输入框 → 手机按住 PTT 说话 → 松手 → 预览点“发送”或直发模式直接写入

## 说明

- 真机实测记录、已知问题与未逐项确认的验收项见 `../../docs/M1-验证记录.md`
- App 端历史与电脑端历史互相独立；电脑端历史在托盘“最近历史”里
- 资源更新：修改 `design/assets` 后运行 `python ios/Shunyu/prepare_assets.py` 重新生成 `Assets.xcassets`
