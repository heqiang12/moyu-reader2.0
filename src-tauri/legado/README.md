# Legado 本地核心

本目录从冻结的 Legado 派生源码构建，不启动 Spring/Vert.x 服务。
**当前桌面默认构建已默认启用 `legado-core`（见 `src-tauri/Cargo.toml` 默认特性与 `src-tauri/tauri.conf.json` 构建配置）**，接入现有 Tauri IPC 和界面；失败不自动回退自研引擎。新核心的目录/正文缓存版本为 4，旧引擎为 3。切换纯 Rust 自研引擎时需区分调用方式：纯 Cargo 命令行使用 `cargo ... --no-default-features`；经 Tauri CLI 构建或启动时，Windows PowerShell 需通过 `./src-tauri/tauri.rust.json` 覆盖 `tauri.conf.json` 中的 `build.features` 并经 `npm.cmd` 传参，例如 `npm.cmd run tauri -- build --config ./src-tauri/tauri.rust.json -- --no-default-features`。

## 执行链

- `upstream/`：参考提交 `d87491a7b18254b0be1e0480debf13351a8de86f` 的源码，已适配安全网络、变量及顺序分页；不是当前 Android 官方 SDK。
- `src/moyu/legado/WebBridge.kt`：搜索、分类、发现、详情、完整目录及正文；`Bridge.java` 提供有界 JSON 行协议及整页批量提取。
- `src/com/script/javascript/RhinoScriptEngine.java`：Java 类/成员许可名单，禁止文件、系统、反射、类加载器及 JavaAdapter；Jsoup 只允许字符串解析。
- `host.rs` / `Host.java`：HTTP、Cookie、源级类型缓存。网络只经项目 reqwest/rustls；请求必须为无凭据的同源 HTTP/HTTPS，最多10次同源跳转。社区 `java.get/post` 响应接口不跟随跳转。
- `crawler.rs`：源/书/章状态与 SQLite 缓存接续。完整结果先验证，再在事务内核对书源并一起保存；失败不留半章、半目录或解析变量，不改阅读进度。
- `transport.rs` / `lifetime.rs`：按需复用单 JVM，取消/超时丢弃进程，异常后重启。Windows Job 随父进程退出结束 JVM；空闲时正常退出先发 QUIT。

新核心搜索每批只让一个书源进入JVM队列，避免十个串行任务排在交互阅读前面；等待队列不冒充书源20秒超时。
单请求仍受15秒硬期限约束。大量慢源会延长整批搜索，未声称支持手机/VPS生命周期。

JS 执行线程 CPU 时间上限2秒（运行时不支持 CPU 计时则按经过时间）、每次最多256个宿主操作、Rust请求期限15秒。HTTP body上限128KiB、响应2MiB；
目录最多128页、正文32页、分页响应合计32MiB。分页顺序执行，超预算/空页/HTTP失败不返回部分结果。
堆参数 `-Xms8m -Xmx64m -XX:+UseSerialGC -XX:TieredStopAtLevel=1` **不是实际进程内存上限**。
需要 WebView、页面脚本/资源拦截、自定义代理、任意 Java 或跨源脚本网络的源会明确报错，不降低安全边界。

## 构建与内部桌面入口

编译器/stdlib固定 Kotlin2.4.21；运行库按 `dependency-lock.json` 校验。
发行目标为官方 Rhino1.9.2 与 Temurin17.0.21.1+2，地址/摘要在 `runtime-lock.json`。
切换后的产物必须重新通过完整输出和沙箱检查，不能沿用旧产物结论。

```powershell
# 已有冻结输入时不必重新下载。源码包需先准备固定编译器输入。
& '.\src-tauri\legado\prepare-inputs.ps1'
& '.\src-tauri\legado\build.ps1' -JavaHome '<Temurin17.0.21.1+2 JDK目录>' -PrepareRuntime
$root = (Resolve-Path '.\src-tauri\legado').Path
$java = Join-Path $root 'runtime/java/bin/java.exe'
$cp = "$root/runtime/bridge.jar;$root/runtime/core.jar;$root/runtime/lib/*"
& $java -Xms8m -Xmx64m -XX:+UseSerialGC -XX:TieredStopAtLevel=1 -cp "$root/build/tests;$cp" moyu.legado.BridgeSelfTest
cargo test --manifest-path src-tauri/Cargo.toml --features legado-core --lib
cargo run --manifest-path src-tauri/Cargo.toml --features legado-core --example legado_host_probe -- $java $cp
cargo run --manifest-path src-tauri/Cargo.toml --features legado-core --example legado_probe -- $java $cp
```

工作区默认从忽略的 `input/reader-backend-2.5.4.jar` 提取**依赖**，核心类全部从源码编译。
`corresponding-core-source.zip` 解压后提供 `lib/`，可在无旧JAR/旧项目目录情况下构建。
`prepare-bundle.ps1` 汇集原始许可/NOTICE、对应核心源码及官方 Rhino 源码，并记录实际构建产物。
已在独立Temp目录用源码包和经摘要验证的本机编译器输入重建，`core.jar`/`bridge.jar`摘要与工作区完全一致；
不是首次全部联网下载成功的证明（下载中断的编译器文件会被摘要检查拒绝）。

隔离 Tauri 配置需在现成 QA identifier/profile 配置中合入 `tauri.legado.json` 的 build/features 和 resources；
不要直接用默认 identifier 启动测试。debug 用工作区 runtime，release **只用随包资源目录**，不查系统 Java 或开发机路径。
普通浏览器不是业务验证入口。r18源码分类/发现通过；r19安装启动缺陷已由资源路径转换修复，r20关闭。
当前独立QA安装版未缓存正文、非零返架/重启续读、已有隐蔽窗换源及正常退出/父进程强杀清理通过，详见 `test-reports/round-20.md`。
测试仅升级独立 `MoyuReader2LegadoQA` 产品及QA数据；真实UNC/空格中文安装目录未测，不将路径单元测试当成安装实测。

## 性能对照

当前两引擎同夹具完整输出、包含Rust↔JVM通信的3轮对照已完成：HTML搜索约快76倍，目录接近，
大正文约慢11.7倍；核心组实际热阶段工作集约55～86MiB，自研约7～23MiB（各夹具3轮峰值的中位数）。
不含网络/SQLite/Tauri/WebView2，不能宣称全面提速或完整应用更轻。启动、吞吐、私有提交与方法限制见
`test-reports/legado-integrated-performance-20261125.md`。当前默认桌面引擎为 `legado-core`，纯 Rust 自研引擎作为 `--no-default-features` 可选构建分支保留。
安装版双窗一次实际样本：主exe+7个WebView2+JVM工作集合计619.7MiB，私有提交334.7MiB；
工作集可能重复计共享页，不等于独占物理内存，也不是峰值或泄漏结论，不能宣称完整桌面应用更轻。

## 来源、分发与未测边界

GPL文本在 `LICENSE`；第三方版本/许可、Java来源和更新要求见 `THIRD-PARTY.md`。
整理随包材料不等于整个应用已获公开分发许可；不替用户重新许可自研代码，本次不提交/推送或公开分发。
旧 vendored Rhino缺改动源码，旧 Oracle Java17.0.12仅限此前内部验证，均不得进入新发行配置。

未宣称232源全兼容、全部第三方漏洞已消除、手机/iOS共享核心、长期无泄漏或最终进程组性能达标。
验证结果与接续见 `test-reports/legado-adoption-stage1-20261125.md`；自研恢复点在 `.backups/self-developed-20261125-165102/`。
