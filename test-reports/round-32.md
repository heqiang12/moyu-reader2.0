# round-32 关闭主窗口：询问 / 记忆（托盘 vs 退出）

## 结论

通过。真实 WM_CLOSE 路径下，「每次询问」弹窗、托盘隐藏、直接退出、两种记忆及改回均符合预期；未发现应用缺陷。收尾后无 moyu 进程，1420/9222 无监听。

## 版本与启动

- 仓库 `D:\mywork\moyu-reader2.0`，分支 `feat/engine`，HEAD `1612514`。
- 未提交改动：`src-tauri/src/lib.rs`、`src-tauri/src/commands.rs`、`src/App.tsx`、`src/App.css`、`src/api/client.ts`、`src/lib/storage.ts`、`src/pages/SettingsPage.tsx`，新增 `src/components/CloseGuard.tsx`（与本轮功能一致）。
- 启动：`npm run tauri dev`，并设 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` 供读取 DOM/截图。真实关闭路径一律对主窗口句柄发 WM_CLOSE。

## 实测结果

| 步骤 | 操作 | 结果 |
|---|---|---|
| 1 默认询问 | localStorage 无 `moyu:closeAction`；WM_CLOSE | 弹窗「关闭主窗口」出现（含记住复选框、直接退出/最小化到托盘），进程存活。**通过** |
| 2 托盘选择 | 弹窗点「最小化到托盘」 | 弹窗关闭，主窗口 `IsWindowVisible=False`，进程存活。**通过** |
| 3 单实例恢复 | 再运行 `src-tauri\target\debug\moyu-reader-v2.exe` | 主窗口重新可见（IsWindowVisible=True），未产生新进程。**通过** |
| 4 记忆=直接退出 | 设置页「关闭主窗口时」→「直接退出」，WM_CLOSE | 无弹窗，进程退出，无残留。**通过** |
| 5 记忆=托盘 | 重启后设置→「最小化到托盘」，WM_CLOSE | 无弹窗，主窗口隐藏，进程存活。**通过** |
| 6 记忆改回询问 | 单实例恢复，设置→「每次询问」，WM_CLOSE | 弹窗重新出现，进程存活。**通过** |
| 7 记住复选框 | 弹窗勾选「记住我的选择」→「最小化到托盘」 | 存储变为 `"tray"`，窗口隐藏，进程存活。**通过** |
| 8 收尾 | 恢复后设回「每次询问」，WM_CLOSE→弹窗「直接退出」 | 进程退出；1420/9222 无监听，无 vite/tauri node 残留。**通过** |

- 记忆持久化跨重启有效（`localStorage["moyu:closeAction"]`，最终恢复为 `"ask"`）。
- 隐藏后 WebView2 的 `document.visibilityState` 仍为 `visible`，窗口隐藏以 Win32 `IsWindowVisible` 判定，非缺陷。

## 问题 / 限制

- **taskkill 的 WM_CLOSE 投递不稳定**：首次 `taskkill /PID`（不带 /F）成功触发弹窗，后续几次未送达主窗口（探针监听未收到事件）。按任务允许的回退方式，改用 `Add-Type` P/Invoke `PostMessage(hwnd, 0x0010, 0, 0)` 对可见的 `Tauri Window` 句柄发送 WM_CLOSE 完成其余测试。属环境/工具层限制，不计应用缺陷。
- 诊断时曾直接 invoke `resolve_main_close` 区分「命令失败」与「事件未送达」，确认命令与前端逻辑正常；所有通过结论均基于真实 WM_CLOSE，不以直接 invoke 为依据。
- 未单独测试托盘图标点击恢复（用单实例 exe 恢复，任务二选一）与托盘菜单「退出」（用弹窗直接退出收尾，任务允许）。

## 证据与工具

- 弹窗截图：`test-reports/evidence/round-32/01-close-dialog-ask.png`
- 改回询问后弹窗：`test-reports/evidence/round-32/02-dialog-ask-again.png`
- 临时工具（本机 temp，非仓库）：`C:\Users\YF\AppData\Local\Temp\opencode\qa-round32\cdp.mjs`、`send-close.ps1`
- 自有进程已全部停止：无 `moyu-reader-v2.exe`，1420/9222 无监听。
