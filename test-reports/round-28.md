# 第 28 轮：书源实时筛选（2026-12-02）

**环境阻塞，未完成桌面验收。** 17:07 首次启动，17:09 沿用同一隔离入口重试一次；两次 Vite 均报 `Port 1420 is already in use`，Tauri 的 `beforeDevCommand` 以状态码 1 退出。未找到现成的替代端口启动方式，未另改配置或继续重试。没有进入本轮隔离桌面窗口，不据此判定应用缺陷。

- **未测：** 管理页（TC-02 相关）与发现页分类书源树（TC-48 相关），按名称、分组、地址实时筛选及清空输入恢复列表；已有或新建书源名称的 emoji 显示。未访问外站、未启动打包、未改业务源码，也未对正式库或 QA 库执行数据操作。
- **版本：** `handoff/qa-20261124`，HEAD `019e3dbe828573c0710eaa8f1a6902552728b6f8`；未提交改动包含两页书源筛选、emoji 字体回退和相关回归测试（5 个文件）。
- **启动与数据入口：** `%LOCALAPPDATA%\Temp\opencode\qa-moyu-r07-20261124-1748\run-r17-dev.ps1`（`npm.cmd run tauri -- dev --config <QA目录>\tauri.r17.qa.json --no-watch`，原 `WebView2` profile、回环 CDP `127.0.0.1:9326`）。QA 库：`%APPDATA%\com.moyu.reader2.qa.r07202611241748\moyu_reader.db`。两次启动错误见 QA 目录下 `r28-dev.err.log`、`r28-retry.err.log`。
- **收尾：** 启动器 PID `37012`、`22148` 均已退出，本轮残留编译进程已清理；确认 `1420`、`9326` 均无监听。未操作其他进程。
