# 第十五轮：旧引擎弹窗与换源接续

## 结论

2026-11-25（UTC+8），实际UI测试约 **18:17～18:24**。使用当前源码编译的真实Tauri/WebView2，业务仍为**原生产Crawler，Legado尚未切换**。**R13-P2的弹窗布局修复通过；发现2个P2问题。TC-26主窗换源、返架续读及同profile无CDP重启后的隐蔽窗隐藏/重开通过，但切源前已有隐蔽窗的完整迁移链仍未验收，TC-26不整体关闭。**

## 实际已测

| 相关范围 | 实际结果 |
| --- | --- |
| R13-P2 / r14弹窗 | 准确《三体》/刘慈欣自然搜索49条、目标2源；36项目录详情点击换源立即显示居中弹窗，无需滚到目录底部。原生关闭按钮、遮罩点击及初始焦点内Escape均关闭并恢复换源按钮焦点；原生Tab两次＋Enter选择落霞成功。Tab循环另见问题1。 |
| TC-26主窗 | 原落霞第3/143章“3.红岸之一”真实滚动建立比例`0.1346711259754738`。通过现有详情路由打开这本在架书，再由原换源按钮切全本，实际为第3/36章“3 红岸之一”和对应叶文洁乘飞机正文；目标位置非零`scrollTop=2248`，返架“继续上次阅读”保持同源、同章、同位置。路由导航未注入状态或直接调用业务IPC。 |
| TC-26相关原生续读 | 停止CDP dev后，从同源码、同QA profile启动无CDP dev；原生续读全本第三章，首建隐蔽窗显示**12/71**及主窗对应正文。实际隐藏后老板键`Ctrl+Alt+M`重开**同HWND724160**，仍为全本第三章12/71，正文一致。此窗在切源后新建，不能替代切源前已有窗的迁移验收。 |

## 问题与未测

1. **R15-P2-01：Tab离开弹窗后Escape失效。** 打开两源弹窗（自动聚焦关闭按钮）→原生Tab连续3次→Escape。预期焦点留在弹窗、Escape关闭；实际`document.activeElement`为BODY，弹窗仍可见；重开后同样复现。焦点仍在关闭按钮时Escape正常。证据：`<QA>/r15-25-tab-escape-repro.json`、`r15-tab-escape.png`。
2. **R15-P2-02：预览选择已在架目标未恢复在架/续读状态。** 当前全本《三体》已在架第3/36章→自然双源搜索本次默认打开未在架落霞详情→原换源选择全本。预期显示“已在书架／继续阅读（第3章）”；实际显示“加入书架／开始阅读”。只读DB仍为全本第3章，不是新增书或丢失记录；**未点击错误的开始阅读入口，不宣称已发生进度丢失**。证据：`r15-40a-existing-target-preview.json`、`r15-existing-shelf-target.png`及最终DB状态。该问题阻止本轮按正常UI接续反向切源与已有隐蔽窗迁移。

两项交主代理修复；复测只覆盖原问题及直接相关TC-26链。本轮无已确认第三方故障，无需新包的无CDP dev实际可用。**未测：** 切源前已有隐蔽窗迁移、当前源码安装包/默认生产QA profile、Legado业务接入与新JVM生命周期、完整源兼容。未重跑TC-50、全矩阵或全量源。

## 版本、入口与收尾

- 分支`handoff/qa-20261124`，HEAD `f0b7be3c2050dadfb5c97c89616472c3036cb6e3`；此前Rust/前端兼容修复及r14弹窗改动未提交，主代理并行修改Legado暂存区。一次版本/改动记录为`<QA>/r15-runtime.json`，不宣称源码冻结。QA只新增本报告及本机临时工具，未改业务源码、依赖或正式配置。
- `<QA>`＝`C:/Users/YF/AppData/Local/Temp/opencode/qa-moyu-r07-20261124-1748`。启动`run-dev.ps1`→`npm.cmd run tauri -- dev --config <QA>/tauri.qa.json --no-watch`（CDP仅127.0.0.1:9326）；随后`run-native.ps1`使用`tauri.standard.qa.json`，无CDP。两次均源码编译`src-tauri/target/debug/moyu-reader-v2.exe`；工具复用`cdp.mjs`、`db.mjs`、`native*.ps1`和本轮`r15-*.mjs/ps1`。
- identifier `com.moyu.reader2.qa.r07202611241748`；DB为`C:/Users/YF/AppData/Roaming/<identifier>/moyu_reader.db`，两次profile均`<QA>/WebView2/EBWebView`。保留4本/14源，准确《三体》现在为全本第3/36章；未打开默认生产QA profile或搬运其位置。未碰正式库、原232源、旧installed/根旧exe、未知PID20856；私有工具/profile/完整库留本机。
- **18:24:58已停止并确认本轮自有应用PID13008、23984及launcher后代：QA应用/profile进程残留0，1420/9326监听0。** 见`r15-dev-stop.json`、`r15-native-stop.json`、`r15-final-state.json`；两个launcher均结束exit0。此后暂停业务操作，等待主代理修复或通知新核心可测。
