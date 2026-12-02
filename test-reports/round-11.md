# 第十一轮：正确发布入口、生产覆盖更新与隐藏跨书

## 结论

2026-11-24 **22:10～22:33（UTC+8）**。**MR-019真实复测关闭；本轮指定的生产安装/覆盖更新链及TC-38通过，未发现新可复现应用缺陷，MR-020未分配。** 仍不满足全部测试判据：TC-26/50缺少真实外部前提，TC-47/48未开放，不计通过。

## 实际已测

| 范围 | 实际结果 |
| --- | --- |
| MR-019 / 内嵌生产入口 | dev已停，仅将正确历史基线、正确最终候选先后安装到 `<REL>/installed`。两套配置所指前端构建目录均不存在，未移回、未启动Vite、未点击index.html。两个实际Tauri/WebView2均正常显示应用书架/设置/Reader，而非目录索引；正常UI读取QA书架、目录、非空正文及打开隐蔽窗，Rust IPC链可用。 |
| 同0.2.0覆盖更新 / TC-18、19相关样本 | **基线生产UI**从18px/45%默认值实际建立C书第2目录项（SQL index1，“第60章 持续降维”）非零位置，隐蔽8/36、24px深色、透明65%。正常退出后覆盖最终包；最终首屏“继续上次阅读”与第2/73章保持，设置/Reader仍24px深色，续读和新建隐蔽窗均为原章8/36，当前段正文与基线相同、透明65%。SQLite书籍/进度及原启用书源保持。使用同一默认QA生产profile，未搬运debug localhost localStorage；**不是0.1跨版本升级验证**。 |
| 生产版本与非提升运行 | 基线、最终实际运行exe的ProductName均 `MoyuReader2QA`，ProductVersion/FileVersion均 `0.2.0`，实际进程TokenElevation均false；最终设置UI版本0.2.0。最终安装exe18332672字节。 |
| TC-38 隐藏跨书及新位置 | 仅原启用2源的一次正常F搜索取得50个单源结果，正常详情/开始阅读得到F真实目录2577项、非空正文39段。已有C隐蔽窗隐藏时读F，实际老板键重开**复用同一HWND**，显示F章首1/39，不残留C。再隐藏、主Reader真实滚动，重开正确显示F新位置9/39及对应可见正文；隐藏后返架读C，再重开仍为C原8/36和原正文，透明65%。 |
| 生产托盘 / TC-30、31相关样本 | 真实点击原生标题栏最小化，按自有callback HWND/UID确认托盘图标后实际左击，主窗恢复并显示正常书架；实际右击该图标、读取自有原生菜单并点击“退出”，应用正常退出。没有用直接callback、focus或主窗关闭代替托盘操作。 |

上述之外复用第七～十轮不受修改影响的已测分支，未重跑完整矩阵、阅读/旧格式/原生整批或npm/Cargo自动回归。

## 剩余前提与交接

- **TC-26：** 第十轮9个原样候选的有界尝试未建立两个独立可读同书站；本轮F仍单源，没有自然双站前提。因此真实预览/在架换源成功及自然目录失败保护链仍未测，不拿整数索引或自动测试代替跨站内容定位。
- **TC-50：** 本轮F真实正文正常加载，未自然出现正常目录中的正文HTTP失败/重试；第十轮详情失败不能代替。未重试原9源、伪造响应/延迟/404或调整网络安全设置。
- **TC-47/48：** 文件选择器导入、分类发现无开放入口，仍未测、不实现、不算通过。
- 接交主代理处理可信外部前提与未开放项；MR-019及本轮结果可直接复用，不能据此宣称54项全部通过。

## 版本、材料与停止状态

- 一次版本记录 `r11-runtime.json`：分支 `handoff/qa-20261124`，HEAD `f0b7be3c2050dadfb5c97c89616472c3036cb6e3`；4处既有未提交业务修复（BookDetailPage/client/commands/db）及主代理tests保持冻结。QA只维护报告和本机临时工具，不改业务/依赖/正式配置，不commit/push。
- `<REL>`＝`C:/Users/YF/AppData/Local/Temp/opencode/moyu-reader-complete-qa-20261124`。仅使用其稳定副本 `MoyuReader2QA_0.2.0_correct-entry-baseline-f0b7be3.exe`（4787780字节）和 `MoyuReader2QA_0.2.0_correct-entry-final-20261124.exe`（4796150字节）；NSIS `/S /D=<REL>/installed`，安装后正常启动exe，无CDP/WebView2环境覆盖，初装/覆盖均exit0。
- `<QA>`＝`C:/Users/YF/AppData/Local/Temp/opencode/qa-moyu-r07-20261124-1748`。主要结果：`r11-baseline-ui-result.json`、`r11-final-ui-result.json`、`r11-tc38-result.json`、`r11-tray-restore.json`、`r11-tray-quit.json`、`r11-*-token-version.json`；工具复用 `native*.ps1`、`run-installed.ps1`、`stop-installed.ps1`，本轮UI流程 `r11-production.ps1` / `r11-tc38.ps1`。
- 复用identifier `com.moyu.reader2.qa.r07202611241748`，数据库 `%APPDATA%/<identifier>/moyu_reader.db`；生产profile `%LOCALAPPDATA%/<identifier>/EBWebView`。保留C/F两本、10源（原2源启用）、正文缓存4/目录缓存2及生产24px深色/65%设置；完整库/profile/私有工具仅留本机。
- **22:32:50一次确认自有进程已停止，残留0、1420/9326监听0；22:32:52自有QA卸载exit0，安装目录/exe及HKCU QA卸载项消失，QA库/profile保留。** 见 `r11-final-stop.json` / `r11-uninstall.json`。交付后暂停业务操作，等待主代理。
