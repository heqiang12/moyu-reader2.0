# 摸鱼阅读 2.0

本分支 `handoff/qa-20261124` 为 **0.2.0 源码交接版**，使用 React、Tauri 2、Rust 和 SQLite。旧 Vanilla JS / TXT 实现在 `master` 保留，本分支不混用旧入口及配置。

早期源码交接完成四轮真实桌面测试与对应修复，MR-001～MR-015 均已关闭；后续接入状态以下方新报告为准，通过结论仅限实测范围。

- [完整交接说明、当前进度与后续工作](HANDOFF.md)
- [第四轮最终验收及未测边界](test-reports/round-04.md)
- [开发、构建与数据保护指引](AGENTS.md)

仓库不含原始书源、用户数据库、完整 WebView2 profile 或私有 QA 工具；异机复测须另行获得书源并建立隔离环境。普通浏览器不能验证 Rust IPC。

根目录旧 exe 不会自动同步最新源码改动，验证请重新构建或运行 `npm run tauri dev` / `npm run tauri build`。**当前桌面默认构建使用自研 Rust 引擎（`Cargo.toml` 默认特性为空，`tauri.conf.json` 不再追加 `legado-core`），不再打包 `src-tauri/legado/runtime/`**。需要 Legado 核心时使用 `npm.cmd run tauri -- build --config ./src-tauri/tauri.legado.json`，该配置会追加 `legado-core` 并打包 `legado/runtime/` 到资源目录 `legado/`，不依赖系统全局 Java。纯 Cargo 单测直接用 `cargo test --manifest-path src-tauri/Cargo.toml --lib`。当前引擎保留原界面与 Tauri IPC，不启动旧版 Spring/Vert.x Web 服务；r18 发现/分类已验证，r20 关闭安装路径缺陷（安装版未缓存正文、非零重启续读、双窗换源及退出/强杀清理通过），但不宣称全网所有书源均 100% 兼容。

Windows 安装包用根目录 `构建安装包.bat`（等价 `pwsh -File scripts/build-release.ps1`）一键构建：先校验 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json` 三处版本一致，再执行 `npm run tauri build`，最后把 release exe 同步为根目录 `摸鱼阅读2.0.exe`。产物在 `src-tauri/target/release/bundle/nsis/MoyuReader2_<版本>_x64-setup.exe`。安装包为 currentUser 模式，装到 `%LOCALAPPDATA%\MoyuReader2`、免 UAC，内嵌 WebView2 引导器；卸载会清理程序目录、快捷方式和注册表项，保留 `%APPDATA%\com.moyu.reader2` 用户数据。

- [Legado构建、能力与安全边界](src-tauri/legado/README.md)
- [接入验收与最新接续](test-reports/legado-adoption-stage1-20261125.md)
- [第二十轮安装版验收与内存观察](test-reports/round-20.md)
- [同输入完整输出性能对照](test-reports/legado-integrated-performance-20261125.md)：搜索快，大正文慢、内存增加，不宣称全面提速。

自研备份、正式数据及旧项目均保留；未提交/推送，随包许可材料不等于已获公开分发许可。
