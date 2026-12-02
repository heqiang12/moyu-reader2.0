# 第七轮真实 Tauri / WebView2 测试

## 结论

2026-11-24，启动/实测约 **17:48–18:21（UTC+8）**。**MR-016～018 原条件复核通过，保持关闭；TC-17 确认分支、TC-30/31、TC-53 指定分支通过。** 未确认新增应用缺陷，未分配 MR-019。TC-26、TC-50 的必要前提仍未建立，不计通过。

仅做真实测试、临时工具和本报告；未修改业务源码、依赖或正式配置，未 commit/push、未构建 release/NSIS。业务已结束，自有进程已停止，交付后暂停。

## 实际已测范围

| 编号 | 实际步骤与结果 |
| --- | --- |
| MR-016 / TC-21、44（原外网） | 真实 UI 输入 `https://raw.githubusercontent.com/XIU2/Yuedu/master/shuyuan` 并导入，提示成功导入22源，源数 **2→24**。在已有C书籍/缓存/非零进度后提交 `not-a-url-r07`，提示 `HTTP 请求失败: builder error`；前后书架、书源、两种缓存四表及 `moyu:` localStorage 不变。 |
| MR-017 / TC-33 | 仅启用原克苏鲁公社 `https://www.cthulhuclub.com`，保持模板 **`/?s={{key}}`**，真实 Enter 搜索“三体”：**2卡片、搜索结束**；未手改模板/规则或改用绝对地址。 |
| MR-018 / TC-15、43 | 原C《我在三体科技造神！》（`http://www.yetianlian.info/yt110360/`）第二目录项“第60章 持续降维”，先建立非零位置。正文 ready 后 **49.7ms** 收到真实 trusted wheel，`scrollTop 564→1114`、段索引 **5→10**；wheel 后 **8.1ms 的返架后采样**已保存新比例 `0.2765072765072765`。立即续读恢复同段/同文本；独立重启仍正确，正常无调试首建隐蔽窗显示 **11/36**。续读像素1074是共享段定位，不要求与滚动像素1114相同。 |
| TC-17（确认分支） | **已有隐蔽窗11/36→点击隐藏→主窗设置“清除缓存”→实际确认“确定”**，UI提示清除1条。**未先进入主窗Reader**，直接原生 `Ctrl+Alt+M` 重开同窗：原章 **1/36、章首文本正确**；同时主窗仍是设置页。随后主窗正常续读也从同章章首开始。 |
| TC-30 / TC-31 | 主窗最小化后，在展开的托盘区域按自有 callback HWND/UID2 确认图标矩形，实际左击自有图标，主窗恢复。随后实际右击该图标，读取自有原生 `#32768` 菜单文字/矩形并点击“退出”，确认应用PID25408退出；没有直接触发 callback 或用 focus/main关闭替代。 |
| TC-53（最后/最近一本） | 隐蔽窗已创建且隐藏时，UI确认删除唯一且最近在读的C。书架显示空态、SQL书籍0；原生老板键重开**同一HWND985474**，显示“先去主窗口打开一本书”，无旧正文。再经正常UI搜索原C→详情73项→加入书架→第二目录项取得非空正文；老板键重开同窗恢复 **1/36及对应章首文本**。 |

## 阻塞、限制与未测

- **TC-26 阻塞/换源链未执行：** 有界启用奇怪小说、69书吧、得奇小说、快书网四个现成源，UI搜索“凡人修仙传”得到50卡片，均显示1源；未取得第二个独立可读同书内容站。未用同站别名、换书、改规则或mock代替换源。
- **TC-50 外部HTTP失败/重试未测：** 原F《凡人修仙传》真实首项、相邻项正文均成功（各39段），没有实际外部正文HTTP失败前提；不能以IPC状态、搜索故障、外围GET、缺源或断网代替。F试读后已正常删除。
- **环境：** 指定第5/6轮QA目录/工作库缺失，因此本轮只建立一次隔离现场。临时主窗CDP配置下首建隐蔽窗失败；改用仅identifier、无调试参数的正常QA启动后首建成功，不将前者认定为应用缺陷。
- 本轮未重跑清进度取消、其它非指定分支、全书源/全章节；release/NSIS、安装升级、标准用户权限未测。历史结果不自动扩展成本轮通过。

## 版本、启动与接续入口

- 分支 **`handoff/qa-20261124`**；HEAD **`f0b7be3c2050dadfb5c97c89616472c3036cb6e3`**；开始工作区干净，QA仓库改动仅本报告。主代理测试期间冻结业务源码。
- 当前源码由仓库根目录 `npm.cmd run tauri -- dev --config <QA配置> --no-watch` 编译启动，实际为 `src-tauri/target/debug/moyu-reader-v2.exe` 的真实 Tauri/WebView2，不使用网页或根目录旧exe。Node **22.16.0** / npm **10.9.2**；WebView2 **159.0.4402.13**；应用声明/UI版本 **0.2.0**。
- `<QA>`＝`C:\Users\YF\AppData\Local\Temp\opencode\qa-moyu-r07-20261124-1748`。run1/2 用 `run-dev.ps1` / `tauri.qa.json`，CDP仅 **127.0.0.1:9326**；run3 用 `run-native.ps1` / `tauri.standard.qa.json`，仅隔离identifier、无CDP、无预建stealth。
- 数据库：`C:\Users\YF\AppData\Roaming\com.moyu.reader2.qa.r07202611241748\moyu_reader.db`；profile：`<QA>\WebView2\EBWebView`。仅自有QA数据；最终为 **C一本、24源（仅奇怪启用）、正文缓存2、目录缓存1**，C index1/total73，最终UI在章首。
- 工具：`<QA>\cdp.mjs`（真实WebView2 UI输入/DOM）、`native.ps1` / `native-ui.ps1`（原生输入/UIA）、`db.mjs`（只读QA SQL）。主要记录：`MR018-early.json`、`TC17-normal-direct-boss-after-clear.json`、`TC53-existing-stealth-empty.json`、`TC53-normal-recovery-existing-stealth.json`、`TC31-win32-menu.txt`；完整库/profile、原样日志及临时工具留本机，不自动提交公开仓库。
- **18:22已停止自有进程**：`final-stop.json` 确认已知自有进程0、QA profile占用0、1420/9326监听0。收尾已确认应用退出，但未取得应用退出码；开发launcher收尾回执1，不宣称exit0，也不据此确认业务退出缺陷。未为退出码或文档额外重启。
