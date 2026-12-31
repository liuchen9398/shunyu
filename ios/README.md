# 瞬语 M0 · iOS 最小验证工程（ShunyuM0）

> 目标：在 **iPhone 真机** 上验证「按住录音 → 局域网 HTTP 上传 WAV → PC 识别并返回文本 → 点发送写入电脑光标」这条链路。
> 这是 M0 技术验证工程，界面是调试版（不是最终设计稿）。

## 文件

- `project.yml` — XcodeGen 工程描述（iOS 17+，自动生成 Info.plist）
- `ShunyuM0/ShunyuM0App.swift` — App 入口
- `ShunyuM0/ContentView.swift` — 单页验证界面 + 录音 + 上传 + commit
- `ShunyuM0/Info.plist` — 由 XcodeGen 生成（含麦克风、本地网络权限、ATS 本地网络例外）

## 构建路径

> **没有 Mac？** 见 [无Mac构建IPA.md](无Mac构建IPA.md)：GitHub Actions 的 macOS runner 自动编译出未签名 IPA，再在 Windows 上用 Sideloadly 免费签名装到 iPhone（不用装 Xcode）。

### 路径 A：有 Mac（Xcode 直接真机调试）

装好 Xcode（15+）与 [XcodeGen](https://github.com/yonaskolb/XcodeGen)：

```bash
brew install xcodegen
cd ios/ShunyuM0
xcodegen generate
open ShunyuM0.xcodeproj
```

在 Xcode 里：
1. 选中 `ShunyuM0` target → Signing & Capabilities → Team 选择你的 Apple ID（免费个人团队即可；Bundle Identifier 冲突就改 `com.shunyu.m0` 为唯一值）。
2. 连接 iPhone（iOS 17+），首次需要在 iPhone「设置 → 通用 → VPN与设备管理」信任开发者。
3. 运行到真机。

> 免费 Apple ID 签名 7 天有效；有 $99/年开发者账号建议用 TestFlight（90 天）。

## 使用步骤（与 PC 联调）

1. **同一 Wi‑Fi**：iPhone 与 Windows 电脑连接同一个 Wi‑Fi。
2. **启动 PC 客户端**（不要加 `--dry-run`，真实粘贴模式）：
   ```powershell
   cd "D:\Claude project\shunyu\pc"
   .\run_server.ps1
   ```
   控制台会打印：
   - 本机 IP（如 `192.168.1.201`）
   - 端口 `17890`
   - 配对 Token（32 位 hex；也写在 `pc\config.json` 的 `token`）
3. 首次启动如果 Windows 防火墙弹窗，请勾选允许「专用网络」。
4. iPhone 打开 App → 填 **电脑 IP / 端口 / Token** → 点 **测试连接** → 显示“已连接 · 你的电脑名”。
   - 首次连接会弹出「本地网络」权限，请点允许。
5. 电脑上鼠标点击目标输入框（记事本 / VSCode / 浏览器 / 微信…）。
6. iPhone 按住大圆按钮说话，松手上传；显示整理后的文字后，点 **发送到电脑** → 文字出现在电脑光标处。
7. 需要重新识别时点 **重说**。

## 验证要点（M0 验收）

- [x] iOS 本地网络权限已允许；`/api/health` 返回 200（iPhone `192.168.1.104` → PC `192.168.1.201:17890`）
- [x] 录音为 16kHz / 16bit / 单声道 WAV（PC 端校验通过）
- [x] 松手 → 显示识别文本（真机实测 HTTP 总耗时 101.8 ms / 140.8 ms）
- [x] 点“发送到电脑” → 目标输入框出现整理后的文本（`commit` 返回 `sent: true`，前台 OpenCode）
- [ ] 上滑取消 → 无上传、无粘贴
- [ ] 断开 Wi‑Fi / 错误 Token 时有中文错误提示

> 真机实测详情见 `../docs/M0-验证记录.md` 第 2.4 节；Sideloadly 安装踩坑见 `无Mac构建IPA.md`。

## 已知 M0 简化

- 连接信息手填（正式版改二维码配对）
- 只有单电脑、单页面、无历史
- 录音结束点在上滑取消（仅简单位移判断）
- iPad / 横屏未适配
