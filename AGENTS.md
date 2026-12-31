# 瞬语（Shunyu）项目约定

## UI 文案约束

- 适用：`ios/Shunyu/Shunyu/*.swift`、`pc-rust/src/ui.rs`，以及旧 `pc/` 界面。
- 解释说明写在回复/commit/代码注释里，不写进界面。
- 默认禁止：副标题、`.caption/.secondary` 或 `pal.muted` 的说明文字、“说明/提示”卡片、解释功能的 badge/tooltip、“(可选)/(示例)”式标签、装饰性标签和 emoji。
- 必须保留：`design/README.md` 规定的刻字与交互文案、状态反馈、错误提示、单行空状态。
- 新增用户可见文案前先列出并征求确认；复用已有组件与 token。
- 交付前自查：列出 diff 中所有新增用户可见文本，逐条判断是否可删。
