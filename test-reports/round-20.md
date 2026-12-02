# 第二十轮：Legado安装版路径修复与阻断链复测

## 结论

2026-11-25（UTC+8），19:46升级，19:47～19:51真实无CDP原生业务测试。**R19-P1-01关闭；本轮指定安装链通过：准确双源搜索、未缓存正文、非零返架/正常退出重启、官方运行库双窗与已有隐蔽窗同章换源、正常退出及自有parent强杀Job回收。** 全本一次HTTP失败重试后恢复，未发现新应用缺陷。默认源码引擎仍自研，本报告不作全面性能提升或全书源兼容承诺。

## 实际已测

| 项目 | 实际结果 |
| --- | --- |
| 安装隔离 | 升级前旧自有QA安装/两QA profile进程均0。只运行指定`MoyuReader2LegadoQA_0.2.0_x64-setup.exe`（50.03MiB、PE独立productName），升级明确r19目录，退出码0；HKCU独立卸载键仍只指向该目录。未运行旧同名包或触碰旧r14/正式安装。 |
| R19-P1-01 | 原样QA全本/落霞自然搜索“三体”取得准确《三体》/刘慈欣**2个书源**，详情/目录可用。实际JVM **PID29916，父Tauri11080**，java及classpath三项`bridge.jar;core.jar;lib/*`全部为`<INSTALL>/legado`，**无`\\?\`前缀、无workspace/system Java**。运行日志resource_dir仍可含canonical前缀，但传给Java的参数已规范化，核心成功工作。 |
| 未缓存正文 | 测试前两源index=4/5缓存均空；自然打开落霞第5/143章“5.台 球”，实际汪淼探访丁仪、台球桌正文，非目录/广告；新缓存index=4、parser_version=4，2727字符。换源后全本第5/36章“5 台球”亦实际读取并生成版本4正文2752字符，未拿旧缓存充当解析成功。 |
| 非零返架/重启 | 主窗实际滚轮8次后返架续读，保持“她像一颗星星”段落；隐蔽窗**6/50**、正文与主窗一致。正常关闭应用、同安装/同profile重启后仍第五章**6/50及同一当前正文**。UIA未暴露滚动百分比，以上以原生可见正文/段位验证，不声称逐像素相同。 |
| TC-26相关双窗换源链 | 重启后的隐蔽窗**HWND1117502**先实际隐藏→主窗由在架落霞自然搜索详情换全本→继续第五章→返架续读→原生`Ctrl+Alt+M`重开**同一旧HWND**；全本第五章**6/61**非零段位，显示新源当前正文且与主窗一致，不残留旧源正文。两源分段不同，不声称文本段号有一一对应关系。 |
| 正常退出/Windows Job | 正常退出主窗11080、24528时均有活跃JVM29916、31492；退出后各自JVM/WebView2及conhost均消失。额外自有第三次启动读取全本第六章“6 射手和农场主”以产生真实活跃JVM24280，**仅强杀自有主exe12560**，其JVM/WebView2后代自动消失，未逐个杀子进程/泛杀进程名。 |

关键记录均在`<QA>`：`r20-01-search.json`、`r20-03-installed-jvm.json`、`r20-04-uncached-fifth.json`、`r20-09-restart-resume.json`、`r20-10-restart-old-stealth.json`、`r20-17-old-stealth-migrated.json`及三次`r20-*-stop.json`。通过项不批量截图。

## 内存观察（MiB，工作集/私有提交）

19:48:37同一采样批次，落霞第五章正文主/隐蔽窗均可见：主exe **11080 37.1/8.1**；JVM **29916 71.3/57.2**；WebView2分进程 **9160 137.4/37.0、32868 16.1/3.0、29976 121.1/141.3、25912 43.8/10.9、31860 23.7/6.9、30948 102.0/44.1、16160 67.2/26.2**。

主exe+7个WebView2+JVM合计**619.7/334.7**（按原始字节求和；不含conhost 7.7/1.1，全部自有后代含它为627.4/335.9）。工作集求和可能重复计共享页，不等于独占物理内存；这是观察样本，非峰值/泄漏或精确性能结论。原始分进程路径/字节值`r20-08-dual-window-memory.json`，同批次合计`r20-memory-summary.json`。未打磨首屏/正文启动计时，未重测主代理离线性能。

## 异常、资源与未测

- **HTTP瞬态/未归因：** 重启后为换源再次搜索，全本一次失败，完整UI提示为`2 个书源中有 1 个搜索失败。全本小说：canceled due to java.lang.IllegalStateException: Legado宿主调用失败: http: HTTP 请求失败: error sending request for url (https://www.qb5.io/?c=xs&a=sou&q=%E4%B8%89%E4%BD%93&page=1)`；落霞仍有结果。仅一次真实重试恢复准确双源，见`r20-11-switch-search-error.json`、`r20-12-switch-search-one-retry.json`。不将此推断为路径回归或确定外站根因。
- 随包源ZIP实际`transport.rs`含drive/UNC前缀还原逻辑及`java_paths_preserve_drive_unc_spaces_and_unicode`边界测试；当前包保留官方`rhino-1.9.2.jar`，Java实际`Temurin-17.0.21.1+2`，当前桥/核心与固定依赖由本安装classpath实际加载，见`r20-resources.json`。许可证/源ZIP/Java legal存在检查复用r19，不做全量哈希/重复合规审计。真实UNC/空格中文安装目录未测，源码边界测试不冒称本轮UI结果。
- r18分类IPC结果保留；安装版无分类UI，本轮不冒称新分类UI通过。不测全232源/全矩阵，不跑dev编译、主代理自动检查/离线性能或更广负例。

## 版本、数据与停止/接续

- 分支`handoff/qa-20261124`，HEAD `f0b7be3c2050dadfb5c97c89616472c3036cb6e3`；既有兼容修复、Legado及阶段工作未提交，版本/改动/指定包时间一次记录`r20-runtime.json`。只升级指定独立QA安装、维护报告和本机临时工具；未改业务源码/依赖/正式config，未提交推送。
- `<INSTALL>`＝`C:/Users/YF/AppData/Local/Temp/opencode/moyu-legado-installed-r19`；`<QA>`＝`C:/Users/YF/AppData/Local/Temp/opencode/qa-moyu-r07-20261124-1748`。保留QA标记与安装目录；接续`run-r20-installed.ps1`（保持launcher、无CDP、清Java注入变量、PATH不含系统Java）及`r20-native.ps1`/`stop-r20-installed.ps1`。记录名复用前须选新Run/记录以免覆盖。
- identifier `com.moyu.reader2.qa.r07202611241748`；DB `C:/Users/YF/AppData/Roaming/<identifier>/moyu_reader.db`，profile `C:/Users/YF/AppData/Local/<identifier>/EBWebView`。QA准确《三体》最后为全本第6/36章；源规则/原232源不改，正式库、旧exe/installed及未知PID20856不碰。完整库/profile/私有工具留本机。
- **19:52:25最终确认自有安装进程/JVM、QA profile进程、1420/9326监听均0，三个自有launcher均随应用退出**，见`r20-final-state.json`。安装/profile保留，交付后暂停等通知。
