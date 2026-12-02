# 摸鱼阅读 2.0 代码审查报告 · 2026-11-27

**结论：建议暂缓发布当前默认桌面构建。** 本地 TXT 能导入却打不开；已有离线书可能因一次追更失败而读不到，也可能因一次书源启停而被清掉正文。这三条都用实际 Rust 代码和内存 SQLite 复现了。阅读页换源后混用两本书的地址，以及默认关闭 HTTPS 证书验证，也应在发布前修复。

**范围：** `handoff/qa-20261124`，HEAD `f0b7be3`，含审查开始时的 27 个已跟踪文件修改和相关未跟踪源码。按一人在 Windows 桌面上使用双窗口、多书源并发搜索和离线阅读审查。重点追踪 React 页面 → Tauri IPC → 默认 Legado 爬虫 → SQLite/网络；默认引擎以 [Cargo 配置](../src-tauri/Cargo.toml#L16) 和 [Tauri 配置](../src-tauri/tauri.conf.json#L11) 为准。

## P1 · 发布前修复

**1. 导入的本地 TXT 无法打开。** [导入入库](../src-tauri/src/db.rs#L444)；[目录](../src-tauri/legado/crawler.rs#L209)；[正文](../src-tauri/legado/crawler.rs#L240)。

新库导入两章 TXT，直接查库能读到两章目录和首章正文。默认爬虫却先找标识为 `local` 的网络书源，读目录和正文均返回“未找到对应书源”。**建议：** 在查网络书源前处理 `local://`，目录与正文直接读本地库，保留章节归属和索引校验；[自研引擎已有本地分支](../src-tauri/src/crawler.rs#L699)。**回归：** 空书源库导入两章，调用桌面实际使用的目录/正文接口，断言第二章文本正确。

**2. 追更失败会让原本可读的离线书打不开。** [追更命令](../src-tauri/src/commands.rs#L120)；[正文依赖目录](../src-tauri/legado/crawler.rs#L242)；[目录替换](../src-tauri/src/db.rs#L725)。

追更先删除旧目录，再请求新目录。夹具中强制刷新失败后，SQLite 仍有原正文，但爬虫因目录缺失读不出来。**建议：** 强制刷新只绕过缓存读取，验证新目录成功后再在事务中替换。现有替换逻辑会在目录变化时清空整本正文；新目录只在末尾追加时，应保留身份未变的旧章。**回归：** 同一本书分别模拟刷新失败、成功追加一章，两次都应能离线读旧章。

**3. 只改书源启停，也会实际删除该源的离线目录和正文。** [界面启停](../src/pages/SourcesPage.tsx#L90)；[缓存删除条件](../src-tauri/src/db.rs#L562)。

保存时比较整个 `raw_json`。夹具只把 `enabled` 从真改为假，目录和正文就都查不到了；界面的“禁用失效源”也走同一路径。这与第 2 项不同，这次正文确实被删了。**建议：** 区分管理字段和影响解析的字段；启停、排序、分组等不使章节缓存失效，实际修改正文规则时仍应失效。**回归：** 先只切启停，再单独修改正文规则，分别断言缓存保留、失效。

**4. 阅读页换源成功，下一次正文请求却仍使用旧书地址。** [换源后更新页面](../src/pages/ReaderPage.tsx#L311)；[正文和进度写入](../src/pages/ReaderPage.tsx#L100)；[数据库迁移书籍主键](../src-tauri/src/db.rs#L307)。

页面夹具从 A 切到 B，捕获到实际发出的参数为 `bookUrl=A, chapterUrl=B/ch, bookSourceUrl=src-B`。预取、导出、隐蔽窗预载也继续用旧路由地址。**建议：** 换源提交成功后用 B 的地址替换当前路由，保留后端对齐的章索引和返回来源；后续操作统一从已加载的 `book.bookUrl` 取书籍身份。详情页换源也应同步地址，否则刷新仍回到 A。**回归：** 从阅读页换源后翻页、保存进度并刷新，核对正文请求、书架进度和恢复位置都属于 B。

**5. HTTPS 请求接受无效证书，测速失败时还会携带原请求头降级到 HTTP。** [阅读与脚本客户端](../src-tauri/src/network.rs#L149)；[测速客户端](../src-tauri/src/commands.rs#L453)；[降级重试](../src-tauri/src/commands.rs#L359)；[仓库下载](../src-tauri/src/warehouse.rs#L250)及[仓库测速](../src-tauri/src/warehouse.rs#L500)。

静态检查确认五处客户端构造关闭了证书验证。若书源配置包含认证头，HTTPS 连接失败时的测速重试还可能通过明文发送它。**建议：** 恢复默认 TLS 证书验证，对显式 HTTPS 地址禁止自动降级（含重定向）。**验收：** 不受信证书导致请求失败，HTTPS 失败后没有 HTTP 请求。未使用真实凭据或探测外站。

**6. 仓库下载和测速只检查起始地址，不能兑现“仅公开地址”的限制。** [仓库客户端与入口](../src-tauri/src/warehouse.rs#L250)；[测速入口](../src-tauri/src/commands.rs#L325)；[测速重定向策略](../src-tauri/src/commands.rs#L453)；[地址判定](../src-tauri/src/network.rs#L67)。

静态检查：客户端自动跟随重定向，`limited(5)` 只限制次数，不检查后续目标；域名判定也不检查实际连接的 IP。起始地址通过检查，不代表最终连接仍符合公开地址策略。**建议：** 在这些仅允许公网的入口，对每次跳转和实际用于连接的解析地址执行同一限制。**验收：** 用模拟解析器和重定向策略测试，断言不符合策略的连接在发送前被拒绝。

**7. 仓库候选书源验证与正式阅读共享登录状态。** [新建验证会话](../src-tauri/legado/crawler.rs#L100)；[共享 Cookie 存储](../src-tauri/src/network.rs#L100)；[宿主读写 Cookie](../src-tauri/legado/host.rs#L69)。

静态检查：验证库是内存库，但 `self.network.clone()` 复用同一个 Cookie 存储。与已登录站点同域的候选源，在入库前的验证请求就可能携带正式登录态；验证期间的 Cookie 更新也会影响后续阅读请求。**建议：** 每次验证会话创建独立的 `NetworkClient`，只在该会话内复用。**验收：** 同一站点的正式与验证会话互不可见，验证结束后正式会话状态不变。

**8. 书籍 URL 经路由往返后会变，合法书籍可能被报为不存在。** [书架生成链接](../src/pages/ShelfPage.tsx#L111)；[详情页解码](../src/pages/BookDetailPage.tsx#L8)；[阅读页解码](../src/pages/ReaderPage.tsx#L27)。

用项目安装的 React Router 验证：原地址中的 `%E4%B9%A6` 到页面变成 `书`，`%25` 变成 `%`，`a%2Fb` 变成 `a/b`。SQLite 按完整原字符串查书，不能把这些形式当作同一主键。**建议：** 两页统一从 `location.pathname` 取原始编码的书籍段，只解码一次。仅删除页面的 `decodeURIComponent` 不足以保住 `%2F`，因为 `useParams` 已经把它转换了。**回归：** 书架和发现页分别进入详情、阅读页，断言传给 IPC 的 URL 与原值逐字相同。

## P2 · 下一轮修复

| # | 触发条件与影响 | 最小修改与回归 |
|---|---|---|
| **9. 停止再测速，旧批次会污染新结果** | [客户端](../src/api/client.ts#L217)取消只移除监听，事件没有请求 ID；[页面](../src/pages/SourcesPage.tsx#L167)还会接受旧 Promise 的结果并清除新任务的运行状态。夹具中，第二轮监听收到了第一轮事件，取消的第一轮也正常返回旧结果。“禁用／删除失效源”可能据此处理错书源。[书架追更](../src/pages/ShelfPage.tsx#L74)使用同一模式。 | 用请求 ID 隔离事件、最终结果与取消操作；旧任务的 `finally` 不得清掉新任务。测试开始 A、停止、开始 B，再让 A 最后返回，列表和停止按钮必须仍属于 B。 |
| **10. 仓库同步停止后仍可能入库或拉黑** | 静态检查：[批次入口](../src-tauri/src/warehouse.rs#L646)在批次之间检查取消，[批次结束](../src-tauri/src/warehouse.rs#L418)后却直接保存成功项或写 24 小时黑名单。[弹窗停止](../src/components/WarehouseSyncModal.tsx#L140)立即解除监听，最后的写入不一定显示。 | 把取消状态和截止时间传入批次，提交每项前核对当前任务；界面按结束回执刷新最终数量。用一个可延迟返回的验证批次测试：先停止、后返回，书源和黑名单均不得新增。 |
| **11. 摸鱼窗重开会退回旧行** | [预载命中分支](../src/pages/StealthPage.tsx#L284)选择一小时内的 `preload.progress`，盖过当前进度。页面夹具中读到第二行，已保存 `0.5`，再次收到 `stealth:show` 却显示第一行。 | 预载只提供正文和目录，定位沿用[非预载分支](../src/pages/StealthPage.tsx#L334)的进度读取规则。回归同一章内前进、隐藏、快捷键重开，仍在原行。 |
| **12. 目录中的卷名被当成正文，摸鱼窗可卡住** | [主窗翻章](../src/pages/ReaderPage.tsx#L237)和[摸鱼窗翻章](../src/pages/StealthPage.tsx#L367)都取相邻数组项，[后端](../src-tauri/legado/crawler.rs#L246)明确拒绝 `isVolume`。夹具目录“第一章／卷名／第二章”中，只请求到卷名；失败后再按前后键均未发起新请求。 | 详情起读、目录点击及双窗翻章都跳过卷名，保留真实章节的原索引；失败时恢复上一可读位置的导航。用首项为卷名和中间夹卷名的目录验收。 |
| **13. 离开发现页并未停止搜书，慢旧源仍占用新搜索槽位** | [页面卸载](../src/pages/DiscoverPage.tsx#L321)仅调用[关闭监听](../src/api/client.ts#L335)。夹具记录启动 1 次、卸载后监听 0 个、取消 IPC 0 次。即使点停止，[后端](../src-tauri/src/commands.rs#L648)也只在单源调用前后核对 ID，进行中的请求会继续占用[共享槽位](../src-tauri/legado/crawler.rs#L154)。 | 主动停止或卸载时按自己的请求 ID 通知后端，正常结束只清监听。让取消也终止进行中的单源任务。用阻塞的旧源验证新搜索能拿到槽位，旧任务不会取消新任务。 |
| **14. 书源下载的 10 MiB 上限不能限制实际读入量** | 静态检查：[仓库下载](../src-tauri/src/warehouse.rs#L291)先看 `Content-Length`，没有可信长度时先整包读入再检查；[从 URL 导入](../src-tauri/src/commands.rs#L238)所用的读取路径没有大小上限。大合集会先占用内存，之后才可能报错。 | 复用[现有的分块累计限额读取](../src-tauri/src/network.rs#L319)，对解压后的实际字节数设限，超限即停。覆盖无长度响应，另验正常小合集仍可导入。 |
| **15. “全本导出”缺章也照常触发下载** | [导出函数](../src/lib/batchCache.ts#L88)遇到错误只写占位文字，随后仍触发下载；[详情页](../src/pages/BookDetailPage.tsx#L239)和[阅读页](../src/pages/ReaderPage.tsx#L362)都忽略失败数。模拟两章中一章失败，结果是成功 1、失败 1、下载动作 1 次。 | 默认全本导出仅在正文取齐后触发下载；失败时告诉用户缺几章、可以重试。回归一章失败与全部成功两个分支，断言下载动作及提示。 |

## P3 · 交接文档

**16. 文档把默认引擎写反了。** [根 README](../README.md#L13) 和 [Legado 说明](../src-tauri/legado/README.md#L4)称默认自研、Legado 仅用于 QA；实际 Cargo 默认特性、Tauri 构建和随包资源均启用 Legado。照文档排查 TXT 会看到自研引擎里已有正确分支，从而修错地方。**建议：** 更新两处说明，写明默认运行时、资源准备方式和自研引擎的实际适用范围。交接时核对 `src-tauri/legado/`、`src-tauri/src/warehouse.rs` 等仍未跟踪的业务源码，单看已提交版本或 `git diff` 都不能代表这次审查的工作区。

## 验证记录与边界

| 本轮执行 | 结果 |
|---|---|
| `node --test --test-reporter=dot tests/regressions.test.mjs`；`tsc --noEmit` | 44 项通过；类型检查通过。 |
| `cargo test --manifest-path src-tauri/Cargo.toml --locked --offline --lib --quiet` | 默认特性下 79 项通过。 |
| 仓库外临时 Rust 程序，实际默认爬虫 + 内存 SQLite | 复现 **1–3**。第 2 项通过让刷新必然失败来验证旧缓存的命运，未使用正式数据库。 |
| 当前前端代码 + 模拟 IPC/页面事件，及项目实装 React Router | 复现 **4、8、9、11、12、13、15** 的请求参数、状态或下载动作。**13** 的后端槽位行为通过代码核对。 |

现有 [TXT 数据库单测](../src-tauri/src/db.rs#L923)只验证写入；[前端导入回归](../tests/regressions.test.mjs#L1107)模拟 IPC；[现有离线集成用例](../src-tauri/tests/integration_tests.rs#L7)直接使用 `RuleEngine`。三者都不能证明默认 Legado 爬虫读得出刚导入的 TXT。

本轮未启动 Tauri/WebView2、未制作安装包、未连接外部书源，也未逐文件审计旧 `reader-backend/` 或全部上游源码。安全项是代码检查结果；本地夹具结果不等同于桌面端到端验收。
