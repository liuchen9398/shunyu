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
- [无 Mac 构建 iOS IPA](ios/无Mac构建IPA.md) — GitHub Actions（macOS runner）出未签名 IPA + Sideloadly 装真机

## 代码

- `pc/` — Windows 客户端（M0 技术验证版，Python + FastAPI + sherpa-onnx + SenseVoiceSmall）
  - `pc/README.md`：启动与自测说明；入口 `pc\run_server.ps1`
- `ios/ShunyuM0/` — iOS 最小验证工程（SwiftUI，XcodeGen 构建，见 `ios/README.md`）
  - `.github/workflows/ios-m0-build.yml` — 无 Mac 方案：GitHub Actions 用 macOS runner 编译未签名 IPA
- `.gitignore` — 排除 `.venv`、模型、`pc/config.json`（含 token）、XcodeGen 生成物
- GitHub 私有仓库（origin）：<https://github.com/liuchen9398/shunyu>

## 状态

- 产品名已确认：**瞬语**（2026-12-31）
- 阶段 0（M0）技术验证：**完成** — PC 端链路与 iOS 真机（连上 PC → 按住录音 → 上传识别 → 预览 → 点击发送 → 电脑输入框出现文字）均实测通过，详见 [docs/M0-验证记录.md](docs/M0-验证记录.md)
- 下一步：进入 **M1（MVP 体验版）** — Windows 托盘客户端、二维码配对、完整对讲机 UI、设置/历史/日志/开机自启
