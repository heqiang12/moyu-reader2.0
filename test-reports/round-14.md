# 第十四轮：暂停说明

**2026-11-25 13:39（UTC+8），按用户指令立即暂停。R13-P2和TC-26换源后的迁移链均未验收，不标通过。**

- 已完成新版r14 NSIS覆盖既有QA `installed`（exit0），实际启动新版真实Tauri/WebView2，复用原默认QA生产profile，无CDP，未搬运dev localStorage。
- 已观察换源前准备：原落霞准确《三体》/刘慈欣第3/143章`3.红岸之一`正常续读；实际隐蔽窗仍为生产**11/70**非零位置及对应正文。此结果不代表换到全本后的迁移通过。
- 到详情与弹窗的原生操作未完成即暂停，暂未定性新应用缺陷。**未验收：** R13-P2弹窗布局、关闭/遮罩/Escape/键盘选源，以及实际换到全本同章、返架续读、重开隐蔽窗读取新源和非零位置。
- r13已关闭的TC-50、具体错误反馈及换源失败保护直接复用，未重跑；未扩展全矩阵、全量源或新场景。

## 版本与接续入口

- 分支`handoff/qa-20261124`，HEAD `f0b7be3c2050dadfb5c97c89616472c3036cb6e3`；主代理r14前端弹窗修复未提交/未推送，源码冻结。本轮QA未改业务源码、依赖或正式配置。
- `<QA>`＝`C:/Users/YF/AppData/Local/Temp/opencode/qa-moyu-r07-20261124-1748`；`<REL>`＝`C:/Users/YF/AppData/Local/Temp/opencode/moyu-reader-complete-qa-20261124`。
- 安装使用明确新版`<REL>/MoyuReader2QA_0.2.0_source-modal-r14-20261125-setup.exe`（5486401字节），`/S /D=<REL>/installed`；启动`<REL>/installed/moyu-reader-v2.exe`（20496896字节、MoyuReader2QA 0.2.0），工具`run-installed.ps1 -Run final -Round 14`。
- identifier `com.moyu.reader2.qa.r07202611241748`；原生产profile `C:/Users/YF/AppData/Local/<identifier>/EBWebView`、DB `C:/Users/YF/AppData/Roaming/<identifier>/moyu_reader.db`。原4本/14源现场、r14安装和材料保留，未清库/回滚，未碰正式数据、原232源或根目录旧exe。
- 本机记录：`r14-runtime.json`、`r14-new-install.json`、`r14-initial-qa.json`、`r14-01b-prepare-modal.json`及临时原生工具`r14-native.ps1`；不自动公开完整库/profile。

## 安全收尾

**13:39:30已停止本轮QA应用PID 28760及其8个明确归属的子进程，残留0，1420/9326监听0。** 按记录的路径和创建时间核对身份后停止，没有追加业务点击；见`<QA>/r14-final-stop.json`。本轮未启动dev、测试服务器或调试launcher。未提交/推送；此后暂停业务操作，等待用户恢复指令。
