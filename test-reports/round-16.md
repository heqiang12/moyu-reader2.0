# 第十六轮：两P2修复与已有隐蔽窗换源复测

## 结论

2026-11-25（UTC+8），18:34完成业务测试。**R15-P2-01、R15-P2-02关闭；本轮指定TC-26已有隐蔽窗迁移链通过，未发现新问题。** 全程使用当前源码编译的真实Tauri/WebView2、原生鼠标/键盘及无CDP dev，业务仍为**自研生产Crawler**，不是Legado接入验收。

## 实际已测

| 范围 | 实际结果 |
| --- | --- |
| R15-P2-01 | 打开两源弹窗后原生Tab连续3次，焦点回到关闭按钮；从首项Shift+Tab到末尾全本选项，再Tab回首项。随后Escape关闭并恢复换源按钮焦点。未再出现BODY焦点逃逸。 |
| R15-P2-02 | 自然搜索准确《三体》/刘慈欣取得2源，默认打开未入架落霞预览；原生Shift+Tab＋Enter选择已在架全本。实际恢复“已在书架／继续阅读（第3章）”。**点击继续阅读后仍是原全本第三章、原可见正文；老板键重开原隐蔽窗仍为12/71及同一段文本**，没有覆盖非零位置。 |
| TC-26已有窗迁移链 | 切源前全本第3/36章“3 红岸之一”，已建立隐蔽窗**HWND985934、12/71**并实际隐藏；随后主窗保持同章非零位置，正常搜索/选择恢复在架全本详情，再实际切落霞。读取新源第3/143章“3.红岸之一”→返架“继续上次阅读”→原生`Ctrl+Alt+M`重开**同一旧HWND985934**。实际为落霞**11/70**，当前正文与新源主窗相同，仍是叶文洁乘飞机的同章内容；只读DB确认唯一准确《三体》的源、第三章标题与143章目录正确。跨源分段数不同，不要求相同段号或像素。 |

最小本机记录：`<QA>/r16-05-keyboard-fix.json`、`r16-06-restored-shelf-target.json`、`r16-08-continued-stealth-position.json`、`r16-16-chain-result.json`。通过项未批量截图。

## 阻塞、未测与边界

无本轮应用缺陷、第三方故障或业务环境阻塞。UIA未提供Reader滚动百分比，本轮以实际可见正文及隐蔽段位复核非零续读，不伪造数值。仅复测两修复及全本→落霞方向的指定TC-26链；未注入数据库故障、未扩展失败保护/TC-50、全矩阵或外站遍历。**未测安装包、默认生产QA profile、完整新引擎和新JVM生命周期**；主代理自动检查不冒称本轮真实UI测试。

## 版本、接续与停止状态

- 分支`handoff/qa-20261124`，HEAD `f0b7be3c2050dadfb5c97c89616472c3036cb6e3`；既有未提交兼容修复加本轮BookDetailPage两P2修复，主代理并行修改Legado暂存区/examples/阶段文档。版本与改动一次记录于`r16-runtime.json`；QA只改本报告和必要临时工具，未改业务源码、依赖或正式配置。
- `<QA>`＝`C:/Users/YF/AppData/Local/Temp/opencode/qa-moyu-r07-20261124-1748`。复用`run-native.ps1`→`npm.cmd run tauri -- dev --config <QA>/tauri.standard.qa.json --no-watch`，实际源码编译`src-tauri/target/debug/moyu-reader-v2.exe`。沿用`native*.ps1`、只读`db.mjs`，本轮临时入口`r16-native.ps1`/`r16-keys.ps1`。启动前主代理Cargo检查已结束，未同时构建。
- identifier `com.moyu.reader2.qa.r07202611241748`；profile `<QA>/WebView2/EBWebView`，DB `C:/Users/YF/AppData/Roaming/<identifier>/moyu_reader.db`。保留4本/14源，准确《三体》现在是落霞第3/143章、dev非零位置；未搬运默认生产QA profile。未碰正式库、原232源、旧exe/installed或未知进程；完整库/profile/私有工具留本机。
- **18:34:51已一次停止并确认自有应用PID30996、launcher32952及后代：残留0、QA profile进程0、1420/9326监听0，launcher结束exit0。** 见`r16-stop.json`、`r16-final-state.json`及dev日志。交付后暂停业务操作，等待主代理下一轮通知。
