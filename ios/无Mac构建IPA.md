# 没有 Mac：GitHub Actions 构建未签名 IPA + Sideloadly 装到 iPhone

> 适用：手头只有 Windows，没有 Mac / Xcode。
> 思路：GitHub 的 macOS runner（自带 Xcode）编译出**未签名 IPA** → 下载到 Windows → 用 [Sideloadly](https://sideloadly.io/) 以你的免费 Apple ID 签名并安装到 iPhone。
> 本文配套 workflow：`.github/workflows/ios-m0-build.yml`。
> 仓库：<https://github.com/liuchen9398/shunyu>（私有）。

## 当前状态（2026-12-31）

- workflow 已跑通：Xcode 26.6（17F113）· XcodeGen 2.49.1 · `macos-latest`，run `52948142156` ✓
- **IPA 已下载到**：`ios\ShunyuM0\build-out\ShunyuM0-unsigned.ipa`（59,825 字节）
  - SHA-256：`a86f302568f2f4022645de98de3f63aea7d5d4beb02c2b0abbccbbf40e81bc42`
  - 未签名（无 `_CodeSignature`）· arm64 · Bundle ID `com.shunyu.m0` · MinimumOSVersion 17.0 · 仅 iPhone
  - 重新构建后 SHA-256 会变（zip 时间戳/编译差异），以当次 Actions 日志为准。
- **下一步**：按下面「第 2 步」用 Sideloadly 装到 iPhone。

## 限制与费用（先看）

- **未签名 IPA 不能直接装**，必须经过 Sideloadly / AltStore 等工具用 Apple ID 重签。
- 免费 Apple ID 签名 **7 天有效**，到期需重签；同一 Apple ID 同时最多签 3 个 App。
- GitHub **私有仓库**用 macOS runner：每次运行按 **10 倍**扣分钟数（Free 账户每月 2000 分钟；一次构建约 4–6 分钟 → 约 40–60 分钟额度，够跑 30 次左右）。**公开仓库**免费不限。本仓库是私有的，够用，别频繁重跑。
- 构建只编译 `ios/ShunyuM0/`，不需要也不会上传 `pc/models`（239 MB 模型）和 `.venv`（已由 `.gitignore` 排除）。
- 需要：iPhone（iOS 17+）、Windows 电脑装 iTunes/Apple 设备驱动、GitHub 账号、Apple ID。

## 第 1 步：拿到 IPA

仓库已建好并推送（<https://github.com/liuchen9398/shunyu>，私有），workflow 已配置好。以后每次修改 `ios/ShunyuM0/` 并推送，会自动构建一次；只改文档不会触发。

### 方式 A：GitHub 网页下载

1. 打开 <https://github.com/liuchen9398/shunyu> → 顶部 **Actions** → 左侧 **iOS M0 · Build unsigned IPA** → 点最新一次运行（绿色 ✓）。
2. 页面底部 **Artifacts** → 点 **ShunyuM0-unsigned-ipa** 下载 zip。
3. 解压得到 `ShunyuM0-unsigned.ipa`。

> 构建失败时点进那次运行，展开红色步骤看日志；把报错贴给开发修复后重新推送即可。

### 方式 B：本机命令行（gh 已登录）

```powershell
cd "D:\Claude project\shunyu"

# 查看最近运行，记下第一列的 Run ID
gh run list --workflow ios-m0-build.yml --limit 5

# 实时等待某次运行结束（把 <RunID> 换成实际数字）
gh run watch <RunID> --exit-status --interval 5

# 下载指定运行的 artifact 到 ios\ShunyuM0\build-out\
gh run download <RunID> -n ShunyuM0-unsigned-ipa -D ios\ShunyuM0\build-out
# 得到：ios\ShunyuM0\build-out\ShunyuM0-unsigned.ipa

# 手动触发一次（也可以直接 git push）
gh workflow run ios-m0-build.yml
```

改代码后重新构建：

```powershell
git add -A
git commit -m "描述改动"
git push
```

## 第 2 步：在 Windows 上用 Sideloadly 安装

### 2.1 准备依赖

- 安装 **iTunes（Apple 官网独立版）** 和 **iCloud**（Apple 官网版）——Sideloadly 需要其中的苹果驱动；用 Microsoft Store 的 “Apple 设备 / Apple Devices” 也可以，若 Sideloadly 提示找不到设备或报 Anisette 错误，改装官网 iTunes 版。
- 下载安装 **Sideloadly**：<https://sideloadly.io/>
- 数据线连接 iPhone 和电脑；iPhone 解锁后点 **信任此电脑**，输入锁屏密码。

### 2.2 侧载

1. 打开 Sideloadly，把 `ShunyuM0-unsigned.ipa` 拖进 “IPA” 框（或点选择文件）。
2. **Apple ID** 填你的 Apple ID 邮箱。
3. 点 **Start**，输入 Apple ID 密码；如果账号开了双重认证，按提示输入验证码（或使用 App 专用密码）。
   - 介意用主 Apple ID 的话，可以专门注册一个小号来签名。
4. 等待 Sideloadly 显示 **Done**。
5. （iOS 16+ 首次）在 iPhone「设置 → 隐私与安全性 → 开发者模式」打开 **开发者模式**，按提示重启并确认。
   - 如果设置里暂时没有“开发者模式”这一项：先完成一次 Sideloadly 安装（它通常会自动触发并弹提示），再回设置里找。
6. 信任证书：「设置 → 通用 → VPN与设备管理 → 开发者 App（Apple Development: 你的邮箱）→ 信任」。
7. 回到桌面打开 **瞬语 M0**。

### 2.3 7 天到期 / 重签

- 免费签名 7 天过期后 App 会打不开，**Sideloadly 对同一个 IPA 再点一次 Start 即可**（IPA 本身不过期，不需要重新跑 GitHub Actions）。
- Sideloadly 的 **Auto-refresh / 自动续签** 需要电脑保持开机，并且 iPhone 用 USB 连着或与电脑在同一 Wi‑Fi（具体选项见 Sideloadly 界面）。

## 第 3 步：和 PC 联调

按 `ios/README.md` 的「使用步骤（与 PC 联调）」：

1. iPhone 和 Windows 电脑连接同一 Wi‑Fi。
2. Windows 上启动 PC 端（真实粘贴模式）：`cd "D:\Claude project\shunyu\pc"; .\run_server.ps1`，记下控制台打印的 **电脑 IP / 端口 17890 / 配对 Token**。
3. 首次启动若 Windows 防火墙弹窗，勾选允许「专用网络」。
4. iPhone 打开瞬语 M0 → 填 IP / 端口 / Token → **测试连接**（首次会弹「本地网络」权限，点允许）。
5. 电脑上把光标放进目标输入框（记事本 / VSCode / 浏览器 / 微信…），iPhone 按住大圆按钮说话，松手上传，显示文本后点 **发送到电脑**。

## 常见问题

| 现象 | 处理 |
|---|---|
| Actions 里 xcodebuild 报签名错误 | workflow 已加 `CODE_SIGNING_ALLOWED=NO`；如果仍报，检查是否是改坏了 workflow 或 `project.yml`。 |
| Sideloadly 报 Bundle ID 冲突 / 无法注册 | 改 `ios/ShunyuM0/project.yml` 的 `PRODUCT_BUNDLE_IDENTIFIER`（如 `com.liuchen9398.shunyu`），推送 → 等新 IPA → 重新侧载。 |
| Sideloadly 报 Anisette / 登录失败 | 确认装的是 Apple 官网版 iTunes + iCloud；更新 Sideloadly；开双重认证的账号用 App 专用密码。 |
| 装完点图标提示“未受信任的开发者” | 设置 → 通用 → VPN与设备管理 → 信任对应证书。 |
| 点图标提示“需要开发者模式” | 设置 → 隐私与安全性 → 开发者模式 → 打开并重启。 |
| App 打开闪退或白屏 | 确认 iPhone 系统 ≥ iOS 17；重装一次；把 Sideloadly 的日志和现象记下来。 |
| 测试连接失败 / 超时 | 确认手机和电脑同一 Wi‑Fi（不是访客网络/AP 隔离）；电脑防火墙允许 Python 入站；IP/端口/Token 与 PC 控制台一致。 |
| 免费签名到期 | 7 天，重新在 Sideloadly 点 Start 重签同一 IPA。 |
