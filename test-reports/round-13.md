# 第十三轮：具体错误反馈、TC-50与生产换源补测

## 结论

2026-11-25（UTC+8），dev **13:02～13:10**，新版无CDP生产包 **13:10～13:22**。**TC-50关闭，具体正文/换源错误反馈及失败保护通过；发现新P2应用缺陷：换源选择器未呈弹窗，而是追加在整个目录末尾。已交主代理，TC-26换源后的隐蔽迁移链尚未执行，不计通过。** 第十二轮已测项直接复用，不重跑完整矩阵或全量源。

## 实际已测

| 范围 | 实际结果 |
| --- | --- |
| TC-50 / 正文HTTP失败→原重试 | 经授权，仅清除两本明确QA《三体》的5条正文缓存，目录/规则/URL不改。最多5项计划中，**首个正常目录项即取得前提并停止扩展**：全本第一章`1 疯狂年代`实际显示完整`.reader-error`：“正文分页请求失败: HTTP 请求失败: error sending request for url (https://www.qb5.io/xs-7751/du-1.html)”及原“重试”。同章原按钮仅重试一次后成功，仍为第1/36章，正文为“1.疯狂年代 / 中国，1967年。”及对应原作内容。未造错误、断网、假正文或改网络安全设置。 |
| 具体换源失败反馈 / TC-26保护回归 | 全本第一章真实滚动建立比例`0.0036955926635641938`后，正常换到落霞编辑标题不同的第一章。实际弹窗为“目标目录无法唯一匹配当前章节或未能缓存，未切换书源”，不再泛化“换源失败”；书URL、源、章索引/标题及localStorage前后一致，关闭后原章非零位置续读正常。 |
| 新r13包与无调试准备链 | 新NSIS实际覆盖既有QA安装目录，exit0；原默认QA生产profile正常启动书架/真实Rust IPC。按正常UI删除已知重复的全本《三体》目标URL，其他QA书保留。自然搜索准确《三体》/刘慈欣取得2源；实际读取落霞第三章`3.红岸之一`、真实滚动并首建隐蔽窗为**11/70**及对应正文、透明65%。该步骤是换源前准备，不是换源后迁移通过。 |

## 新应用缺陷（P2，TC-26）

1. 使用新版无CDP QA包，正常双源搜索后打开准确《三体》详情（本次全本36项目录）。
2. 点击原“换源 (2 个可用)”按钮：当前视野没有可见选择弹窗。
3. 实际按Ctrl+End滚到目录底部：36项目录之后才看到普通文档流中的“切换书源”、裸关闭按钮和两源选项。

**预期：** 点击后立即显示可见的换源选择弹窗，不要求滚过整份目录。**实际：** 选择器无弹窗布局/遮罩，追加在目录末尾，常规换源入口不可见。原生鼠标/键盘及UIA激活均复现；没有为完成迁移而绕过这个问题。必要截图仅`<QA>/r13-native-click-limit.png`与`r13-source-panel-at-bottom.png`，实际滚动后的UI记录`r13-source-popup-after-end.json`。只读定位：BookDetailPage使用`modal-backdrop/modal-card/source-modal`，`App.css`只找到既有`modal-overlay`；修复由主代理负责。

## 第三方、未测与交接

- 全本一次正常生产搜索发生真实HTTP请求失败，UI显示具体部分失败原因；原搜索按钮同词仅重试一次后自然恢复49个聚合结果、准确目标2源。属于外部请求失败，不记应用缺陷，不扩展外站。
- **未测：** 实际在架切源后的返架续读/原生重开隐蔽窗迁移链，因上述新应用缺陷暂停。换源前11/70或第十二轮6/70覆盖续读均不能替代它。TC-47/48仍排除，未做全本逐章、全量源或原生整批；HMAC不另扩展真实书源范围，不重复主代理自动检查。
- 主代理修复选择器布局并提供明确新包后，仅接续TC-26这条链；已关闭的TC-50和本轮具体错误反馈结果可直接复用。

## 版本、入口与停止状态

- 一次记录`r13-runtime.json`：分支`handoff/qa-20261124`，HEAD `f0b7be3c2050dadfb5c97c89616472c3036cb6e3`；此前未提交修复，加共享`safeInvoke`非Error包装及有界纯计算HMAC修复，主代理宣布源码冻结，未提交/未推送。QA仅改临时工具和报告，不改业务源码、依赖、正式配置或原始232源。
- `<QA>`＝`C:/Users/YF/AppData/Local/Temp/opencode/qa-moyu-r07-20261124-1748`；`<REL>`＝`C:/Users/YF/AppData/Local/Temp/opencode/moyu-reader-complete-qa-20261124`。dev由既有`run-dev.ps1`从当前源码编译启动，CDP仅127.0.0.1:9326，profile `<QA>/WebView2/EBWebView`，只测主窗，没有再尝试已知dev隐蔽阻塞。
- 生产仅使用新`<REL>/MoyuReader2QA_0.2.0_error-hmac-r13-20261125-setup.exe`（5484726字节），`/S /D=<REL>/installed`覆盖；实际exe20496896字节、ProductName `MoyuReader2QA`、0.2.0、非提升运行，无CDP/环境覆盖。复用默认生产profile `C:/Users/YF/AppData/Local/com.moyu.reader2.qa.r07202611241748/EBWebView`，未搬运dev位置。
- identifier `com.moyu.reader2.qa.r07202611241748`；DB `C:/Users/YF/AppData/Roaming/<identifier>/moyu_reader.db`。留下4本已知QA书、14源，全本/落霞启用，落霞《三体》第3/143章及生产11/70位置保留；目标全本重复书已通过正常UI删除。DB/profile/私有工具留本机，不自动公开。
- 必要结果`r13-tc50-result.json`及原失败/原重试记录、`r13-06-specific-title-mismatch.json`、`r13-production.json`、`r13-production-migration.json`、`r13-handoff-state.json`；工具复用`r12-ui.mjs`/`native*.ps1`/`db.mjs`，生产过程为`r13-production.ps1`。
- **13:22:35一次停止并确认最后自有生产进程，残留0、1420/9326监听0**；dev已于13:10停止。见`r13-dev-stop.json`、`r13-final-stop.json`。新版QA安装保留，交付后暂停操作，等待主代理修复。
