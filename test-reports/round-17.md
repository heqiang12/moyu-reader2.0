# 第十七轮：Legado feature源码真实验收

## 结论

2026-11-25（UTC+8），收到可启动通知后约19:03～19:11完成真实Tauri/WebView2首测。**新核心两源搜索/目录/第三章正文、非零返架与重启续读、新核心已有隐蔽窗同章换源链通过；发现分类解析P1及落霞发现列表异常，发现链未通过，整体验收不关闭。** 本轮显式启用`legado-core`，默认构建仍是旧引擎；不是安装包验收，也不冒充Oracle。

## 实际已测

| 范围 | 实际结果 |
| --- | --- |
| 核心与缓存门禁 | 两次启动日志均有“Legado源码核心启用；解析缓存版本4；运行时=D:\mywork\moyu-reader2.0\src-tauri\legado/runtime”。现存落霞目录/第三章缓存原为版本3，实际读取后更新为4；全本新生成目录/第三章缓存亦为4。两源分别实查source_url、章索引与正文；无手工清缓存，未拿旧缓存算新核心通过。 |
| 自然搜索→详情/目录→正文 | 原样全本/落霞搜索“三体”得到49条聚合结果，准确《三体》/刘慈欣2源。落霞第3/143章“3.红岸之一”70段，换全本第3/36章“3 红岸之一”71段，均实际显示叶文洁乘飞机正文。全本换源首次HTTP失败，关闭提示后一次实际重试成功；失败期间仍为落霞原书/原进度。 |
| 非零续读及重启 | 全本第三章实际滚轮后返架续读，`scrollTop=2840`、比例`0.1448692152917505`；停止CDP dev再启动同profile无CDP feature dev，原生续读保持对应论文段落，首建隐蔽窗**15/71**。 |
| TC-26新核心主/隐蔽窗及换源 | 切源前原生隐藏新核心隐蔽窗**HWND985886**→在架全本详情实际换落霞→第三章正文→返架续读→原生`Ctrl+Alt+M`重开**同一旧HWND**，落霞第三章**14/70**非零位置，当前正文与新源主窗一致。旧r16两P2取证未重做。 |
| 分类发现实际IPC | 当前UI无分类浏览控件；在真实Tauri WebView内调用现有客户端`getSourceExploreKinds`/`exploreSourceKind`，不是mock或普通浏览器。分类枚举两源均失败；单独用原配置分类URL取第一页，全本“科幻同人”返回12本有效书籍，落霞“科幻灵异”只返回栏目自身，**不算有效命中/发现通过**。未遍历其他分类。 |

## 缺陷、异常与未测

- **R17-P1-01（应用缺陷）：两源原样分类JSON枚举失败。** 在新核心真实WebView调用`get_source_explore_kinds`，预期保留原配置的分类标题/URL；实际全本错误全文为`java.lang.IllegalStateException: Expected a string but was BEGIN_OBJECT at line 1 column 57 path $[0].`，落霞同错误为`line 2 column 33 path $[0].`。配置首项含`style`对象，未删改规则绕过。完整异常及调用栈：`<QA>/r17-04-qb5-explore.json`、`r17-05-luoxia-explore.json`。交主代理修复。
- **R17-A02（来源兼容/外站未归因）：落霞分类第一页无有效书籍。** 原配置`/lingyi/<,index_{{page}}.html>`，page=1；实际唯一结果`name=科幻灵异, bookUrl=/lingyi/, tocUrl=https://www.luoxia123.com/lingyi/`，不是书籍列表。预期至少一条实际书籍；未断言是外站故障或应用根因。完整结果`r17-07-luoxia-explore-list.json`；全本有效第一页为`r17-06-qb5-explore-list.json`。
- **HTTP瞬态/未归因：** 全本换源首次及无CDP重启后的自然搜索各失败一次，分别一次重试后恢复。提示全文：`canceled due to java.lang.IllegalStateException: Legado宿主调用失败: http: HTTP 请求失败: error sending request for url (https://www.qb5.io/xs-7751/)`；搜索URL为`https://www.qb5.io/?c=xs&a=sou&q=%E4%B8%89%E4%BD%93&page=1`。不臆断证书/外站原因。证据`r17-11-switch-http-error.json`、`r17-switch-http-error.png`、`r17-native-chain-error.json`。临时工具先前将残留弹窗当新弹窗、预期失败提示但实际重试成功的超时均为工具序列限制，不另列应用缺陷。
- **未测：** 安装包/新版Temurin、默认生产QA profile、分类浏览UI、发现列表打开详情、全矩阵/全书源及完整安全/生命周期负例。未跑npm/Cargo全套自动检查，主代理离线夹具结果不冒称本轮真实业务结果。

## 内存快照（MiB，工作集/私有）

加载正文/发现调用后一次采样，不代表峰值或泄漏结论：主exe **PID256 45.0/8.3**；JVM **PID27696 66.3/52.1**；自有WebView2各进程 **7112 137.4/35.0、33112 16.0/3.0、18968 100.9/153.5、9472 44.7/11.8、30840 22.8/6.9、32504 111.2/51.8**。完整路径/命令行留`r17-12-memory.json`；JVM来自工作区runtime，`-Xmx64m`仅堆上限，不是JVM或应用进程内存上限。

## 版本、入口与停止状态

- 分支`handoff/qa-20261124`，HEAD `f0b7be3c2050dadfb5c97c89616472c3036cb6e3`；既有兼容修复加Legado feature/资源及阶段工作未提交，版本/改动一次记录`r17-runtime.json`，未宣称源码冻结。QA只改报告及本机临时工具/config，未改业务源码、依赖或正式配置，未提交/推送。
- `<QA>`＝`C:/Users/YF/AppData/Local/Temp/opencode/qa-moyu-r07-20261124-1748`。复制适配r07入口为`run-r17-dev.ps1`，调用`npm.cmd run tauri -- dev --config <QA>/tauri.r17.qa.json --no-watch`；临时config合入`build.features=["legado-core"]`与资源映射、QA identifier，CDP仅127.0.0.1:9326。随后`-Native`使用`tauri.r17.native.qa.json`，同feature、无CDP。两次均编译当前源码debug exe；日志`r17-dev*.log`、`r17-native-dev*.log`，动作`r17-ui.mjs`/`r17-native.ps1`复用现成工具。
- identifier `com.moyu.reader2.qa.r07202611241748`，DB `C:/Users/YF/AppData/Roaming/<identifier>/moyu_reader.db`，两次profile均`<QA>/WebView2/EBWebView`；保留4本/14源，准确《三体》现为落霞第3/143章非零位置。两源入口在QA `book_sources.raw_json`，规则未改；`required-sources.json`不含两源，未误用。完整库/profile/私有工具留本机。未碰正式库、原232源、旧exe/installed或未知PID20856。新安装包仍等主代理提供，旧r14安装入口不使用。
- **19:11:30已停止并确认自有Tauri PID256/576、Node/launcher4276/29396及JVM/WebView2后代无残留，QA profile进程0，1420/9326有效监听0。** 每次正常关闭主窗后清理自有launcher后代，见`r17-cdp-stop.json`、`r17-native-stop.json`、`r17-final-state.json`。交付后暂停，等主代理修复通知，不继续新轮次。
