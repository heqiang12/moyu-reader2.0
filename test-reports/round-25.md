# 第二十五轮：桌面端全流程深度自测、问题修复与复测报告

## 1. 结论与版本基线

- **结论**：**通过**。在真实 Tauri + WebView2（`legado-core` 嵌入式 JVM 引擎）隔离环境中完成全流程实机测试，定位并修复 3 个实机缺陷后全部复测通过，现已停止全部自有测试进程。
- **Git 分支与基线**：`handoff/qa-20261124` · HEAD `f0b7be3`（含本轮与前序未提交工作区改动）。
- **启动方式**：复用 `C:\Users\YF\AppData\Local\Temp\opencode\qa-moyu-r07-20261124-1748\run-r17-dev.ps1`（`npm run tauri -- dev --config tauri.r17.qa.json --no-watch`，回环 CDP `127.0.0.1:9326`）。
- **隔离数据**：独立 QA 库 `C:\Users\YF\AppData\Roaming\com.moyu.reader2.qa.r07202611241748\moyu_reader.db`（232 个已启用书源，测试结束后新增至 245 条书源），未改动正式用户库。

---

## 2. 实际已测范围与实测结果

| 模块 | 测试场景 | 实测结果 | 判定 |
| :--- | :--- | :--- | :--- |
| **1. 搜书核心流程（重点深测）** | 加载反馈与实时进度 | 0.5s 立即展示 `.search-loading-panel`（`0 / 232`），有结果后切换结果栏内联 spinner 与 `搜索中 (X/232)` | **PASS** |
| | 多源并发与《诡秘之主》合并 | 修复 `@` 前缀作者拆分及 React 重复 `key` 后，232 源全量搜索产出 **554 本**，《诡秘之主》置顶且主卡聚合 **17 个可用书源**，控制台 **0 报错** | **PASS** |
| | 停止搜索、抢占搜书与返回保留 | 点击「停止搜索」立即终止并切回就绪；`三体` 搜索中途发起 `道诡异仙` 无旧结果串入；详情点击「← 返回搜索」后 536 条结果完整保留 | **PASS** |
| **2. 详情、目录与换源** | 目录加载与跨源换源 | 《诡秘之主》详情加载 **1437 章**（落霞小说），弹窗列出 12 个可用源并成功切换至 `快眼看书🎃#2`（**1454 章**），无报错弹窗 | **PASS** |
| **3. 发现探索与榜单** | 分类获取与书籍列表 | 切换至 `★ 纵横中文网` 秒级加载 **122 个分类** 与 **20 本榜单书籍** | **PASS** |
| **4. 书架与正文阅读** | 书架续读与下一章 | 从书架打开第 4 章正文（4142 字符纯净正文），点击「下一章」顺畅切换第 5 章 | **PASS** |
| **5. 隐蔽模式（摸鱼窗）** | 点击开启、秒开与互斥退出 | 修复 `0x8007139F` 后，**222ms** 创建隐蔽窗、**296ms** 展示当前句（`800x39`，无固定边框），滚轮切行正常，`Escape` 关闭后恢复主窗 | **PASS** |
| **6. 🌐 源仓库淘源** | 仓库合集抓取、双级隔离校验与黑名单 | 加载 `yckceo.com` 近期合集列表（8 项可见），45s 限时内完成 20 个候选实测、跳过 24 个无效/重复源、**实库入库 4 个有效书源**（如米读看书 656 章、五八书阁 1454 章），24h 黑名单同步写入 **16 条** | **PASS** |

---

## 3. 本轮实机发现与修复的问题

1. **隐蔽窗建窗报错 `HRESULT(0x8007139F)` 与错误吞没**（[stealth.rs](file:///d:/mywork/moyu-reader2.0/src-tauri/src/stealth.rs)、[ReaderPage.tsx](file:///d:/mywork/moyu-reader2.0/src/pages/ReaderPage.tsx)）：主窗与隐蔽窗未共享 `dataDirectory` / `additionalBrowserArgs` 导致 WebView2 状态异常；已令 `stealth` 继承主窗 WebView2 配置并透传字符串异常，复测秒开通过。
2. **搜书 `@` 前缀作者拆分与 React 重复 `key` 警告**（[DiscoverPage.tsx](file:///d:/mywork/moyu-reader2.0/src/pages/DiscoverPage.tsx)）：修复 `authorKey` 去除前导 `@` 并将列表 `key` 扩展为 `bookUrl::origin::author`，复测《诡秘之主》主卡聚合提升至 17 书源且控制台 0 错误。
3. **源仓库单源拉取阻塞与 Tengine HTTP/2 断流**（[warehouse.rs](file:///d:/mywork/moyu-reader2.0/src-tauri/src/warehouse.rs)）：将单源模式改为 4 路并发拉取并立即进入两级验证流水线，仓库客户端启用 `.http1_only()` + 瞬断重试；复测实机拉取与入库通过。

---

## 4. 自动化校验与自有进程清理

- **代码静态与单元测试**（修复后已通过）：`cargo test --manifest-path src-tauri/Cargo.toml --lib`（`79/79`）、`cargo test --no-default-features --lib`（`79/79`）、`tsc --noEmit`、`npm test`（`44/44`）。
- **进程与端口状态**：已终止全部 QA 启动器与 `moyu-reader-v2.exe`（活跃数 `0`），`1420` 与 `9326` 端口监听数 `0`。
