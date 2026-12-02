# 第十九轮：Legado独立QA安装包验收（阻塞）

## 结论

2026-11-25（UTC+8），19:32安装，19:36～19:38真实无CDP原生业务测试。**安装隔离与随包资源检查通过；发现R19-P1-01：release资源路径的`\\?\`前缀进入Java classpath，桥接主类加载失败，自然搜索不可用，安装验收不通过。** 未缓存正文、续读与双窗链均未完成，不用旧缓存或r18源码结果冒充安装版通过。已停止自有进程，交主代理修复后暂停。

## 实际已测与问题

- 指定安装器`D:/mywork/moyu-reader2.0/src-tauri/target/release/bundle/nsis/MoyuReader2LegadoQA_0.2.0_x64-setup.exe`实际**50.03MiB**，PE ProductName/FileDescription均`MoyuReader2LegadoQA`；生成NSIS脚本亦为该productName、currentUser及独立卸载键。安装前该键不存在；静默安装退出码0，安装后HKCU独立键DisplayName正确，UninstallString仅指向本轮新目录。未运行旧同名包，未升级/卸载旧r14或未知安装。
- **R19-P1-01（应用缺陷，阻塞安装版核心）：** 启动新安装exe→发现→原样QA两源自然搜索“三体”。预期搜索准确《三体》，继而读取未缓存第五章；实际UI“搜索出问题”，错误全文：`全本小说：Legado进程已退出，未收到完整响应`。仅点击一次“再试一次”，仍相同错误。非外站HTTP问题，无无限重试。UI完整记录`<QA>/r19-06-search-startup-error.json`、`r19-08-one-retry-ui.json`；截图`r19-installed-search-error.png`。
- **最小定位：** 实际Tauri **PID2988**，尝试桥接JVM **PID9200/9512**，实际exe均`<INSTALL>/legado/java/bin/java.exe`；classpath仅含该安装的`bridge.jar;core.jar;lib/*`，但每项均带`\\?\C:\...`前缀（完整命令行`r19-07-attempt-jvm.json`）。用相同安装Java/JAR及原classpath做一次无网络桥接诊断，退出码1，stderr全文：

  ```text
  错误: 找不到或无法加载主类 moyu.legado.Bridge
  原因: java.lang.ClassNotFoundException: moyu.legado.Bridge
  ```

  对照仅将classpath去掉`\\?\`前缀，退出码0，stdout=`{"protocol":1,"ready":true,"core":"reader-2.5.4"}`。没有改安装资源/业务配置，没有将该诊断当业务通过。定位入口：`src-tauri/legado/transport.rs::from_runtime()`拼接classpath及release resource_dir路径；完整对照`r19-09-classpath-diagnostic.json`。
- **随包资源：** `<INSTALL>/legado`有core/bridge、官方`lib/rhino-1.9.2.jar`、`rhino-1.9.2-sources.jar`、GPL LICENSE、THIRD-PARTY、licenses目录（含MPL/Apache等）、`corresponding-core-source.zip`（可打开，147项，含构建脚本/核心源码/许可证）及Java legal（14模块、java.base/LICENSE存在）。安装Java实测`openjdk 17.0.21.1 2026-11-17`、`Temurin-17.0.21.1+2 (build 17.0.21.1+2)`，见`r19-java-version.log`、`r19-10-resources.json`。只检查存在与ZIP可读，不作全面许可证合规审计/哈希证明。

## 阻塞/未测

- 测试前两源index=4/5正文缓存为空；因搜索前桥接启动失败，**未缓存第5/6章正文、非零返架/退出重启、r18缺项主/隐蔽双窗及已有旧窗换源链均未测**。r18分类IPC成功结果保留，不冒称本轮安装版分类调用通过。
- 正文双窗内存/同刻合计及主窗可用到正文时间无有效样本；未记录为性能通过。活跃JVM的正常退出/parent强杀Windows Job验证未测（JVM已在握手前自行退出）；不拿“无残留”代替此生命周期验证。未重复主代理离线性能/自动检查，不构建新包、不遍历原232源。
- 初始短命QA启动PID3280在接续操作前已消失，原生工具报所有权失效；原因未确认，不独立臆造业务缺陷。改用保持launcher的同安装无CDP入口后稳定复现上述搜索故障。首次可用到正文观察时间亦因此不报告。

## 版本、数据、接续与停止

- 分支`handoff/qa-20261124`，HEAD `f0b7be3c2050dadfb5c97c89616472c3036cb6e3`；既有兼容/分类修复、Legado资源及阶段工作未提交，主代理并行构建，未宣称冻结；一次版本/改动与安装入口记录`r19-runtime.json`。临时config为用户指定`C:/Users/YF/AppData/Local/Temp/opencode/moyu-legado-installed-qa.json`，独立productName、原QA identifier、`legado-core`及资源映射；未改正式config或业务源码/依赖，未提交推送。
- `<INSTALL>`＝`C:/Users/YF/AppData/Local/Temp/opencode/moyu-legado-installed-r19`，保留`QA-OWNED.txt`；`<QA>`＝`C:/Users/YF/AppData/Local/Temp/opencode/qa-moyu-r07-20261124-1748`。接续启动`run-r19-installed.ps1 -Run restart`（保持launcher、无CDP、仅新exe）；原生动作`r19-native.ps1`，已为现有内部工具添加这一明确QA路径白名单。子进程清除WebView调试/Java注入变量，PATH不含系统Java、JAVA_HOME为不存在的QA占位路径；日志runtime及实际JVM/classpath全部指向新install，不依赖工作区runtime。
- 复用明确QA DB `C:/Users/YF/AppData/Roaming/com.moyu.reader2.qa.r07202611241748/moyu_reader.db`与原生QA profile `C:/Users/YF/AppData/Local/com.moyu.reader2.qa.r07202611241748/EBWebView`，不与dev profile混同。QA源规则、原232源、正式库、旧exe/installed及未知PID20856均未改/未操作；完整库/profile/私有工具留本机。
- **19:38:16正常原生关闭主窗，Tauri2988退出码0；自有WebView2后代全部消失，新安装JVM、QA profile进程及1420/9326监听均0**，诊断JVM31544/21968亦已退出；保持launcher随应用退出。见`r19-first-live-exit.json`、`r19-final-state.json`。QA安装目录保留，交付后暂停等修复通知。
