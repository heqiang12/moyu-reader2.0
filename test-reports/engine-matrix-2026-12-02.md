# 自研引擎书源实测清单（2026-12-02）

## 结论

- 引擎搜索实测 388 源：有结果 112、无结果 39、失败 154、超时 83。
- 分类实测 267 源：有结果 78、无结果 38、失败 97、超时 53、无分类 1。
- 可用（搜索或分类至少一处请求/解析成功，含本次关键词无结果）168 源；不可用 220 源；未测 0 源。
- 可用源里有结果 137 源，其余 31 源本次关键词或分类未匹配到书。
- 对照 legado 基线（有结果 112、无结果 34、失败 242）：引擎多 11 源、少 6 源。
- 测试关键词「斗罗大陆」，分类取每个源第一个可用地址。测试为临时内存库 + 正式库导出书源，未改动正式数据。
- 失败/超时以站点侧为主：抽样复测时「笔趣读」「存书啦」「黄区」等会在失败与无结果之间波动，同一书源多次结果不完全稳定。

不可用原因分布：站点不可达 120、站点超时 80、书源缺少 JS 变量 8、需要 WebView 7、规则/脚本错误 4、需要 XPath 1

## 可用书源

| 书源 | 分组 | 搜索 | 分类 | 搜索样例 |
| --- | --- | --- | --- | --- |
| PO18文学 | H | 有结果 13 本 | 有结果 20 本 | 鏂楃綏澶ч檰3榫欑帇浼犺、鎴戣涓烘枟缃楀ぇ闄嗗枩娆㈠弽濂楄矾、[鏂楃綏澶ч檰鍚屼汉] 缈庢竻、[鏂楃綏澶ч檰鍚屼汉] 涓庣繋鍚屽湪、绌夸功绌挎垚浜嗘煶浜岄緳 |
| PO18文学 | H | 有结果 13 本 | 有结果 30 本 | 斗罗大陆 3龙王传说、我认为 斗罗大陆 喜欢反套路、[ 斗罗大陆 同人] 翎清、[ 斗罗大陆 同人] 与翎同在、穿书穿成了柳二龙和情敌he了[ 斗罗大陆 ] |
| PO18文学 | H | 超时 | 无结果 |  |
| PO5 | H | 有结果 14 本 | 无结果 | 斗罗 ：邪宗肆虐，从双飞千仞雪与朱竹清开始、斗罗 大陆 修炼‌‍‍纯‎肉‎、【总攻】起点男主都爱我、斗罗 大陆 之极限后宫、综漫总受np：绑定‌‎‌性‎‌‍爱‎ |
| PO文屋 | H | 超时 | 有结果 10 本 |  |
| 名熹小说 | H | 有结果 65 本 | 有结果 10 本 | 斗罗大陆之凌天神、斗罗大陆3龙王传说、我认为斗罗大陆喜欢反套路、[斗罗大陆同人] 翎清、[斗罗大陆同人] 与翎同在 |
| 夜书吧 | H | 有结果 12 本 | 有结果 30 本 | 斗罗大陆 3龙王传说、我认为 斗罗大陆 喜欢反套路、[ 斗罗大陆 同人] 翎清、[ 斗罗大陆 同人] 与翎同在、穿书穿成了柳二龙和情敌he了[ 斗罗大陆 ] |
| 月色书屋 | H | 有结果 10 本 | 无结果 | 【 斗罗 大陆 同人】舞儿、【 斗罗 大陆 同人】生死相随、[ 斗罗 大陆 ]双生魂、[ 斗罗 大陆 ]酒剑仙、斗罗 大陆 IV终极 斗罗 |
| 爱腐文 | H | 有结果 3 本 | 无结果 | [ 斗罗大陆 ]暗烨、（斗罗同人）在 斗罗大陆 养崽的日子/在异世界养崽的日子、斗罗大陆 之玥舞 |
| 肉文NP | H | 有结果 20 本 | 无结果 | 斗罗大陆3龙王传说、我认为斗罗大陆喜欢反套路、[斗罗大陆同人] 翎清、[斗罗大陆同人] 与翎同在、穿书穿成了柳二龙和情敌he了[斗罗大陆] |
| 蓝海搜书 | H | 有结果 3 本 | 有结果 12 本 | 斗罗大陆之第一巅峰斗罗、斗罗大陆之开局成为绝世斗罗、斗罗大陆外传斗罗世界 |
| 黄区 | H+SP | 有结果 10 本 | 无结果 | 【3D】VAMRA《斗罗大陆》千仞雪.比比东、斗罗大陆-小舞骑奸、【3D】VAM《斗罗大陆》阿银.小舞、斗罗大陆 燃情更衣室2、VAM 斗罗大陆 千仞雪【上】 |
| PO18全书 | H,小说 | 有结果 13 本 | 有结果 20 本 | 鏂楃綏澶ч檰3榫欑帇浼犺、鎴戣涓烘枟缃楀ぇ闄嗗枩娆㈠弽濂楄矾、[鏂楃綏澶ч檰鍚屼汉] 缈庢竻、[鏂楃綏澶ч檰鍚屼汉] 涓庣繋鍚屽湪、绌夸功绌挎垚浜嗘煶浜岄緳 |
| 久久小说 | H,小说 | 无结果 | 未测 |  |
| 笔趣阁 | H,小说 | 超时 | 无结果 |  |
| 耽美小说 | H,小说 | 有结果 20 本 | 无结果 | 斗罗大陆3龙王传说、我认为斗罗大陆喜欢反套路、[斗罗大陆同人] 翎清、[斗罗大陆同人] 与翎同在、穿书穿成了柳二龙和情敌he了[斗罗大陆] |
| ️BL书阁️ | H,小说 | 有结果 12 本 | 无结果 | 斗罗大陆 3龙王传说、我认为 斗罗大陆 喜欢反套路、[ 斗罗大陆 同人] 翎清、[ 斗罗大陆 同人] 与翎同在、穿书穿成了柳二龙和情敌he了[ 斗罗大陆 ] |
| 优质粉鲍 | HSP | 有结果 34 本 | 有结果 50 本 | 水果派25080113D斗罗女神全程骚话挨操国漫崛起就在今天斗罗大陆3D动画中文淫荡动漫、【3D动画】斗罗大陆阿银的情趣性爱、3D斗罗大陆调教SM骚母狗宁荣、V |
| 花都动漫 | HSP | 失败 | 无结果 |  |
| 荔枝短剧 | HSP | 无结果 | 有结果 24 本 |  |
| 33文学 | 小说 | 有结果 5 本 | 无结果 | 斗罗大陆，但肝帝种田模拟器、斗罗大陆，但肝帝模拟器、[斗罗大陆同人]斗罗之男主他有两个爹、在斗罗大陆当富二代的日子、在斗罗大陆养崽的日子 |
| 一个阅读 | 小说 | 失败 | 无结果 |  |
| 久久小说 | 小说 | 有结果 1 本 | 有结果 10 本 | 斗罗大陆 |
| 久久小说 | 小说 | 无结果 | 未测 |  |
| 乐读小说 | 小说 | 有结果 10 本 | 有结果 20 本 | 都市相师、最强狂者 、至尊武帝、冷面君王：嗜宠鬼医王妃、丑妃撩人：王爷请接招 |
| 乐读小说 | 小说 | 有结果 10 本 | 有结果 20 本 | 逍遥仙尊在花都、混沌战尊、毒尊天下、都市透视武神、逆天神眼 |
| 九九藏书 | 小说 | 有结果 5 本 | 有结果 25 本 | 斗罗大陆II绝世唐门、斗罗大陆III龙王传说、斗罗大陆外传神界传说、斗罗大陆、斗罗大陆 |
| 五八书阁 | 小说 | 有结果 100 本 | 有结果 12 本 | 斗罗大陆、斗罗大陆IV终极斗罗、斗罗大陆之玉龙斗罗、斗罗大陆里的齐天斗罗、斗罗大陆：假如斗罗有反转 |
| 传奇中文 | 小说 | 无结果 | 有结果 10 本 |  |
| 克苏鲁公社 | 小说 | 无结果 | 无结果 |  |
| 全免小说 | 小说 | 有结果 10 本 | 有结果 9 本 | 斗罗大陆、斗罗大陆II绝世唐门、斗罗：我被比比东全大陆苦寻十年、斗罗：无双剑仙！、斗罗：人在遮天，被斗罗直播了 |
| 全本小说 | 小说 | 有结果 48 本 | 有结果 12 本 | 斗罗大陆、斗罗大陆之七怪之子、斗罗大陆3龙的传奇、斗罗大陆之亡者幻境、斗罗大陆之七怪之子 |
| 八零小说 | 小说 | 有结果 100 本 | 有结果 20 本 | 斗罗大陆、斗罗大陆之玉龙斗罗、斗罗大陆之灵柩斗罗、斗罗大陆外传斗罗世界、斗罗大陆4终极斗罗 |
| 凡人小说 | 小说 | 有结果 10 本 | 未测 | 荒岛女儿国、超次元万界最强公会、从超神学院开始、向往的生活之超神萌娃、带着空间到女尊 |
| 多看阅读 | 小说 | 有结果 10 本 | 未测 | 斗罗大陆、圣植大陆、行之大陆、斗灵大陆、力神大陆 |
| 夜伴书屋 | 小说 | 有结果 8 本 | 失败 | 斗罗大陆（斗罗大陆原著小说）、斗罗大陆外传神界传说、斗罗大陆外传唐门英雄传（终极斗罗前传）、斗罗大陆II绝世唐门、斗罗大陆3：龙王传说 |
| 天下书盟 | 小说 | 无结果 | 未测 |  |
| 奇塔小说 | 小说 | 有结果 50 本 | 未测 | 斗罗大陆、斗罗大陆4终极斗罗、斗罗大陆之灵柩斗罗、斗罗大陆外传斗罗世界、斗罗大陆之玉龙斗罗 |
| 存书啦 | 小说 | 无结果 | 无结果 |  |
| 小红书 | 小说 | 有结果 14 本 | 无结果 | 斗罗 大陆 修炼‍纯‎肉‌‎、斗罗 大陆 之极限后宫、斗罗 ：邪宗肆虐，从双飞千仞雪与朱竹清开始、【总攻】起点男主都爱我、斗罗 之天使乱凡尘 |
| 少年梦 | 小说 | 有结果 1 本 | 未测 | 绝世唐门之剑临天下 |
| 年代小说 | 小说 | 有结果 50 本 | 无结果 | 斗罗大陆、斗罗大陆4终极斗罗、斗罗大陆外传斗罗世界、斗罗大陆之战无双、斗罗大陆炎帝重生 |
| 废纸文学 | 小说 | 有结果 18 本 | 无结果 | 《传承淫神技能后穿越到 斗罗 大陆 世界》第二部/男主在穿越到 斗罗 大陆 一个月后，早上醒来发现自己竟失去了特殊能力，并且丢失了魂力，内心发生了微妙的转变.. |
| 得奇小说网 | 小说 | 无结果 | 未测 |  |
| 快眼看书 | 小说 | 有结果 100 本 | 未测 | 斗罗大陆、斗罗大陆之雷霆斗罗、斗罗大陆外传斗罗世界、斗罗大陆4终极斗罗、斗罗大陆之灵柩斗罗 |
| 恩京的书房 | 小说 | 有结果 1 本 | 未测 | 斗罗大陆（全14卷） |
| 悦读小说 | 小说 | 有结果 1 本 | 无结果 | 斗罗大陆之龙王穿越 |
| 我是盐神 | 小说 | 失败 | 无结果 |  |
| 新龙小说 | 小说 | 有结果 18 本 | 有结果 13 本 | 斗罗 大陆 修炼‎‌‍纯‎肉‍‍‌、斗罗 大陆 之极限后宫、斗罗 ：邪宗肆虐，从双飞千仞雪与朱竹清开始、【 斗罗 大陆 同人】千影、斗罗 之天使乱凡尘 |
| 无极书院 | 小说 | 有结果 100 本 | 有结果 12 本 | 斗罗大陆、斗罗大陆IV终极斗罗、斗罗大陆之玉龙斗罗、斗罗大陆之极限、斗罗大陆炎帝重生 |
| 望书阁网 | 小说 | 有结果 100 本 | 无结果 | 斗罗大陆、斗罗大陆4终极斗罗、斗罗大陆之精灵斗罗、斗罗大陆外传斗罗世界、斗罗大陆之玉龙斗罗 |
| 梦想文学 | 小说 | 有结果 50 本 | 未测 | 斗罗大陆、斗罗大陆之、斗罗大陆之修罗大陆、同人斗罗大陆、斗罗大陆IV终极斗罗 |
| 梧桐中文 | 小说 | 有结果 10 本 | 未测 | 北迁、奋斗者、北斗 星辰、鹿 鹿 有为、人类 落日 |
| 淘小说 | 小说 | 有结果 20 本 | 有结果 20 本 | 斗罗大陆、斗罗大陆II绝世唐门、斗罗：我被比比东全大陆苦寻十年、斗罗：无双剑仙！、斗罗：人在遮天，被斗罗直播了 |
| 瀚海书阁 | 小说 | 有结果 9 本 | 未测 | 斗罗大陆的原神、斗罗大陆之开局签到焰灵姬、斗罗大陆之开局奴役比比东、斗罗大陆外传史莱克天团、斗罗大陆3龙王传说 |
| 灵猫小说 | 小说 | 有结果 3 本 | 无结果 | 重生斗罗：开局觉醒双武魂、重生后，我万年魂环免费卖1、斗罗大陆之重归神王 |
| 灵猫小说 | 小说 | 有结果 3 本 | 无结果 | 重生斗罗：开局觉醒双武魂、重生后，我万年魂环免费卖1、斗罗大陆之重归神王 |
| 爱看小说 | 小说 | 有结果 113 本 | 有结果 20 本 | 你好，你老公现在已经是我老婆了、祝你好运、你好，我朋友去世了、你好，大贤良师了解一下、你好，是妈妈[星际] |
| 画涯爱子 | 小说 | 无结果 | 未测 |  |
| 番茄小说 | 小说 | 有结果 10 本 | 无结果 | 斗罗大陆唐三拜师、斗罗大陆之凤凰斗罗马红俊、斗罗大陆之幽冥斗罗朱竹清、斗罗大陆之鬼斗罗鬼魅、斗罗大陆之白虎斗罗戴沐白 |
| 疯读小说 | 小说 | 有结果 2 本 | 无结果 | 三国演义、斗仙归来 |
| 盗墓笔记 | 小说 | 失败 | 有结果 11 本 |  |
| 磨铁中文 | 小说 | 无结果 | 有结果 10 本 |  |
| 穿越小说 | 小说 | 有结果 100 本 | 有结果 15 本 | 斗罗大陆、斗罗大陆4终极斗罗、斗罗大陆之灵柩斗罗、斗罗大陆外传斗罗世界、斗罗大陆之玉龙斗罗 |
| 笔趣阁 | 小说 | 有结果 12 本 | 有结果 10 本 | 宇宙职业选手、顶流和影帝又背着镜头亲亲了、被迫嫁给S级Alpha之后、穿成阴郁偶像后我成了万人迷、反派如何正确占有主角 |
| 米读小说 | 小说 | 有结果 9 本 | 有结果 10 本 | 全科医师、外科艺术家、姜女贵不可言、我可以进入游戏、我可以下载一切 |
| 米读看书 | 小说 | 有结果 10 本 | 未测 | 斗罗大陆、舌尖上的斗罗大陆、斗罗大陆：模拟斗三，专坑唐三、斗罗大陆之天机系统、斗罗大陆之纵横捭阖 |
| 红薯小说 | 小说 | 有结果 10 本 | 有结果 30 本 | 斗罗大陆之纵横天下、斗罗：左手定乾坤、我为二次元送快递、超强战神系统、魂道邪尊 |
| 经致文学 | 小说 | 无结果 | 未测 |  |
| 茄子免费小说 | 小说 | 有结果 10 本 | 未测 | 斗罗大陆V重生唐三、斗罗大陆、斗罗：从圣魂村开始签到、斗罗大陆II绝世唐门、舌尖上的斗罗大陆 |
| 言情小说 | 小说 | 有结果 10 本 | 未测 | 斗罗大陆、斗罗大陆 II绝世唐门、斗罗大陆 III龙王传说、斗罗：炎帝徒弟勇闯 斗罗大陆、斗罗大陆 V重生唐三 |
| 轻小说 | 小说 | 有结果 98 本 | 有结果 99 本 | 一週一次買同學的那些事～兩個人的時間，藉口的五千元～、放課後的百物語、汝為吾之騎士、異世界一擊無雙姐姐、義妹生活 |
| 连城读书 | 小说 | 有结果 20 本 | 未测 | 斗罗大陆之我是一只狐猫、机器人穿越斗罗大陆、斗罗之琵琶弦音、斗罗大陆之修灵之恋、斗罗大陆续之三舞羁绊 |
| 逐浪小说 | 小说 | 无结果 | 未测 |  |
| 酷我小说 | 小说 | 有结果 5 本 | 未测 | 斗罗大陆、斗罗大陆II绝世唐门、斗罗大陆龙神的游戏、斗罗大陆之帝炎、舌尖上的斗罗大陆 |
| 阅友小说 | 小说 | 有结果 5 本 | 失败 | 斗罗大陆之王者归来、神魂大陆、逆天狂妃飒爆全大陆、斗战圣魔、神婿罗峰 |
| 零点看书 | 小说 | 有结果 50 本 | 失败 | 斗罗大陆、斗罗大陆之修罗大陆、同人斗罗大陆、斗罗大陆之、斗罗大陆之龙枪斗罗 |
| 顶点小说 | 小说 | 有结果 50 本 | 无结果 | 斗罗大陆、斗罗大陆外传斗罗世界、斗罗大陆之灵柩斗罗、斗罗大陆4终极斗罗、斗罗大陆之玉龙斗罗 |
| ️圣墟小说 | 小说 | 有结果 100 本 | 有结果 15 本 |  斗罗大陆 、 斗罗大陆4终极斗罗 、 斗罗大陆之灵柩斗罗 、 斗罗大陆外传斗罗世界 、 斗罗大陆之战无双  |
| VT直播 | 直播 | 无结果 | 失败 |  |
| 86读书 | 离散风 | 有结果 9 本 | 有结果 18 本 | 斗罗大陆{ ,无错、斗罗大陆3龙王传说、斗罗大陆、斗罗大陆II绝世唐门、斗罗大陆之亡者幻境 |
| ryw笔趣阁78 | 离散风 | 有结果 11 本 | 未测 | 斗罗大陆之玥舞、斗罗大陆，普通魂师的逆袭、斗罗大陆之我是秦明、斗罗大陆：青龙诛邪，麒麟镇世、斗罗大陆三昊天舞麟 |
| 七猫小说（优+） | 离散风 | 有结果 10 本 | 失败 | 斗罗大陆、斗罗：从圣魂村开始签到、舌尖上的斗罗大陆、从斗罗大陆开始的赤龙帝、斗罗大陆II绝世唐门 |
| 七猫小说（优+） | 离散风 | 有结果 10 本 | 失败 | 斗罗大陆、斗罗：从圣魂村开始签到、舌尖上的斗罗大陆、从斗罗大陆开始的赤龙帝、斗罗大陆II绝世唐门 |
| 七猫小说（优） | 离散风 | 有结果 10 本 | 失败 | 斗罗大陆、斗罗：从圣魂村开始签到、舌尖上的斗罗大陆、从斗罗大陆开始的赤龙帝、斗罗大陆II绝世唐门 |
| 七百小说（优+） | 离散风 | 失败 | 无结果 |  |
| 万相书城 | 离散风 | 有结果 8 本 | 有结果 9 本 | 斗罗大陆（斗罗大陆原著小说）、斗罗大陆外传神界传说、斗罗大陆II绝世唐门、斗罗大陆3：龙王传说、斗罗大陆外传唐门英雄传（终极斗罗前传） |
| 三七小说（优+） | 离散风 | 失败 | 无结果 |  |
| 中华典藏（优+） | 离散风 | 无结果 | 有结果 25 本 |  |
| 中华诗词（优） | 离散风 | 无结果 | 有结果 180 本 |  |
| 中文看书（优） | 离散风 | 无结果 | 失败 |  |
| 乡土小说 | 离散风 | 有结果 1 本 | 有结果 25 本 | 斗罗大陆之绝影斗罗 |
| 书城网络 | 离散风 | 有结果 20 本 | 有结果 20 本 | 斗罗大陆、斗罗大陆III龙王传说、斗罗大陆IV终极斗罗、斗罗大陆II绝世唐门、斗罗大陆V重生唐三 |
| 二八看书（优++） | 离散风 | 无结果 | 无结果 |  |
| 五二书库 | 离散风 | 有结果 40 本 | 未测 | [ 斗罗 大陆 同人] 暗烨、 斗罗 之清墨gl、[ 斗罗 大陆 同人] 翎清、 斗罗 大陆 4终极 斗罗 、[ 斗罗 同人]从 斗罗 开始打卡(上) |
| 五六中文 | 离散风 | 失败 | 有结果 10 本 |  |
| 免费小说 | 离散风 | 无结果 | 未测 |  |
| 全免小说 | 离散风 | 有结果 10 本 | 有结果 9 本 | 斗罗大陆、斗罗大陆II绝世唐门、斗罗：我被比比东全大陆苦寻十年、斗罗：无双剑仙！、斗罗：人在遮天，被斗罗直播了 |
| 全本小说 | 离散风 | 有结果 48 本 | 有结果 12 本 | 斗罗大陆、斗罗大陆之七怪之子、斗罗大陆3龙的传奇、斗罗大陆之亡者幻境、斗罗大陆之七怪之子 |
| 全本小说 | 离散风 | 有结果 20 本 | 有结果 10 本 | 念往昔：青春时代的演出、农女翻天：为宝宝谋个爹、农家甜妻，不想当王妃、重登巅峰之无尽王权、驱三师 |
| 八零小说（优++） | 离散风 | 无结果 | 有结果 20 本 |  |
| 八零阅读（导入） | 离散风 | 无结果 | 有结果 10 本 |  |
| 冷冷文学 | 离散风 | 有结果 18 本 | 有结果 13 本 | 斗罗 大陆 血瞳罗刹、斗罗 之魔影师、从 斗罗 开始打卡、斗罗 之魔君、斗罗 大陆 之绝影 斗罗 |
| 刺猬猫 | 离散风 | 无结果 | 无结果 |  |
| 双语小说（优） | 离散风 | 无结果 | 未测 |  |
| 圣墟小说 | 离散风 | 无结果 | 有结果 15 本 |  |
| 多看阅读🎃 | 离散风 | 有结果 10 本 | 无结果 | 斗罗大陆、圣植大陆、行之大陆、斗灵大陆、力神大陆 |
| 太极小说（优++） | 离散风 | 无结果 | 无结果 |  |
| 宜搜小说🎃 | 离散风 | 有结果 20 本 | 有结果 18 本 | 斗魂大陆之神之子、斗武大陆：武神传人、神魂大陆、气灵大陆、魔影大陆 |
| 小说 | 离散风 | 有结果 50 本 | 未测 | 斗罗大陆、斗罗大陆之玉龙斗罗、斗罗大陆外传斗罗世界、斗罗大陆IV终极斗罗、斗罗大陆之战无双 |
| 小说阅读网 | 离散风 | 有结果 10 本 | 有结果 18 本 | 斗罗大陆、斗罗大陆 II绝世唐门、斗罗大陆 III龙王传说、斗罗：炎帝徒弟勇闯 斗罗大陆、斗罗大陆 V重生唐三 |
| 就去看网 | 离散风 | 失败 | 有结果 25 本 |  |
| 年代小说 | 离散风 | 有结果 50 本 | 有结果 30 本 | 斗罗大陆、斗罗大陆4终极斗罗、斗罗大陆外传斗罗世界、斗罗大陆之战无双、斗罗大陆炎帝重生 |
| 开心文学网 | 离散风 | 有结果 15 本 | 未测 | 穿越斗罗大陆之雷神传、斗罗大陆、斗罗大陆之七怪后代、斗罗大陆第三部、斗罗大陆新编 |
| 得间小说 | 离散风 | 无结果 | 有结果 24 本 |  |
| 快眼看书 | 离散风 | 有结果 100 本 | 未测 | 斗罗大陆、斗罗大陆之雷霆斗罗、斗罗大陆外传斗罗世界、斗罗大陆4终极斗罗、斗罗大陆之灵柩斗罗 |
| 快眼看书🎃#2 | 离散风 | 有结果 100 本 | 有结果 15 本 | 斗罗大陆、斗罗大陆之雷霆斗罗、斗罗大陆外传斗罗世界、斗罗大陆4终极斗罗、斗罗大陆之灵柩斗罗 |
| 手机小说 | 离散风 | 失败 | 无结果 |  |
| 找故事网 | 离散风 | 失败 | 有结果 10 本 |  |
| 抖音小说 | 离散风 | 失败 | 有结果 10 本 |  |
| 木叶小说 | 离散风 | 无结果 | 未测 |  |
| 梧桐中文 | 离散风 | 有结果 10 本 | 有结果 15 本 | 北迁、奋斗者、北斗 星辰、鹿 鹿 有为、人类 落日 |
| 次元小说（优） | 离散风 | 无结果 | 无结果 |  |
| 殓师灵异（优） | 离散风 | 有结果 100 本 | 未测 | 斗罗大陆、斗罗大陆IV终极斗罗、斗罗大陆之玉龙斗罗、斗罗大陆外传斗罗世界、斗罗大陆之灵柩斗罗 |
| 爱久小说（优） | 离散风 | 无结果 | 失败 |  |
| 爱尚小说网 | 离散风 | 有结果 5 本 | 未测 | 斗罗大陆、斗罗大陆 外传神界传说、斗罗大陆 II绝世唐门 (请搜索绝世唐门)、斗罗大陆 之封锁苍穹、斗罗大陆 3龙王传说 |
| 爱尚小说（优） | 离散风 | 有结果 5 本 | 未测 | 斗罗大陆、斗罗大陆 外传神界传说、斗罗大陆 II绝世唐门 (请搜索绝世唐门)、斗罗大陆 之封锁苍穹、斗罗大陆 3龙王传说 |
| 爱推书君 | 离散风 | 有结果 50 本 | 有结果 10 本 | 斗罗大陆、斗罗大陆Z、斗罗大陆I、横推斗罗大陆、斗罗大陆期阳 |
| 爱看书网 | 离散风 | 有结果 20 本 | 有结果 20 本 | 斗萝大陆、斗破大陆、斗武大陆：武神传人、剑灵大陆之剑斗苍穹、大陆赞歌 |
| 爱看书网 | 离散风 | 有结果 20 本 | 有结果 20 本 | 斗萝大陆、斗破大陆、斗武大陆：武神传人、剑灵大陆之剑斗苍穹、大陆赞歌 |
| 独步小说 | 离散风 | 有结果 13 本 | 有结果 10 本 | 《斗罗大陆IV终极斗罗（斗罗大陆4终极斗罗）》、《斗罗大陆》、《斗罗大陆II绝世唐门（斗罗大陆2绝世唐门）》、《斗罗大陆III龙王传说（斗罗大陆3龙王传说）》、 |
| 猫九小说 | 离散风 | 有结果 18 本 | 未测 | 小团体全部双标？不奉陪了！、死在平安夜的白雪公主、谁说我要攻略偏心父母、全家逼我认错，领导直接杀进族谱、她在荒漠花开 |
| 猫眼看书（优++） | 离散风 | 无结果 | 无结果 |  |
| 玄幻文学 | 离散风 | 无结果 | 有结果 20 本 |  |
| 疯读小说🎃 | 离散风 | 有结果 2 本 | 有结果 10 本 | 三国演义、斗仙归来 |
| 磨铁中文 | 离散风 | 无结果 | 有结果 19 本 |  |
| 稻草人书屋🎃 | 离散风 | 有结果 8 本 | 有结果 10 本 | 斗罗大陆V重生唐三、斗罗大陆外传斗罗世界、斗罗大陆外传神界传说、斗罗大陆外传唐门英雄传（终极斗罗前传）、斗罗大陆II绝世唐门 |
| 笔仙阁 | 离散风 | 有结果 2 本 | 有结果 20 本 | 我在斗罗大陆养妖兽，震惊古月娜、舌尖上的斗罗大陆 |
| 笔趣读 | 离散风 | 无结果 | 无结果 |  |
| 笔趣阁 | 离散风 | 无结果 | 无结果 |  |
| 笔趣阁 | 离散风 | 无结果 | 有结果 10 本 |  |
| 笔趣阁⑬③ | 离散风 | 失败 | 有结果 30 本 |  |
| 笔迷读书（发现） | 离散风 | 有结果 30 本 | 有结果 30 本 | 斗罗大陆的jojo替身使者、斗罗大陆之我是千仞雪的女儿、斗罗大陆之史莱克七怪的成神之路、斗罗大陆2绝世唐门、究极传导恐兽屹立在斗罗大陆之上 |
| 米读小说 | 离散风 | 有结果 9 本 | 有结果 10 本 | 全科医师、外科艺术家、姜女贵不可言、我可以进入游戏、我可以下载一切 |
| 精华书阁 | 离散风 | 有结果 20 本 | 有结果 20 本 | 斗罗大陆之冰王复苏、斗罗大陆之刘小枭传说、究极传导恐兽屹立在斗罗大陆之上、斗罗大陆5重生霍雨浩、斗罗大陆之基多拉降临 |
| 纵横中文网 | 离散风 | 有结果 1 本 | 有结果 20 本 | <font color="RED">斗罗大陆</font>V重生唐三 |
| 绿江小说 | 离散风 | 无结果 | 无结果 |  |
| 若初文学 | 离散风 | 无结果 | 有结果 50 本 |  |
| 若夏网网 | 离散风 | 有结果 20 本 | 未测 | 七神大陆、我的高冷女总裁、龙婿狂兵、我是路人甲、且剥罗衣 |
| 菜小说网 | 离散风 | 失败 | 有结果 30 本 |  |
| 菠萝包 | 离散风 | 有结果 24 本 | 有结果 20 本 | 斗罗大陆之麒麟、斗罗大陆之律者世界、斗罗大陆之重回万年、斗罗大陆1赤鸢降临、斗罗大陆之白泽 |
| 落霞小说 | 离散风 | 有结果 5 本 | 有结果 25 本 | 斗罗大陆II绝世唐门、斗罗大陆III龙王传说、斗罗大陆外传神界传说、斗罗大陆、斗罗大陆 |
| 西瓜小说（优） | 离散风 | 有结果 15 本 | 无结果 | 绝世道祖、斗灵大陆、斗罗大陆Ⅴ：穿成武魂殿背后大佬、斗罗元尊、从斗罗大陆觉醒双生武魂开始无敌 |
| 话本小说🥉 | 离散风 | 无结果 | 有结果 20 本 |  |
| 豆瓣阅读 | 离散风 | 有结果 9 本 | 失败 | 穿越斗罗：九宝有名晚晚、斗罗大陆胡列娜最爱、荔枝系统、斗罗大陆之剑凰临世、重生斗罗：我只想搞生产，你们却在打打杀杀 |
| 连城读书 | 离散风 | 有结果 20 本 | 未测 | 斗罗大陆之我是一只狐猫、机器人穿越斗罗大陆、斗罗之琵琶弦音、斗罗大陆之修灵之恋、斗罗大陆续之三舞羁绊 |
| 追光阅读 | 离散风 | 无结果 | 有结果 120 本 |  |
| 酷匠阅读 | 离散风 | 无结果 | 有结果 10 本 |  |
| 闪舞小说 | 离散风 | 失败 | 有结果 20 本 |  |
| 阅读助手（优+++） | 离散风 | 有结果 10 本 | 失败 | 斗罗大陆、斗罗：从圣魂村开始签到、舌尖上的斗罗大陆、从斗罗大陆开始的赤龙帝、斗罗大陆II绝世唐门 |
| 随心看吧 | 离散风 | 有结果 5 本 | 未测 | 斗罗大陆之王者归来、神魂大陆、逆天狂妃飒爆全大陆、斗战圣魔、神婿罗峰 |
| 露露书屋 | 离散风 | 有结果 6 本 | 失败 | 豪乳老师刘艳、女神攻略调教手册、情花孽、穿越伊始将异母姐姐调教成性奴、翁媳乱情 |
| 音乐-网易2 | 离散风 | 有结果 100 本 | 有结果 35 本 | 斗罗大陆、斗罗大陆片尾曲 不舍、一梦繁唐、破茧（斗罗大陆）、风舞《斗罗大陆片尾曲》（Cover：Movement Music Productions） |
| 顶点小说 | 离散风 | 有结果 50 本 | 未测 | 斗罗大陆、斗罗大陆外传斗罗世界、斗罗大陆之灵柩斗罗、斗罗大陆4终极斗罗、斗罗大陆之玉龙斗罗 |
| 风扇枕说（日+） | 离散风 | 有结果 19 本 | 未测 | 芸術家を目指す土属性使い、何故か軍事顧問にされる。、名無しの俺が七層の冥界樹迷宮をクリアするたび、救った人の記憶から俺だけ消えるらしい、愛され妖精姫の花咲か転生 |
| 黑岩小说① | 离散风 | 有结果 20 本 | 未测 | 七神大陆、我的高冷女总裁、龙婿狂兵、我是路人甲、且剥罗衣 |
| 🎋飞卢小说🎋 | 离散风 | 有结果 30 本 | 未测 | DNF：逗萝大陆、魂穿斗罗大陆从萝莉养成开始、原神：我在提瓦特大陆卖罐子、王者：曝光皮肤时空，震惊全大陆、逆天悟性：异火大陆加入聊天群 |
| ®️爱丽丝书屋（路三修） | 自编 | 有结果 20 本 | 有结果 20 本 | 斗罗大陆、《斗罗大陆》、斗罗大陆－海德尔凌辱小舞      小说，动漫，游戏同人文同人本里番小电影＋群1039568914、【斗罗大陆4终极斗罗R18文】蓝轩宇 |

## 不可用书源

| 书源 | 分组 | 搜索 | 分类 | 主要原因 |
| --- | --- | --- | --- | --- |
| QA源A |  | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://127.0.0.1:65030/a/search?q=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| QA源B |  | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://127.0.0.1:65030/b/search?q=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| PO18文学 | H | 超时 | 未测 | 请求超时 |
| 书耽 | H | 失败 | 失败 | 书源JavaScript执行失败: decode is not defined     at <eval> (eval_script:3:3) （JS堆内存 152626/33554432 字节） |
| 新御书屋 | H | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.xyushuwu.one/modules/article/search.php) |
| 第一版主 | H,小说 | 失败 | 未测 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [http://www.diyibanzhu.online/wap.php?action=search] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 哔哩听书 | 听书 | 失败 | 失败 | 书源JavaScript执行失败: biliSearchUrl is not defined     at <eval> (eval_script:1:1) （JS堆内存 150304/33554432 字节） |
| 番茄听书 | 听书 | 失败 | 失败 | 书源JavaScript执行失败: FQ_asearch2 is not defined     at <anonymous> (eval_script:1:298)     at <eval> (eval_script:1:506) （JS堆内存 213411/33554432 字节） |
| 56书库 | 小说 | 超时 | 未测 | 请求超时 |
| 77读书网 | 小说 | 超时 | 超时 | 请求超时 |
| 三九小说 | 小说 | 超时 | 未测 | 请求超时 |
| 三五中文 | 小说 | 失败 | 超时 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (http://www.xkushu.org/)     at <anonymous> (eval_script:72:73)     at <eval> (eval_script:1:20) （JS堆内存 149778/33554432 字 |
| 久久小说 | 小说 | 失败 | 超时 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://177.5.49.192/search7e.html) |
| 乐库小说 | 小说 | 超时 | 超时 | 请求超时 |
| 书旗小说 | 小说 | 失败 | 失败 | 书源JavaScript执行失败: SQ_searchUrl is not defined     at <anonymous> (eval_script:2:574)     at <eval> (eval_script:2:602) （JS堆内存 151934/33554432 字节） |
| 书趣阁 | 小说 | 失败 | 未测 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (http://wap.xshuquge.net/)     at <anonymous> (eval_script:72:73)     at <eval> (eval_script:1:20) （JS堆内存 149714/33554432 |
| 亿软小说 | 小说 | 超时 | 超时 | 请求超时 |
| 亿软小说 | 小说 | 失败 | 超时 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.yruan.com/modules/article/search.php?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 免费小说 | 小说 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.quanwenyuedu.io/index.php?c=xs&a=search&keywords=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 全本小说 | 小说 | 超时 | 未测 | 请求超时 |
| 八一中文 | 小说 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.bayiwxw.com/s.php) |
| 八一中文 | 小说 | 失败 | 超时 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (http://www.81shuku.info/)     at <anonymous> (eval_script:72:73)     at <eval> (eval_script:1:20) （JS堆内存 149714/33554432 |
| 八月文学 | 小说 | 超时 | 超时 | 请求超时 |
| 大帝小书库 | 小说 | 超时 | 未测 | 请求超时 |
| 女生文学 | 小说 | 超时 | 超时 | 请求超时 |
| 小刀阅读 | 小说 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.yingsx.com/cse/search?q=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&s=) |
| 就爱文学 | 小说 | 超时 | 超时 | 请求超时 |
| 平凡文学 | 小说 | 超时 | 未测 | 请求超时 |
| 平凡文学 | 小说 | 超时 | 未测 | 请求超时 |
| 得间小说 | 小说 | 失败 | 失败 | 书源JavaScript执行失败: host is not defined     at <eval> (eval_script:1:1) （JS堆内存 149698/33554432 字节） |
| 必去吧楼 | 小说 | 超时 | 未测 | 请求超时 |
| 思路客 | 小说 | 超时 | 未测 | 请求超时 |
| 悠久小说 | 小说 | 超时 | 超时 | 请求超时 |
| 手机小说 | 小说 | 超时 | 超时 | 请求超时 |
| 文学吧包 | 小说 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.wenxue88.com/#%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 文学小说 | 小说 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.wenxue88.com/#%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 文桑小说 | 小说 | 超时 | 超时 | 请求超时 |
| 无双小说 | 小说 | 超时 | 超时 | 请求超时 |
| 棉花糖 | 小说 | 失败 | 超时 | 书源JavaScript执行失败: not a function     at <eval> (eval_script:4:21) （JS堆内存 149674/33554432 字节） |
| 橘子小说 | 小说 | 超时 | 未测 | 请求超时 |
| 武道文学 | 小说 | 超时 | 超时 | 请求超时 |
| 民国奇人 | 小说 | 超时 | 未测 | 请求超时 |
| 永恒小说 | 小说 | 超时 | 失败 | 请求超时 |
| 求书网 | 小说 | 超时 | 超时 | 请求超时 |
| 点众阅读 | 小说 | 失败 | 失败 | 书源JavaScript执行失败: AES_KEY is not defined     at <eval> (eval_script:27:62) （JS堆内存 156925/33554432 字节） |
| 爱笔楼 | 小说 | 超时 | 超时 | 请求超时 |
| 猫扑中文 | 小说 | 失败 | 失败 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [https://m.aofengzw.com/page/search.html] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 玄幻阁吧 | 小说 | 超时 | 超时 | 请求超时 |
| 玄幻阁吧 | 小说 | 超时 | 超时 | 请求超时 |
| 笔下文学 | 小说 | 超时 | 未测 | 请求超时 |
| 笔下文学 | 小说 | 超时 | 未测 | 请求超时 |
| 笔趣中文 | 小说 | 超时 | 超时 | 请求超时 |
| 笔趣全家桶 | 小说 | 失败 | 未测 | 书源JavaScript执行失败: HTTP 状态异常 (403): 站点 [https://m.sdthy.net/] 请求异常，HTTP 状态码: 403 Forbidden     at <eval> (eval_script:5:15) （JS堆内存 153974/33554432 字节） |
| 笔趣阁 | 小说 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (403): 站点 [https://www.whzh-xs.cc/liebiao1/] 请求异常，HTTP 状态码: 403 Forbidden |
| 笔趣阁 | 小说 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (403): 站点 [https://m.suimeng.la/search.html] 请求异常，HTTP 状态码: 403 Forbidden |
| 笔趣阁 | 小说 | 超时 | 未测 | 请求超时 |
| 笔趣阁 | 小说 | 超时 | 未测 | 请求超时 |
| 笔趣阁 | 小说 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.biqusa.com/search.html?name=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 笔趣阁gei | 小说 | 超时 | 未测 | 请求超时 |
| 美艺言情 | 小说 | 超时 | 超时 | 请求超时 |
| 酷狗小说 | 小说 | 失败 | 失败 | 书源JavaScript执行失败: getsign is not defined     at <eval> (eval_script:3:48) （JS堆内存 150418/33554432 字节） |
| 键盘小说 | 小说 | 失败 | 超时 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (http://www.janpn.org/)     at <eval> (eval_script:3:37) （JS堆内存 149866/33554432 字节） |
| 键盘小说 | 小说 | 超时 | 未测 | 请求超时 |
| 阴阳代理 | 小说 | 超时 | 未测 | 请求超时 |
| 飘天文学 | 小说 | 失败 | 失败 | 书源需要尚未支持的XPath规则 |
| 鬼吹灯 | 小说 | 超时 | 超时 | 请求超时 |
| 鬼吹灯 | 小说 | 超时 | 超时 | 请求超时 |
| 鸟书网 | 小说 | 超时 | 超时 | 请求超时 |
| 黄易小说 | 小说 | 超时 | 超时 | 请求超时 |
| ️三叉小说 | 小说 | 失败 | 失败 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (http://m.xxxbiquge.net/)     at <eval> (eval_script:3:11) （JS堆内存 149818/33554432 字节） |
| ️唐三中文 | 小说 | 超时 | 未测 | 请求超时 |
| ️帝书阁 | 小说 | 超时 | 未测 | 请求超时 |
| ️快眼小说 | 小说 | 超时 | 超时 | 请求超时 |
| ️爱看小说️ | 小说 | 失败 | 未测 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [http://m.2kk.la/search.php] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| ️黑岩 | 小说 | 超时 | 未测 | 请求超时 |
|  搜读 | 离散风 | 超时 | 未测 | 请求超时 |
|  猪猪书网 | 离散风 | 超时 | 超时 | 请求超时 |
| 4020 | 离散风 | 超时 | 超时 | 请求超时 |
| 69书吧 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (404): 站点 [https://www.69shuba.info/ss/?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86] 请求异常，HTTP 状态码: 404 Not Found |
| 700笔趣 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://m.biquge700.com/modules/article/search.php) |
| 77书库 | 离散风 | 失败 | 超时 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (http://m.77shuku.org/)     at <anonymous> (eval_script:72:73)     at <eval> (eval_script:1:20) （JS堆内存 149794/33554432 字节 |
| 83中文S | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (404): 站点 [https://www.83zws.com/soso/] 请求异常，HTTP 状态码: 404 Not Found |
| xin笔趣阁 | 离散风 | 失败 | 失败 | 书源请求需要尚未支持的WebView脚本请求 |
| 七七读书 | 离散风 | 超时 | 超时 | 请求超时 |
| 七七读书 | 离散风 | 超时 | 超时 | 请求超时 |
| 三五文学 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.35wx.la/modules/article/search.php) |
| 三叉小说（优） | 离散风 | 失败 | 失败 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (http://m.xxxbiquge.info/)     at <eval> (eval_script:3:11) （JS堆内存 149818/33554432 字节） |
| 丫丫电子书 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (404): 站点 [http://www.shuyy8.cc/search?wd=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&page=1] 请求异常，HTTP 状态码: 404 Not Found |
| 丫电子书 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://www.xshuyaya.cc/search?wd=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&page=1) |
| 久久文学 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.99xs.net/search/) |
| 乐包阅读 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://so.27k.net/search/) |
| 九五书包 | 离散风 | 超时 | 超时 | 请求超时 |
| 书旗小说网◎辞晨◎ | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (521): 站点 [http://www.shuqi.cc/search.php?q=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&p=1] 请求异常，HTTP 状态码: 521 <unknown status code> |
| 书海网络 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://m.shuhaige.net/search.html) |
| 书海阁小说 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://m.shuhaige.tw/search.html) |
| 书趣阁吧 | 离散风 | 超时 | 未测 | 请求超时 |
| 书迷之家 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (404): 站点 [https://m.vu8o.com/search/] 请求异常，HTTP 状态码: 404 Not Found |
| 书香阁子（优+） | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.sxgread.com/s/?sword=%B6%B7%C2%DE%B4%F3%C2%BD) |
| 二三小说 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.x23us.cc/search/) |
| 云端聚合（优） | 离散风 | 失败 | 失败 | 书源JavaScript执行失败: getServerHost is not defined     at <anonymous> (eval_script:12:41)     at <eval> (eval_script:16:1) （JS堆内存 154624/33554432 字节） |
| 儿童读书（优） | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.changduzw.com/modules/article/search.php) |
| 全本同人（优） | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.qbtr.me/e/search/index.php) |
| 全本小说（优） | 离散风 | 失败 | 超时 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (http://www.xqb5.cc/)     at <eval> (eval_script:2:21) （JS堆内存 150002/33554432 字节） |
| 八一.mu | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (444): 站点 [http://m.youdian5.com/s.php] 请求异常，HTTP 状态码: 444 <unknown status code> |
| 八中文网 | 离散风 | 超时 | 未测 | 请求超时 |
| 八毛小说网 | 离散风 | 失败 | 未测 | 书源缺少searchUrl |
| 博爱书屋 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://www.bequgew.info/modules/article/search.php?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 博览群书（优） | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (521): 站点 [https://readnovelfull.com/novel-list/search?keyword=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86] 请求异常，HTTP 状态码: 521 <unknown status code> |
| 博览群书（优） | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (521): 站点 [https://readnovelfull.com/novel-list/search?keyword=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86] 请求异常，HTTP 状态码: 521 <unknown status code> |
| 去读书 | 离散风 | 超时 | 超时 | 请求超时 |
| 去读读小说网 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (521): 站点 [http://www.qududu.com/search.php?q=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&p=1] 请求异常，HTTP 状态码: 521 <unknown status code> |
| 可乐小说 | 离散风 | 失败 | 失败 | 书源JavaScript执行失败: HTTP 状态异常 (403): 站点 [https://www.kelexs.com/] 请求异常，HTTP 状态码: 403 Forbidden     at <eval> (eval_script:2:21) （JS堆内存 150042/33554432 字节） |
| 可可文学 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (403): 站点 [http://m.kekewx.com/s.php] 请求异常，HTTP 状态码: 403 Forbidden |
| 唐三中文 | 离散风 | 超时 | 未测 | 请求超时 |
| 唔爱书包 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.ishubao.org/modules/article/search.php?s=12839966820499815668&entry=1&ie=gbk&q=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 国学经典 | 离散风 | 失败 | 失败 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [https://guoxue.wunpu.com/e/search/index.php] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 圣武书屋 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.swskw.com/plus/search.php?q=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 基本中文 | 离散风 | 失败 | 未测 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [https://www.156zw.com/Search/%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 大帝小说 | 离散风 | 超时 | 未测 | 请求超时 |
| 天天书吧 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (500): 站点 [https://m.ttshu8.com/search.html] 请求异常，HTTP 状态码: 500 Internal Server Error |
| 奥尔中文（优） | 离散风 | 失败 | 无分类 | 搜索请求失败: HTTP 状态异常 (404): 站点 [https://www.83zws.com/soso/] 请求异常，HTTP 状态码: 404 Not Found |
| 小说七七 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.xs177.com/search.html) |
| 就爱文学 | 离散风 | 超时 | 未测 | 请求超时 |
| 布咕阅读 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://app.api.bgwxc.com/app/novel/searchNovelV2) |
| 幻想小说（优++） | 离散风 | 失败 | 未测 | 书源请求需要尚未支持的WebView脚本请求 |
| 悠悠文学 | 离散风 | 超时 | 超时 | 请求超时 |
| 成语读书 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.changduzw.com/modules/article/search.php) |
| 抖音小说（优） | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.douyinxs.com/search/) |
| 搜书小说 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 状态异常 (521): 站点 [http://www.soshu8.com/search.php?q=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86] 请求异常，HTTP 状态码: 521 <unknown status code> |
| 文学网吧 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.wenxue88.com/#%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 文徒小说 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 状态异常 (404): 站点 [http://www.bookfedex.com/sou.html?keywords=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86] 请求异常，HTTP 状态码: 404 Not Found |
| 新笔趣阁 | 离散风 | 失败 | 未测 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [https://www.biquges123.com/search?keyword=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&page=1] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 新笔趣阁 | 离散风 | 超时 | 超时 | 请求超时 |
| 未来天王🎃 | 离散风 | 超时 | 超时 | 请求超时 |
| 来读读破 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.laidudu.com/read/search/,%22method%22:%20%22POST%22) |
| 歌书网吧（优） | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://www.gashuw.com/modules/article/search.php?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 民国奇人 | 离散风 | 超时 | 未测 | 请求超时 |
| 泡泡中文 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (403): 站点 [https://m.paozww.com/search/] 请求异常，HTTP 状态码: 403 Forbidden |
| 源社区出品-新笔趣(vvss.net) | 离散风 | 失败 | 失败 | 书源JavaScript执行失败: not a function     at <eval> (eval_script:4:21) （JS堆内存 150218/33554432 字节） |
| 源社区出品-笔趣家 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 状态异常 (404): 站点 [https://m.ufabetulinolm7.com/search.html?keyword=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&page=1] 请求异常，HTTP 状态码: 404 Not Found |
| 溜达小说 | 离散风 | 超时 | 超时 | 请求超时 |
| 炎上书屋 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://book.zri.moe/api/book?page=1&per=8&order_by=ct&desc=true&keywords=[%22%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86%22]) |
| 燕子书屋🎃 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://m.yuzhaiwen.com/s.php) |
| 爱乐文学 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.ailewx.com/search.html) |
| 爱你中文 | 离散风 | 超时 | 未测 | 请求超时 |
| 爱奇文学 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (403): 站点 [http://m.i7wx.net/s.php] 请求异常，HTTP 状态码: 403 Forbidden |
| 爱小说网 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://www.uu234.net/search?wd=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&pn=0) |
| 爱曲小说 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://m.xbiqusa.com/SearchBook.php?keyword=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 爱电子书 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.iwurexs.net/so.html?q=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 爱看书吧 | 离散风 | 超时 | 未测 | 请求超时 |
| 爱看小说 | 离散风 | 失败 | 失败 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [http://m.2kk.la/search.php] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 爱读书网 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://www.changduba.com/modules/article/search.php?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&searchtype=articlename&submit=% |
| 玉米小说🎃 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://m.niaozhui.com/search/) |
| 番茄四合一 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://api-x.shrtxs.cn/fanqie//search?query=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&offset=0&tab_type=3) |
| 看小说网 | 离散风 | 失败 | 失败 | 书源请求需要尚未支持的WebView脚本请求 |
| 看点小说 | 离散风 | 失败 | 未测 | 书源请求需要尚未支持的WebView脚本请求 |
| 神话之后（优+） | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.shenhuazhihou.com/e/search/index.php) |
| 秋风书屋 | 离散风 | 失败 | 失败 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [https://www.pilishuwu.com/s.html] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 种田小说🎃 | 离散风 | 失败 | 失败 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [https://zhongtianwen.cn/xiaoshuosousuo/jieguo.html?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 笔尚小说 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (404): 站点 [https://www.bsxiaoshuo.com/s.php?sid=3&k=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86] 请求异常，HTTP 状态码: 404 Not Found |
| 笔趣小说（优） | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error following redirect for url (https://m.bqgcn.net/search@js:var%20html%20=%20java.ajax(baseUrl),token%20=%20org.jsoup.Jsoup.parse(html).select('input[name=_t |
| 笔趣网吧 | 离散风 | 超时 | 未测 | 请求超时 |
| 笔趣读阅 | 离散风 | 超时 | 未测 | 请求超时 |
| 笔趣谷 | 离散风 | 失败 | 超时 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (http://wap.xbiqugu.net/)     at <anonymous> (eval_script:72:73)     at <eval> (eval_script:1:20) （JS堆内存 149714/33554432  |
| 笔趣阁 | 离散风 | 失败 | 未测 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [https://www.biquge77.net/search] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 笔趣阁 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://www.biqu.ge/modules/article/search.php?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&searchtype=articlename) |
| 笔趣阁 | 离散风 | 超时 | 未测 | 请求超时 |
| 笔趣阁 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.biqusa.com/search.html?name=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 笔趣阁 | 离散风 | 超时 | 未测 | 请求超时 |
| 笔趣阁160 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.biquge55.net/search/) |
| 笔趣阁39 | 离散风 | 超时 | 未测 | 请求超时 |
| 笔趣阁97 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.ibiquge.la/modules/article/waps.php?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 笔趣阁[bequgew] | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.bequgew.net/modules/article/search.php?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 笔趣阁🎃#83 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://m.biqukun.com/search.php?s=4532499176958073452&submit=&type=articlename&searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 笔趣阁🎃#87 | 离散风 | 超时 | 超时 | 请求超时 |
| 精华书阁 | 离散风 | 失败 | 失败 | 书源请求需要尚未支持的WebView脚本请求 |
| 精选小说 | 离散风 | 失败 | 失败 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [https://www.jxxss.com/search/] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 系统流小说网🎃 | 离散风 | 失败 | 失败 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [https://xitongliu.cn/search/?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 红牛小说（优） | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.songdalaw.com/search/?keyword=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&t=0&page=1) |
| 绾书文学 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://api.wanshu.com/novel/search?pageSize=100&kw=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 绿色小说（优） | 离散风 | 失败 | 失败 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (http://www.greentxt.net/)     at <eval> (eval_script:3:11) （JS堆内存 150106/33554432 字节） |
| 若晨文学 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://m.ruochenwenxue.com/modules/article/search.php) |
| 茂鑫小说 | 离散风 | 超时 | 未测 | 请求超时 |
| 药丸文学 | 离散风 | 失败 | 未测 | 书源请求需要尚未支持的WebView脚本请求 |
| 蚂蚁文学 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error following redirect for url (https://www.mayiwsk.com/modules/article/search.php) |
| 蚂蚁文学 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.mayiwxw.com/modules/article/search.php?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 读趣网站 | 离散风 | 失败 | 超时 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (http://www.xduqu.com/)     at <anonymous> (eval_script:72:73)     at <eval> (eval_script:1:20) （JS堆内存 149714/33554432 字节 |
| 豆腐文学 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 状态异常 (500): 站点 [https://www.doufu.me/search?kd=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&page=1] 请求异常，HTTP 状态码: 500 Internal Server Error |
| 趣书网吧 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (522): 站点 [https://qubook.org/e/search/index.php] 请求异常，HTTP 状态码: 522 <unknown status code> |
| 躺着看[繁转简] | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://tangzhekan8.cc/search/) |
| 过期杂志 | 离散风 | 失败 | 失败 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [https://www.52dzxy.com/] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 追书啦🎃 | 离散风 | 失败 | 未测 | 书源请求需要尚未支持的WebView脚本请求 |
| 选书小说 | 离散风 | 超时 | 超时 | 请求超时 |
| 选书网吧 | 离散风 | 超时 | 超时 | 请求超时 |
| 速速中文 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (403): 站点 [http://www.susuzw.com/modules/article/search.php] 请求异常，HTTP 状态码: 403 Forbidden |
| 酷客村🎃 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://kukecun.com/search?name=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&tags=&type=3) |
| 铁血读书🎃 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 状态异常 (404): 站点 [http://book.tiexue.net/SearchResults.aspx?pageindex=1&PageSize=20&keywords=%u6597%u7f57%u5927%u9646&noveltype=0] 请求异常，HTTP 状态码: 404 Not Found |
| 键盘小说 | 离散风 | 超时 | 超时 | 请求超时 |
| 闲看小说 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (404): 站点 [http://nav.jijia-co.com/api/novel/book/search/result.do?like=0&page=0&size=10&keywords=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&type=&t=1796225658504&pkg=c |
| 阅读书库 | 离散风 | 超时 | 超时 | 请求超时 |
| 阅读书库（优） | 离散风 | 超时 | 超时 | 请求超时 |
| 阅读库子（优+） | 离散风 | 超时 | 超时 | 请求超时 |
| 陶瓷小说 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://www.uuxsw8.net/search?wd=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&page=1) |
| 零零小说 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.00shu.la/modules/article/search.php?q=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 霹雳书坊 | 离散风 | 失败 | 失败 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [https://www.pilishuwu.com/s.php] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 青梨小说 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://api.qingly.ink/api/search/article?grid_type=timeline&sub_types%5Bset_state%5D=0&sub_types%5Btag%5D=0&query=%E6%96%97%E7%BD |
| 顶点中文 | 离散风 | 失败 | 未测 | 搜索请求失败: 遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): 站点 [http://www.bbqsk.info/modules/article/search.php?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86] 触发防护质询 (检测到 Cloudflare/WAF 拦截) |
| 顶点小说 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error following redirect for url (https://www.x23us.us/modules/article/search.php?q=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 顶点小说（优） | 离散风 | 失败 | 失败 | 书源JavaScript执行失败: HTTP 请求失败: error sending request for url (https://www.23ddw.net/)     at <eval> (eval_script:4:13) （JS堆内存 149762/33554432 字节） |
| 顶点阅书 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 状态异常 (403): 站点 [https://www.ddyueshu.com/xiaoshuodaquan/] 请求异常，HTTP 状态码: 403 Forbidden |
| 风险小说 | 离散风 | 失败 | 未测 | 搜索请求失败: HTTP 请求失败: error sending request for url (http://www.txt86w.com/search?wd=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86&page=1) |
| 香书小说 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.ibiquges.com/modules/article/waps.php?searchkey=%E6%96%97%E7%BD%97%E5%A4%A7%E9%99%86) |
| 鬼吹灯 | 离散风 | 超时 | 超时 | 请求超时 |
| 鬼吹灯 | 离散风 | 超时 | 超时 | 请求超时 |
| 鸟书网吧 | 离散风 | 超时 | 超时 | 请求超时 |
| 鸠摩搜书（优） | 离散风 | 失败 | 未测 | 书源JavaScript执行失败: cannot read property '1' of null     at <eval> (eval_script:4:41) （JS堆内存 151834/33554432 字节） |
| 🌙 番薯小说 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://ggs.manmeng168.com/v1/search/do_search) |
| 👑 影书小说 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://wap.yingsx.com/s.php) |
| 🔰 九五小说 | 离散风 | 超时 | 超时 | 请求超时 |
| 🔰 衍墨轩书 | 离散风 | 失败 | 失败 | 搜索请求失败: HTTP 请求失败: error sending request for url (https://www.ymxshuwu.com/search.html) |
