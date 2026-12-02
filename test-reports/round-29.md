# 第 29 轮：书卡 ⋮ 菜单桌面验收（2026-12-02）

**环境阻塞，未完成桌面验收。** 首次启动使用 `1420`，Vite 报端口已占用。按约定仅重试一次：通过 QA 临时配置将 `devUrl` 和 `beforeDevCommand` 一并切到 `1432`，Vite 成功启动；随后 Cargo 无法替换 `src-tauri/target/debug/moyu-reader-v2.exe`（OS error 5，拒绝访问）。同路径的既有进程 PID `29164` 在本轮前已启动，不属于本轮，未触碰。两次均未进入本轮桌面窗口，不据此判定应用缺陷。

- **未测：** 书卡 ⋮ 菜单贴近卡片浮层、不触发跳转；「设置分组」弹窗打开和取消；「从书架删除」确认弹窗和取消（TC-20 相关）；同一时刻只打开一个菜单、点击空白和 Escape 收起。没有访问外站，也未改动 QA 书籍、业务源码或正式配置。
- **版本：** `handoff/qa-20261124`，HEAD `019e3dbe828573c0710eaa8f1a6902552728b6f8`。工作区另有在途改动；本轮范围仅为 `BookCard.tsx` 与 `App.css` 的菜单部分。前端构建和 68 项自动测试由主代理完成，不计为本轮桌面实测。
- **数据与启动入口：** `%LOCALAPPDATA%\Temp\opencode\qa-moyu-r07-20261124-1748` 下的 `run-r17-dev.ps1`；重试用 `npm.cmd run tauri -- dev --config <QA目录>\tauri.r29.qa.json --no-watch`，沿用 `WebView2` profile、回环 CDP `127.0.0.1:9326` 和 `%APPDATA%\com.moyu.reader2.qa.r07202611241748\moyu_reader.db`。日志为同目录的 `r29-dev.err.log`、`r29-retry.out.log` 和 `r29-retry.err.log`。
- **收尾：** 启动器 PID `37332`、`27552` 均已退出，确认无本轮残留进程，`1420`、`1432`、`9326` 均无监听。未再启动。
