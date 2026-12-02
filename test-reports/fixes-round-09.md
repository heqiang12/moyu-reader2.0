# 第九轮换源失败保护修复（主代理）

2026-11-24，基底 `handoff/qa-20261124` / `f0b7be3`。延续第八轮预览及本地位置迁移修复；第九轮QA已停止后才修改业务源码。**自动验证通过，真实双站与最终安装候选仍需接续，不能宣称全部验收通过。**

## 修复范围

- `BookDetailPage.tsx`：先取得目标目录，失败或空目录不切换预览/在架书、不迁移位置；成功后直接使用该目录，不再在提交后重新发起目录请求。
- `commands.rs::change_book_source()` 改为异步，先取得并校验目标目录，错误直接返回，保护直接IPC调用；参数名、返回类型及 `lib.rs` 注册不变。
- `db.rs::change_book_source()`：目标目录必须已缓存且含当前章节索引；在事务内确认原书存在后才改地址，同时更新目标总章数、当前章标题。保留目标目录，清理旧地址的缓存；同地址不删除目录，目标地址冲突回滚保护两本书。
- 延用第八轮客户端进度迁移：只在成功回执后迁移、失败保留原数据。没有改DB表结构、正式identifier、根目录exe或新增未开放功能。

## 验证结果

- 原组件回归在修复前确实失败：目标目录请求失败时仍提交一次换源，原书地址已改写。
- `npm.cmd test` **20/20通过**：含失败/空目录保护、成功目录复用，以及此前预览候选/入架与位置迁移回归。
- `npx.cmd --no-install tsc --noEmit`、`git diff --check` 通过。
- `cargo test --manifest-path src-tauri/Cargo.toml --lib --test integration_tests --locked --offline -- --skip test_fetch_1335_json --skip test_real_world_sources_parsing`：**Rust单元16/16、内嵌HTML集成1/1通过**。新增覆盖缺目录、空目录、目标缺当前索引、成功更新元数据、旧缓存清理、同地址及两本书冲突保护；明确跳过外网/外部夹具两项。
- 20:35最终隔离QA候选构建成功：前端生产资源 `index-i18SZqWI.js`，NSIS `src-tauri/target/release/bundle/nsis/MoyuReader2QA_0.2.0_x64-setup.exe`（4702036字节）。主exe/安装包的 `ProductName=MoyuReader2QA`、`ProductVersion=FileVersion=0.2.0` 已实际检查；安装/覆盖更新结果待QA，不把构建成功当安装验收通过。

## 真实接续与限制

QA继续第十轮未测阅读/旧格式/原生窗口及最终release安装，复用第九轮搜索和第七/八轮不受本次改动影响的通过项。TC-26真实双站正常预览/在架换源及TC-50真实外部正文失败仍由QA实际建立前提，自动用例不替代它们。

换源仍按现有章节索引定位；目标缺索引时安全拒绝，不自动猜章。两站目录顺序/正文分段不同是否对应同一内容仍须真实对照，不把整数/比例保留冒称精确内容对齐；未做新的章节标题匹配算法。
