# 瞬语（Shunyu）

手机对讲机式语音输入器：iPhone 按住说话，Windows 电脑光标处自动出字。

- 手机端：原生 iOS App（SwiftUI）
- 电脑端：Windows 托盘客户端
- 识别与整理：Windows 本地（sherpa-onnx + SenseVoiceSmall + 规则整理）
- 连接方式：同一 Wi‑Fi 局域网，二维码配对
- 目标：先做体验版自用验证，不上架

## 文档

- [产品规划 v1.1](docs/产品规划-v1.md) — 产品定位、范围、功能、架构、协议、里程碑、风险
- [界面设计 v0.1](design/README.md) — 复古对讲机 × iOS 16 水晶风格初版
  - 总览稿：`design/mockup.html`（或 `design/screenshots/00-overview.png`）
  - 单屏截图：`design/screenshots/01-idle.png` … `05-settings.png`
  - 素材：`design/assets/`（背景、App 图标、PTT 键、12 个图标）
- [M0 技术验证记录](docs/M0-验证记录.md) — PC 端链路实测结果与遗留项
- [M1 MVP 体验版交付与验证记录](docs/M1-验证记录.md) — 托盘客户端、iOS 正式 App、真机实测数据与待补项
- [无 Mac 构建 iOS IPA](ios/无Mac构建IPA.md) — GitHub Actions（macOS runner）出未签名 IPA + Sideloadly 装真机

## 代码

- `pc/` — Windows 客户端（M1 体验版：托盘客户端 + HTTP 服务 + 本地识别/整理/粘贴）
  - 启动：`pc\run_tray.ps1`（托盘常驻）；配置/规则/历史/日志在 `%APPDATA%\shunyu`
  - `pc/README.md`：启动、托盘功能、配对二维码、rules.yaml、协议与自测
- `ios/Shunyu/` — iOS 正式 App「瞬语」（M1 体验版，SwiftUI，见 `ios/Shunyu/README.md`）
  - `.github/workflows/ios-m1-build.yml` — 无 Mac 构建：GitHub Actions macOS runner 编译未签名 IPA（artifact `Shunyu-unsigned-ipa`）
- `ios/ShunyuM0/` — iOS 最小验证工程（M0 留存，`ios/README.md`；`.github/workflows/ios-m0-build.yml`）
- `.gitignore` — 排除 `.venv`、模型、`pc/config.json`（含 token）、XcodeGen 生成物
- GitHub 私有仓库（origin）：<https://github.com/liuchen9398/shunyu>

## 状态

- 产品名已确认：**瞬语**（2026-12-31）
- 阶段 0（M0）技术验证：**完成** — PC 端链路与 iOS 真机（连上 PC → 按住录音 → 上传识别 → 预览 → 点击发送 → 电脑输入框出现文字）均实测通过，详见 [docs/M0-验证记录.md](docs/M0-验证记录.md)
- 阶段 1（M1）MVP 体验版：**完成并真机跑通** — PC 托盘客户端（配对二维码/设置/历史/日志/防火墙/开机自启/rules.yaml）+ iOS 正式对讲机 App（扫码/手动配对、预览/直发、上滑取消、触觉、设置、历史），真机实测预览/直发/长录音均通过，详见 [docs/M1-验证记录.md](docs/M1-验证记录.md)
- 下一步：**M2 体验打磨**（热词/词典管理、场景模板、剪贴板策略、粘贴失败诊断、安装包/一键脚本、日志导出等）与 M1 遗留项补测（扫码/上滑取消/错误场景/粘贴兼容性矩阵/7 天重签）
