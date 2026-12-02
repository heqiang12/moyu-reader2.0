# 第十八轮：分类修复与官方运行产物复测

## 结论

2026-11-25（UTC+8），约19:21～19:22业务首测。**R17-P1-01、R17-A02关闭；当前feature dev分类、未缓存正文及非零返架续读通过，未发现新业务问题。原生双窗阶段因主代理并行构建暂未执行，不标通过。** 全程为源码真实Tauri/WebView2，显式`legado-core`，不是旧installed或普通浏览器。

## 实际已测

| 范围 | 实际结果 |
| --- | --- |
| R17-P1-01 | 在真实Tauri WebView调用现有分类客户端IPC；原样全本枚举**9类**、落霞**8类**，title/url均为字符串，空URL“分类”分组不再出现，style对象不再导致异常。当前没有分类浏览UI，不冒称点击UI分类通过。 |
| R17-A02 | 各取原有分类第一页：全本“科幻同人”**12本**；落霞“科幻灵异”**25本**，包含《泰山之子》《泰山出世》《肖申克的救赎》等真实书籍及对应书籍URL，不是栏目自身或零命中。未切换规则、未遍历其他分类。 |
| 搜索→未缓存正文 | 自然搜索准确《三体》/刘慈欣双源→详情/目录→落霞第4/143章“4.三十八年后。”。测试前两源第4章均无正文缓存；实际显示汪淼与来访警察/军人的正文**149段**，生成落霞index=3、parser_version=4缓存（8292字符）。未手工删除缓存。 |
| 非零续读 | 第四章实际滚轮→返架续读保持章号、对应“史强队长”正文；`scrollTop=1186`，比例`0.033164495899662326`。 |
| 原生双窗直接回归 | **环境协调阻塞/未测**：为避开既知CDP首建隐蔽窗限制，计划切同profile无CDP feature dev；CDP dev停止后主代理Rust构建仍在进行，未并发启动原生编译，也未再等待/重试构建。r17新核心双窗链结果保留，但不冒称已在本轮官方产物下重测。 |

最小本机记录：`<QA>/r18-01-qb5-explore.json`、`r18-02-luoxia-explore.json`、`r18-05-uncached-fourth.json`、`r18-07-shelf-resume.json`；通过项不批量截图。

## 运行产物、问题与未测

- 工作区runtime的`java --version`实际为：`openjdk 17.0.21.1 2026-11-17`；`OpenJDK Runtime Environment Temurin-17.0.21.1+2 (build 17.0.21.1+2)`；`OpenJDK 64-Bit Server VM Temurin-17.0.21.1+2 (build 17.0.21.1+2, mixed mode)`。日志`r18-java-version.log`。
- 新产物实际桥接JVM **PID9572、父Tauri PID32588**，路径`D:/mywork/moyu-reader2.0/src-tauri/legado/runtime/java/bin/java.exe`，classpath为当前runtime `bridge.jar;core.jar;lib/*`；runtime含官方`lib/rhino-1.9.2.jar`。上述分类/自然搜索/未缓存正文均在该当前产物下实际执行，不把缓存命中算新产物解析验证。完整JVM路径/命令行见`r18-jvm.json`。
- 本轮暂无已确认新应用缺陷或外站失败。原生双窗及重启续读暂未测，后续有不冲突的编译窗口时只补该项。未重跑主代理的沙箱/生命周期负例、离线性能、完整夹具与自动检查；安装包/源码包构建、默认生产QA profile及全套旧UI不测。

## 版本、入口与收尾

- 分支`handoff/qa-20261124`，HEAD `f0b7be3c2050dadfb5c97c89616472c3036cb6e3`；兼容修复、分类/列表修复、官方运行产物与阶段工作未提交，主代理并行检查/构建，版本一次记录`r18-runtime.json`。QA只写报告及本机临时工具，不改业务源码、依赖或正式配置，不提交/推送。
- `<QA>`＝`C:/Users/YF/AppData/Local/Temp/opencode/qa-moyu-r07-20261124-1748`。复用`run-r17-dev.ps1`→`npm.cmd run tauri -- dev --config <QA>/tauri.r17.qa.json --no-watch`，feature=`legado-core`，CDP仅127.0.0.1:9326；源码debug exe及当前工作区runtime。临时动作入口`r18-ui.mjs`/`r18-native.ps1`。
- identifier `com.moyu.reader2.qa.r07202611241748`，DB `C:/Users/YF/AppData/Roaming/<identifier>/moyu_reader.db`，dev profile `<QA>/WebView2/EBWebView`。现存QA两源raw_json不改；原232源、正式库、旧exe与未知PID20856未碰，完整库/profile/私有工具留本机。
- **19:22:17 CDP dev已正常关闭并清理自有launcher580、Tauri32588、JVM9572及Node/WebView2后代；19:24:17确认自有应用/JVM残留0、QA profile进程0、1420/9326监听0**（`r18-cdp-stop.json`、`r18-final-state.json`）。19:23:50主代理rustc仍在执行，仅记录协调限制`r18-native-deferred.json`，未启动原生阶段或操作其进程。QA准确《三体》现为落霞第四章非零位置；交付后暂停，等待通知，不扩展新轮次。
