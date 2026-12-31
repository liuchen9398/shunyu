# 瞬语（Shunyu）项目约定

## UI 文案约束

- 适用：`ios/Shunyu/Shunyu/*.swift`、`pc-rust/src/ui.rs`，以及旧 `pc/` 界面。
- 解释说明写在回复/commit/代码注释里，不写进界面。
- 默认禁止：副标题、`.caption/.secondary` 或 `pal.muted` 的说明文字、“说明/提示”卡片、解释功能的 badge/tooltip、“(可选)/(示例)”式标签、装饰性标签和 emoji。
- 必须保留：`design/README.md` 规定的刻字与交互文案、状态反馈、错误提示、单行空状态。
- 新增用户可见文案前先列出并征求确认；复用已有组件与 token。
- 交付前自查：列出 diff 中所有新增用户可见文本，逐条判断是否可删。

## 构建约定

- 不要每次修改都在本地编译或打包 PC 客户端：改完代码默认只做静态检查/审阅，不主动运行 `cargo build`、`cargo test` 或替换 `pc-rust\dist\Shunyu.exe`，除非用户明确要求测试、打包或验证构建。
- 需要测试/打包时优先用 GitHub Actions 云构建（仓库已公开，标准 runner 免费）：push 到 `pc-rust` 构建相关路径（`src/**`、`Cargo.toml`、`Cargo.lock`、`build.rs`、`VERSION`）或 workflow 文件时触发 `.github/workflows/pc-rust-build.yml`（`cargo test --release` + `cargo build --release`，artifact `Shunyu-windows-exe`）；本地只下载 `Shunyu-<VERSION>.exe`（约 29 MB），不产生 `target/`。iOS 同理走 `.github/workflows/ios-m1-build.yml`，artifact `Shunyu-unsigned-ipa`。
- 确需本地构建/测试时（用户明确要求）：测试用 `cargo test --release`（与发布共用 release 产物；`Cargo.toml` 已设 `[profile.dev] debug = 0` 减小 dev 体积），完成后复制 exe 到 `pc-rust\dist\Shunyu.exe` 并立刻执行 `cargo clean` 清掉 `target/`，删除临时截图/临时目录，避免占用磁盘空间与写入量。
- PC 版本号唯一来源是 `pc-rust/VERSION`（当前 `0.4.0-native`）：每次推送 `pc-rust/**` 改动前把补丁号 +1（`0.4.1-native`、`0.4.2-native`…，保留 `-native` 后缀）；`build.rs` 把它注入程序 `VERSION` 与 exe 版本资源（Windows 文件属性）。exe 名与 artifact 内文件名同步为 `Shunyu-<VERSION>.exe`。
- PC 云构建成功后，必须自己把 artifact 下载到 `pc-rust\dist\`：`gh run download <run-id> -n Shunyu-windows-exe -D <临时目录>`，再把 `Shunyu-<VERSION>.exe` 复制到 `pc-rust\dist\`（`gh run download` 不会覆盖已存在文件，先下载到临时目录或在删除旧文件后再下载）。需要更新运行版本时：结束 `Shunyu.exe` → 把带版本产物复制为 `dist\Shunyu.exe` → 启动并检查 `/api/health` 的 version。不要为放置产物而在本地重新编译。
