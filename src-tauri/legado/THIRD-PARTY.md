# 核心来源与第三方组件

本目录是 Legado 派生核心的适配，不是 Android 官方 SDK。对应参考仓库为
https://github.com/heqiang12/moyu-reader ，提交 `d87491a7b18254b0be1e0480debf13351a8de86f`。
原 GPL-3.0 文本在 `LICENSE`。`upstream/` 保留构建所用源码，`src/` 包含本项目安全宿主与桥。
本项目修改包括受限 Rhino、有界 Rust 网络/状态回调、顺序分页和变量/错误处理；不启动原服务。

## 运行依赖

除特别说明外，版本来自冻结后端 JAR。构建脚本固定其 SHA256，不自动升级。
许可按该版本 Maven POM（包括父 POM）、JAR 内声明核对；保留原 JAR 内所有 LICENSE/NOTICE。

| 组件 | 版本 | 许可 |
| --- | --- | --- |
| accessors-smart / json-smart | 2.4.7 | Apache-2.0 |
| ANTLR runtime | 4.7.2 | BSD-3-Clause |
| ASM | 9.1 | BSD-3-Clause |
| Commons Lang | 3.8.1 | Apache-2.0 |
| Gson | 2.8.5 | Apache-2.0 |
| Hutool core / crypto | 5.8.0.M1 | MulanPSL-2.0（该版本父 POM） |
| Jackson annotations | 2.9.0 | Apache-2.0 |
| JsonPath | 2.6.0 | Apache-2.0 |
| jsoup | 1.14.1 | MIT |
| JsoupXpath | 2.5.0 | Apache-2.0 |
| kotlin-logging / common | 1.6.24 | Apache-2.0 |
| Kotlin stdlib | 2.4.21 | Apache-2.0；与固定编译器一致 |
| kotlinx-coroutines-core | 1.2.1 | Apache-2.0 |
| OkHttp | 4.9.1 | Apache-2.0 |
| logging-interceptor | 4.1.0 | Apache-2.0 |
| Okio JVM | 2.8.0 | Apache-2.0；旧包文件名为 okio-jvm，Maven 坐标为 com.squareup.okio:okio |
| Retrofit | 2.6.1 | Apache-2.0 |
| Rhino | 1.9.2 | MPL-2.0；未经修改的官方运行库，另附对应 sources JAR |
| SLF4J API | 1.7.26 | MIT |
| XML Pull API | 1.1.3.1 | Public Domain |

旧包的 `rhino-1.7.13-1.jar` 是参考项目内置产物，缺少其改动对应源码。
它不得进入新发行包；官方 Rhino 的二进制和源码地址、SHA256 见 `runtime-lock.json`。
Rhino 宿主是本项目源码，不是对 Rhino 库本身的修改。

## Java 与更新

目标 Windows x64 运行时为 Eclipse Temurin `17.0.21.1+2`，固定地址和摘要在 `runtime-lock.json`。
以该 JDK 的 jlink 生成；完整保留其 `legal/`、`release` 及裁剪模块对应许可。
OpenJDK 主要许可为 GPL-2.0-with-classpath-exception；其他模块声明以随包 legal 文件为准。
OpenJDK 对应源码入口：https://github.com/adoptium/jdk17u/tree/jdk-17.0.21.1%2B2_adopt 。
不再把开发机 Oracle Java 17.0.12 当作正式再分发运行时。

运行时不在线自更新。发布前检查 Adoptium 17 支持状态与当前安全版本，更新固定摘要、重新裁剪，
然后复测核心完整输出、安全负例、生命周期和安装包；第三方解析依赖也须逐项评估安全公告。
旧依赖仍然较老，沙箱和资源预算不是“所有第三方漏洞已消除”的证明。

## 分发范围

安装资源应包括核心/桥、运行依赖、Java legal、许可文本、本文件、核心对应源码及构建入口，
而不是只交付 JAR。源码包不得包含数据库、profile、凭据或内部 QA 工具。
公开发布前仍须核对整个应用与 GPL 核心组合的许可义务；本文件不替用户重新许可自研代码，
也不代替法律审查。当前工作只授权本机内部构建、安装和验证，未公开分发。
