# 瞬语 · 界面设计 v0.1

> 主题：**复古对讲机 × iOS 16 水晶风格（初版）**
> 画布：390 × 844（@2x 输出 780 × 1688）
> 日期：2026-12-31

## 先看这里

| 文件 | 说明 |
|---|---|
| `mockup.html` | **总览设计稿**（5 屏 + 色彩/字体/素材/设计规则），浏览器直接打开 |
| `screenshots/00-overview.png` | 总览图（1780 × 2039） |
| `screenshots/01-idle.png` | 待机 · 已连接（READY / 默认预览确认模式） |
| `screenshots/02-recording.png` | 按住说话（TX 红灯、电平条、PTT 按下变琥珀色） |
| `screenshots/03-preview.png` | 预览确认（默认）：松手后展示整理结果 → 重说 / 发送 |
| `screenshots/04-sent.png` | 已发送（SENT 绿灯 + 勾选） |
| `screenshots/05-settings.png` | 设置（iOS 16 分组玻璃卡片 + 复古刻字） |

> 所有屏均为真实 HTML/CSS 渲染后截图，不是 AI 生图，可直接作为 SwiftUI 实现基准。

## 设计概念

**复古在“结构与材质”，水晶在“卡片与按键表层”。**

- **机身语言**：80/90 年代手持对讲机 —— 扬声器金属格栅、黄铜铭牌与包边、四角一字螺钉、型号刻字 `SY-01`、`TX` 发射指示灯、`CH 01` 频道标、`PTT` 大键。
- **水晶质感**：磨砂玻璃显示屏、顶部弧形高光、内阴影、22–28px 圆角、半透明叠在拉丝金属背景上。
- **克制配色**：炭黑/松墨绿为底，象牙白为字与水晶键，黄铜为刻字和包边，琥珀为唯一强调色；红/绿只用于状态。
- **中英分工**：界面文案中文；英文只作为工业刻字点缀（`SHUNYU`、`SY-01`、`PTT`、`READY`、`PREVIEW`、`SENT`、`TX`、`CH 01`）。

### 刻意避开（去 AI 味清单）

- 不用蓝紫渐变、霓虹光晕、星光/粒子、emoji 图标、聊天气泡、机器人形象。
- 玻璃效果只出现在显示屏与按键，不做全屏“玻璃拟态大色块模板”。
- 不使用发光文字；所有光源只来自 LED（TX/REC/状态绿）与琥珀强调色。
- 字体用系统中文 + 工业刻字 Bahnschrift，不用装饰字体或渐变字。

## 色彩 Token

| Token | Hex | 用途 |
|---|---|---|
| Carbon 炭黑 | `#0f1512` | 最底层、背景暗角 |
| Pine 松墨绿 | `#1d2922` → `#151e19` | 拉丝金属底、机身背景 |
| Ivory 象牙白 | `#f0e8d4` | 主文字、水晶 PTT 键、选中分段 |
| Brass 黄铜 | `#c69a5d`（高光 `#f1d5a2`） | 铭牌、刻字、PTT 包边、分段点 |
| Amber 琥珀 | `#ff9b3d`（亮 `#ffc073`） | 唯一强调色：按下态、发送按钮、LED |
| TX Red 发射红 | `#ff5d50` | 录音中 TX / REC / 计时 |
| Signal Green 信号绿 | `#63d59a` | 连接在线、已发送 / 已上屏 |
| Ink 深棕墨 | `#2c2113` | 水晶/琥珀键上的文字 |

玻璃卡片：`rgba(250,243,226,.16 → .055 → rgba(5,8,6,.20))` + 1px 高光边 + 内阴影。

## 字体

| 用途 | 字体 | 规格 |
|---|---|---|
| 中文标题（瞬语） | PingFang SC / 微软雅黑 UI | 19px / 700 / 字距 4px |
| 显示屏大字（待命中） | 同上 | 31px / 700 / 字距 7px |
| 预览正文 | 同上 | 20px / 600 / 行高 1.58 / 字距 .5px |
| 工业刻字 | Bahnschrift / DIN Alternate（Win）· 落地 iOS 可换 SF Condensed / DIN Alternate | 9–10px / 字距 2–3px / 大写 |
| 数字（时间/计时） | 同上等宽 | 12–15px / 字距 1px |

> 交付 iOS 时：中文用系统 `PingFang SC`，刻字可用 `Bahnschrift` 的替代品 `DIN Alternate Bold` / `SF Compact`；数字 `SF Mono`。

## 布局（390 × 844）

```
0    – 47     iOS 状态栏（9:41 + 信号/WiFi/电池）
47   – 97     顶栏：螺钉 + 瞬语 SHUNYU SY-01 ………… 设置圆钮（40）
103  – 255    扬声器格栅（152 高，左右 24 边距，圆角 28）
              内嵌 TX 灯、SHUNYU 黄铜铭牌
269  – 291    状态条：● 已连接 · DESKTOP-7K2 …… CH 01  00:00
305  – 475    显示屏玻璃卡片（170 高，圆角 28）
489  – 549    操作区（60 高）：待机=分段控件 236×46；预览=重说 128 + 发送；
              录音/已发送=隐藏（保留占位）
~589 – 792    PTT 区：记录圆钮 54 ｜ PTT 184 ｜ 设置圆钮 54
              PTT 下方说明文字
824  – 829    Home Indicator（134 × 5）
```

## 组件与状态

### PTT 主键（184 px）

- **外圈**：黄铜圆锥渐变（`conic-gradient`）+ 细腻放射拉丝 + 双层金属边。
- **内芯**：象牙白水晶玻璃：左上强高光、底部反光弧、内阴影；中心深棕墨文字“按住说话 / PTT”。
- **按下态**（录音中）：整体下压 3px、缩小 2%，内芯转为琥珀色（`#ffd28a → #db8b35`），文案改为“松开结束 / RELEASE”，外圈边缘微亮。
- **预览/已发送**：保持常态；下方说明文字分别为“按住重新说话 / 已输入到当前光标”。

### 显示屏（玻璃卡片）

- 结构：顶部状态（READY / PREVIEW / REC / SENT）+ 右侧元信息 + 主体；
- 待机：`待命中` 大字 + 操作提示；
- 录音：红色 REC + “正在聆听…” + 12 根琥珀电平条 + “松手结束 · 上滑取消”；
- 预览：`轻整理 · 16 字` + 整理后正文；操作区出现【重说】【发送】；
- 已发送：绿色勾 + “已发送到电脑” + 文本回显。

### 分段控件（发送模式）

- 236 × 46 玻璃凹槽；选中项为象牙白凸起片 + 琥珀圆点；
- `预览确认`（默认选中）｜`直发`。

### 设置页

- iOS 16 分组圆角卡片（22px）叠在金属背景上；分组标签为黄铜小字大写 + 细线；
- 设备卡片（电脑图标、DESKTOP-7K2、IP:端口、在线绿点）；
- 行高 44，行间 1px 低对比分隔线；开关为琥珀色水晶拨钮；
- 底部脚注：`局域网离线识别 · 音频不出本机网络 / SHUNYU · 2026`。

## 素材清单

| 文件 | 尺寸 | 说明 |
|---|---|---|
| `assets/bg-metal.svg` / `bg-metal@2x.png` | 390×844 / 780×1688 | 松墨绿拉丝金属背景（噪点 + 顶部暖光 + 暗角） |
| `assets/app-icon.svg` / `app-icon.png` | 1024×1024 | App 图标：象牙面板 + 黄铜圈扬声器格栅 + PTT 琥珀键 + 四角螺钉 + 指示灯；iOS 自动切圆角 |
| `assets/ptt-idle.png` | 520×520 RGBA 透明 | PTT 键常态（透明底，可直接用） |
| `assets/ptt-pressed.png` | 520×520 RGBA 透明 | PTT 键按下态（琥珀） |
| `assets/icons/*.svg` | 24×24 | 12 个线性图标：tune / history / retry / send / scan / chevron / back / check / close / monitor / mic / wave（象牙白描边 `#EFE7D4`，可改 `currentColor`） |
| `screens/01~05*.html` + `style.css` | | 各状态 HTML 源（390×844） |
| `mockup.html` | | 总览设计稿 |
| `build-screens.mjs` | | 生成脚本：CSS/HTML/素材 SVG 一处维护（`node build-screens.mjs`） |
| `_export-ptt-idle.html` / `_export-ptt-pressed.html` | | 导出透明 PNG 用的临时页（可保留复用） |

### 重新出图（Windows + Chrome）

```powershell
cd "D:\Claude project\shunyu\design"
node build-screens.mjs
# 单屏（@2x）
& "C:\Program Files\Google\Chrome\Application\chrome.exe" --headless=new --disable-gpu --hide-scrollbars `
  --force-device-scale-factor=2 --window-size=390,844 --user-data-dir="$env:TEMP\chrome-shot-profile" `
  --screenshot="D:\Claude project\shunyu\design\screenshots\01-idle.png" `
  "file:///D:/Claude%20project/shunyu/design/screens/01-idle.html"
```

## 与产品规划的对应

- 默认模式“预览确认”：见 `03-preview.png`（松手 → 整理结果 → 重说/发送）；
- “直发”模式：待机页分段控件切到右侧（交互实现时切换为琥珀选中）；直发完成后复用 `04-sent.png` 状态；
- 对讲机主界面 → `01/02/03/04`；设置页 → `05`；
- 后续主题只替换 `style.css` 的 token 与材质层，不改布局。

## 后续主题方向（备选）

1. **军绿卡其（野战电台）**：橄榄绿机身 + 卡其键 + 黑黄警示刻字，哑光质感。
2. **旧米白 + 木纹（家用 CB 机）**：暖白烤漆 + 胡桃木侧板 + 镀铬旋钮。
3. **铜黑（发烧对讲）**：深黑拉丝 + 铜色格栅 + 橙红 LED。

## 待你确认

1. 水晶感目前偏克制（玻璃只在显示屏和 PTT）——要不要更“亮/更透”一些？
2. PTT 键的象牙白水晶 vs 琥珀按下态，是否符合预期？
3. `SY-01`、`CH 01`、`SHUNYU` 这类工业刻字是否保留？频段/型号文字要换吗？
4. 配色偏松墨绿是否 OK，还是想换军绿/米白木纹等主题再比较？
