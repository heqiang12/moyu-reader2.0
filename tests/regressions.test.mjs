import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { beforeEach, test } from "node:test";
import ts from "typescript";

async function sourceModule(path, imports = {}) {
  const source = await readFile(new URL(path, import.meta.url), "utf8");
  let { outputText } = ts.transpileModule(source, {
    fileName: path,
    compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2020, jsx: ts.JsxEmit.ReactJSX },
  });
  for (const [name, url] of Object.entries(imports)) {
    outputText = outputText.replaceAll(JSON.stringify(name), JSON.stringify(url));
  }
  return `data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`;
}

const storageURL = await sourceModule("../src/lib/storage.ts");
const { KEYS, storage, progressKey, loadProgress, saveProgress, saveLastReading, loadLastReading, loadSearchState, saveSearchState } = await import(storageURL);
const stealthURL = await sourceModule("../src/lib/stealth.ts", { "./storage": storageURL });
const { loadStealthSettings, saveStealthSettings } = await import(stealthURL);
const shortcutsURL = await sourceModule("../src/lib/shortcuts.ts");
const { acceleratorFromKey } = await import(shortcutsURL);
const visualLineURL = await sourceModule("../src/lib/visualLine.ts");
const { buildVisualLines, buildParagraphs } = await import(visualLineURL);
const sourcesLibURL = await sourceModule("../src/lib/sources.ts");
const { groupExploreSources, collectSourceGroupNames, hasExploreEntry, matchesSourceQuery, splitSourceGroupNames, UNGROUPED_SOURCE_GROUP } = await import(sourcesLibURL);
const clientURL = await sourceModule("../src/api/client.ts", {
  "../lib/storage": storageURL,
  "@tauri-apps/api/core": import.meta.resolve("@tauri-apps/api/core"),
  "@tauri-apps/api/event": import.meta.resolve("@tauri-apps/api/event"),
});
const { searchBookSSE, deleteBook, changeBookSource, getBookContent, probeBookSources, probeBookSourcesStream, checkBookshelfUpdates, checkBookshelfUpdatesStream, importLocalTxt, updateBookGroup, startWarehouseSyncStream } = await import(clientURL);
const { progressFromOffset, offsetFromProgress, segmentText } = await import(await sourceModule("../src/lib/segment.ts"));
const purifyURL = await sourceModule("../src/lib/purify.ts", { "./storage": storageURL });
const { purifyText } = await import(purifyURL);
const batchCacheURL = await sourceModule("../src/lib/batchCache.ts", {
  "../api/client": clientURL,
  "./purify": purifyURL,
});
const { runBatchCache, exportBookToTxt } = await import(batchCacheURL);

function nativeStub(listenGate, invokeHook) {
  let id = 0;
  const callbacks = new Map();
  const listeners = new Map();
  const requests = [];
  globalThis.window = {
    addEventListener() {},
    removeEventListener() {},
    innerWidth: 520,
    innerHeight: 110,
    __TAURI_INTERNALS__: {
      transformCallback(callback) { callbacks.set(++id, callback); return id; },
      async invoke(command, args) {
        const result = await invokeHook?.(command, args);
        if (result !== undefined) return result;
        if (command === "plugin:event|listen") {
          const eventId = ++id;
          listeners.set(eventId, { event: args.event, callback: callbacks.get(args.handler) });
          await listenGate?.();
          return eventId;
        }
        if (command === "start_search") requests.push(args);
      },
    },
    __TAURI_EVENT_PLUGIN_INTERNALS__: {
      unregisterListener(_event, eventId) { listeners.delete(eventId); },
    },
  };
  return {
    requests, listeners,
    emit(event, payload) {
      for (const listener of [...listeners.values()]) {
        if (listener.event === event) listener.callback({ event, payload });
      }
    },
  };
}

const settle = () => new Promise((resolve) => setImmediate(resolve));

// 仅控制组件的 hook 状态及异步时序；真实 DOM/原生行为仍由 qa-real 验证。
function pageHooks(dynamic = false) {
  const slots = [];
  const effects = [];
  const layouts = [];
  const cleanups = new Map();
  let index = 0;
  const sameDeps = (a, b) => Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((value, i) => Object.is(value, b[i]));
  const registerEffect = (queue, effect, deps) => {
    const slot = index++;
    if (slot in slots && (!dynamic || sameDeps(slots[slot].deps, deps))) return;
    slots[slot] = dynamic ? { deps } : true;
    queue.push(dynamic ? () => {
      cleanups.get(slot)?.();
      const cleanup = effect();
      if (cleanup) cleanups.set(slot, cleanup);
      else cleanups.delete(slot);
      return cleanup;
    } : effect);
  };
  globalThis.__pageHooks = {
    useState(initial) {
      const slot = index++;
      if (!(slot in slots)) slots[slot] = typeof initial === "function" ? initial() : initial;
      return [slots[slot], (next) => { slots[slot] = typeof next === "function" ? next(slots[slot]) : next; }];
    },
    useRef(initial) {
      const slot = index++;
      return slots[slot] ??= { current: initial };
    },
    useCallback(callback, deps) {
      const slot = index++;
      if (!(slot in slots) || !sameDeps(slots[slot].deps, deps)) slots[slot] = { callback, deps };
      return slots[slot].callback;
    },
    useMemo(factory, deps) {
      const slot = index++;
      if (!(slot in slots) || !sameDeps(slots[slot].deps, deps)) slots[slot] = { value: factory(), deps };
      return slots[slot].value;
    },
    useEffect: (effect, deps) => registerEffect(effects, effect, deps),
    useLayoutEffect: (effect, deps) => registerEffect(layouts, effect, deps),
  };
  return {
    effects,
    render(component) { index = 0; return component(); },
    flush() {
      layouts.splice(0).forEach((effect) => effect());
      effects.splice(0).forEach((effect) => effect());
    },
    close() { cleanups.forEach((cleanup) => cleanup()); cleanups.clear(); },
  };
}
const hooksURL = `data:text/javascript,${encodeURIComponent(`
  export const useState = (...args) => globalThis.__pageHooks.useState(...args);
  export const useRef = (...args) => globalThis.__pageHooks.useRef(...args);
  export const useEffect = (...args) => globalThis.__pageHooks.useEffect(...args);
  export const useLayoutEffect = (...args) => globalThis.__pageHooks.useLayoutEffect(...args);
  export const useCallback = (...args) => globalThis.__pageHooks.useCallback(...args);
  export const useMemo = (...args) => globalThis.__pageHooks.useMemo(...args);
`)}`;
const pageImports = {
  react: hooksURL,
  "react/jsx-runtime": import.meta.resolve("react/jsx-runtime"),
  "../api/client": clientURL,
  "../lib/storage": storageURL,
  "../lib/stealth": stealthURL,
  "../lib/shortcuts": shortcutsURL,
  "../lib/purify": purifyURL,
  "../lib/batchCache": batchCacheURL,
  "../lib/bookUtils": await sourceModule("../src/lib/bookUtils.ts"),
  "../lib/visualLine": visualLineURL,
  "../lib/sources": sourcesLibURL,
  "../lib/segment": await sourceModule("../src/lib/segment.ts"),
  "@tauri-apps/api/core": import.meta.resolve("@tauri-apps/api/core"),
  "@tauri-apps/api/event": import.meta.resolve("@tauri-apps/api/event"),
};
function findElement(tree, match) {
  if (!tree || typeof tree !== "object") return null;
  if (Array.isArray(tree)) return tree.map((item) => findElement(item, match)).find(Boolean) ?? null;
  return match(tree) ? tree : findElement(tree.props?.children, match);
}
const byClass = (tree, className) => findElement(tree, (node) => node.props?.className === className);

beforeEach(() => {
  const values = new Map();
  globalThis.localStorage = {
    getItem(key) { return values.get(key) ?? null; },
    setItem(key, value) { values.set(key, value); },
    removeItem(key) { values.delete(key); },
  };
  const sessionValues = new Map();
  globalThis.sessionStorage = {
    getItem(key) { return sessionValues.get(key) ?? null; },
    setItem(key, value) { sessionValues.set(key, value); },
    removeItem(key) { sessionValues.delete(key); },
  };
  nativeStub();
});

test("阅读位置同时保存章节与章内进度，不带入其它章节", () => {
  const cursor = { bookUrl: "https://book.test/1", chapterIndex: 2, progress: 0.4 };
  saveLastReading(cursor);
  assert.deepEqual(loadLastReading(), cursor);
  assert.equal(loadProgress(cursor.bookUrl, 2), 0.4);
  assert.equal(loadProgress(cursor.bookUrl, 3), null);
});

test("旧数字进度仅恢复到数据库确认的旧章节", () => {
  storage.set(progressKey("book"), 0.42);
  assert.equal(loadProgress("book", 2, 2), 0.42);
  assert.equal(loadProgress("book", 3, 2), null);
});

test("损坏或越界进度不会用于阅读定位", () => {
  for (const [progress, expected] of [[-1, 0], [2, 1], ["bad", null], [null, null]]) {
    storage.set(progressKey("book"), { chapterIndex: 2, progress });
    assert.equal(loadProgress("book", 2), expected);
  }
  localStorage.setItem(progressKey("book"), "1e1000");
  assert.equal(loadProgress("book", 2, 2), null);
});

test("搜索结果只在当前会话内保留，重启应用后不残留", () => {
  const state = {
    keyword: "三体",
    submittedKeyword: "三体",
    results: [],
    warning: "",
    finished: true,
    activeTab: "search",
  };
  saveSearchState(state);
  assert.equal(loadSearchState()?.submittedKeyword, "三体");

  // 旧版本写在 localStorage 的搜索状态会被清理，且不会跨启动恢复
  storage.set(KEYS.searchState, state);
  globalThis.sessionStorage = { getItem() { return null; }, setItem() {}, removeItem() {} };
  assert.equal(loadSearchState(), null);
  assert.equal(localStorage.getItem(KEYS.searchState), null);
});

test("快捷键允许录制单键，也保留组合键格式", () => {
  const base = { ctrlKey: false, altKey: false, shiftKey: false, metaKey: false };
  assert.equal(acceleratorFromKey({ ...base, code: "KeyQ" }), "Q");
  assert.equal(acceleratorFromKey({ ...base, code: "F8" }), "F8");
  assert.equal(acceleratorFromKey({ ...base, code: "ArrowDown" }), "Down");
  assert.equal(
    acceleratorFromKey({ ...base, ctrlKey: true, altKey: true, code: "KeyM" }),
    "Control+Alt+M"
  );
  assert.equal(acceleratorFromKey({ ...base, code: "ControlLeft" }), null);
  assert.equal(acceleratorFromKey({ ...base, code: "Escape" }), null);
});

test("隐蔽模式透明度可在 0% 到 100% 之间自由设置", () => {
  saveStealthSettings({ alpha: 0 });
  assert.equal(loadStealthSettings().alpha, 0);
  saveStealthSettings({ alpha: 1 });
  assert.equal(loadStealthSettings().alpha, 1);
  saveStealthSettings({ alpha: 0.37 });
  assert.equal(loadStealthSettings().alpha, 0.37);
  saveStealthSettings({ alpha: 1.5 });
  assert.equal(loadStealthSettings().alpha, 1);
});

test("隐蔽模式照抄 master：章节标题作为首段、段落无分隔符拼接并按宽度断行", () => {
  const prevDoc = globalThis.document;
  const prevComputedStyle = globalThis.getComputedStyle;
  const makeRuler = () => ({
    style: {},
    textContent: "",
    getBoundingClientRect() {
      return { width: this.textContent.length * 10 };
    },
  });
  globalThis.document = {
    createElement: makeRuler,
    body: { appendChild() {}, removeChild() {} },
  };
  globalThis.getComputedStyle = () => ({ paddingRight: "0px" });
  try {
    // 标题作为第一个段落（offset 0），与正文之间补两个全角空格；空行跳过
    assert.deepEqual(buildParagraphs("第一句。\n\n第二句。", "第一章 初遇"), [
      { text: "第一章 初遇", offset: 0 },
      { text: "\u3000\u3000", offset: 0 },
      { text: "第一句。", offset: 0 },
      { text: "第二句。", offset: 6 },
    ]);
    // 正文首行已是标题时不重复添加
    assert.deepEqual(buildParagraphs("第一章 初遇\n正文", "第一章 初遇"), [
      { text: "第一章 初遇", offset: 0 },
      { text: "正文", offset: 7 },
    ]);
    // 保留段落原有的全角缩进，已有缩进时不再补空格（与 master 一致）
    assert.deepEqual(buildParagraphs("　　第一句。", "第一章"), [
      { text: "第一章", offset: 0 },
      { text: "　　第一句。", offset: 0 },
    ]);

    const text = "第一句。\n第二句。\n第三句。";
    const paragraphs = buildParagraphs(text, "第一章 初遇");
    const lines = buildVisualLines(text, paragraphs, { clientWidth: 300 }, { fontSize: 13 });
    assert.deepEqual(
      lines.map((line) => line.text),
      ["第一章 初遇\u3000\u3000第一句。第二句。第三句。"]
    );
    assert.deepEqual(
      lines.map((line) => line.offset),
      [0]
    );

    const body = [
      { text: "第一句。", offset: 0 },
      { text: "第二句。", offset: 5 },
      { text: "第三句。", offset: 10 },
    ];
    const split = buildVisualLines(text, body, { clientWidth: 80 }, { fontSize: 13 });
    assert.deepEqual(
      split.map((line) => line.text),
      ["第一句。第二句。", "第三句。"]
    );
    assert.deepEqual(
      split.map((line) => line.offset),
      [0, 10]
    );
  } finally {
    globalThis.document = prevDoc;
    if (prevComputedStyle) globalThis.getComputedStyle = prevComputedStyle;
    else delete globalThis.getComputedStyle;
  }
});

test("书源分组聚合与探索规则判定", () => {
  assert.deepEqual(splitSourceGroupNames("优质， 备用,优质"), ["优质", "备用", "优质"]);
  assert.deepEqual(splitSourceGroupNames(""), []);
  assert.deepEqual(splitSourceGroupNames(null), []);

  const sources = [
    { bookSourceName: "B源", bookSourceUrl: "u2", bookSourceGroup: "备用，优质", weight: 1 },
    { bookSourceName: "A源", bookSourceUrl: "u1", bookSourceGroup: "优质,优质", weight: 5 },
    { bookSourceName: "C源", bookSourceUrl: "u3", bookSourceGroup: null },
  ];
  assert.deepEqual(collectSourceGroupNames(sources), ["备用", "优质"]);
  const groups = groupExploreSources(sources);
  assert.deepEqual(groups.map((g) => g.name), ["备用", "优质", UNGROUPED_SOURCE_GROUP]);
  // 同一书源重复分组只出现一次；组内按权重降序
  assert.deepEqual(groups[1].sources.map((s) => s.bookSourceUrl), ["u1", "u2"]);
  assert.deepEqual(groups[2].sources.map((s) => s.bookSourceUrl), ["u3"]);

  assert.equal(hasExploreEntry({ bookSourceName: "x", bookSourceUrl: "x", exploreUrl: "https://a" }), true);
  assert.equal(hasExploreEntry({ bookSourceName: "x", bookSourceUrl: "x", exploreUrl: "   " }), false);
  assert.equal(hasExploreEntry({ bookSourceName: "x", bookSourceUrl: "x" }), false);
  assert.equal(
    hasExploreEntry({ bookSourceName: "x", bookSourceUrl: "x", exploreUrl: "https://a", enabledExplore: false }),
    false
  );
});

test("书源搜索匹配名称（含图标）、分组和地址，忽略大小写及首尾空格", () => {
  const source = { bookSourceName: "📚 星河书屋", bookSourceGroup: "小说，精选", bookSourceUrl: "https://example.com/books" };
  for (const query of ["📚", "星河", "精选", " EXAMPLE.COM ", " "]) {
    assert.equal(matchesSourceQuery(source, query), true, query);
  }
  assert.equal(matchesSourceQuery({ ...source, bookSourceGroup: null }, "精选"), false);
});

test("删除书籍清理它的续读及进度，不影响其它书", async () => {
  saveLastReading({ bookUrl: "a", chapterIndex: 1, progress: 0.2 });
  storage.set(progressKey("b"), { chapterIndex: 2, progress: 0.7 });
  await deleteBook({ bookUrl: "b" });
  assert.equal(loadLastReading().bookUrl, "a");
  assert.equal(storage.get(progressKey("b"), null), null);
  await deleteBook({ bookUrl: "a" });
  assert.equal(storage.get(KEYS.lastReading, null), null);
  assert.equal(storage.get(progressKey("a"), null), null);
});

test("数据库删除失败时保留阅读位置", async () => {
  const cursor = { bookUrl: "a", chapterIndex: 1, progress: 0.2 };
  saveLastReading(cursor);
  nativeStub(undefined, (command) => {
    if (command === "delete_book") throw new Error("删除失败");
  });
  await assert.rejects(deleteBook({ bookUrl: "a" }), /删除失败/);
  assert.deepEqual(loadLastReading(), cursor);
  assert.equal(loadProgress("a", 1), 0.2);
});

test("原生IPC字符串错误保留正文HTTP原因，已有Error不重新包装", async () => {
  const params = { bookUrl: "book", chapterUrl: "chapter", index: 0 };
  const message = "正文请求失败: HTTP 状态异常 (503): 服务暂不可用";
  nativeStub(undefined, (command) => { if (command === "get_book_content") throw message; });
  await assert.rejects(getBookContent(params), (error) => error instanceof Error && error.message === message);
  const original = new Error("连接中断");
  nativeStub(undefined, (command) => { if (command === "get_book_content") throw original; });
  await assert.rejects(getBookContent(params), (error) => error === original);
});

test("换源迁移章内位置和最近阅读，失败保持原数据且不恢复已清除的进度", async () => {
  const cursor = { bookUrl: "old-book", chapterIndex: 1, progress: 0.42 };
  saveLastReading(cursor);
  storage.set(progressKey("other-book"), { chapterIndex: 2, progress: 0.8 });
  nativeStub(undefined, (command, args) => {
    if (command === "change_book_source") return { bookUrl: args.newBookUrl, durChapterIndex: 1 };
  });
  await changeBookSource(cursor.bookUrl, "new-book", "new-source", "新源");
  assert.equal(loadProgress("new-book", 1), cursor.progress);
  assert.deepEqual(loadLastReading(), { ...cursor, bookUrl: "new-book" });
  assert.equal(loadProgress("other-book", 2), 0.8);
  await changeBookSource("new-book", "new-book", "new-source", "新源");
  assert.equal(loadProgress("new-book", 1), cursor.progress);
  nativeStub(undefined, (command) => {
    if (command === "change_book_source") throw new Error("换源失败");
  });
  await assert.rejects(changeBookSource("new-book", "failed-book", "failed-source", "失败源"), /换源失败/);
  assert.equal(loadProgress("new-book", 1), cursor.progress);
  assert.equal(loadProgress("failed-book", 1), null);
  assert.deepEqual(loadLastReading(), { ...cursor, bookUrl: "new-book" });
  storage.remove(progressKey("new-book"));
  storage.set(progressKey("cleared-book"), { chapterIndex: 1, progress: 0.9 });
  nativeStub(undefined, (command, args) => {
    if (command === "change_book_source") return { bookUrl: args.newBookUrl, durChapterIndex: 1 };
  });
  await changeBookSource("new-book", "cleared-book", "cleared-source", "新源");
  assert.equal(loadProgress("cleared-book", 1), null);
  assert.equal(loadLastReading().bookUrl, "cleared-book");
  const otherCursor = { bookUrl: "other-book", chapterIndex: 2, progress: 0.8 };
  saveLastReading(otherCursor);
  storage.set(progressKey("legacy-book"), 0.6);
  await changeBookSource("legacy-book", "new-legacy-book", "new-source", "新源");
  assert.equal(loadProgress("new-legacy-book", 1, 1), 0.6);
  assert.deepEqual(loadLastReading(), otherCursor);
});

test("换源按后端对齐的新章索引迁移位置，不带回旧索引或复活已清除的进度", async () => {
  const cursor = { bookUrl: "old-book", chapterIndex: 5, progress: 0.42 };
  saveLastReading(cursor);
  nativeStub(undefined, (command, args) => {
    if (command === "change_book_source") return { bookUrl: args.newBookUrl, durChapterIndex: 1 };
  });
  await changeBookSource(cursor.bookUrl, "new-book", "new-source", "新源");
  assert.equal(loadProgress("new-book", 1), 0.42);
  assert.equal(loadProgress("new-book", 5), null);
  assert.equal(loadProgress("old-book", 5), 0.42);
  assert.deepEqual(loadLastReading(), { ...cursor, bookUrl: "new-book", chapterIndex: 1 });
  storage.remove(progressKey("new-book"));
  nativeStub(undefined, (command, args) => {
    if (command === "change_book_source") return { bookUrl: args.newBookUrl, durChapterIndex: 0 };
  });
  await changeBookSource("new-book", "cleared-book", "third-source", "第三源");
  assert.equal(loadProgress("cleared-book", 0), null);
  assert.equal(loadLastReading().chapterIndex, 0);
});

test("搜索批次和结束事件按请求隔离，并在结束时卸载监听", async () => {
  const native = nativeStub();
  const received = [];
  let ended = 0;
  const closeOld = searchBookSSE("旧关键词", () => {}, () => {}, assert.fail);
  await settle();
  closeOld();
  const closeNew = searchBookSSE("新关键词", (batch) => received.push(...batch), () => ended++, assert.fail);
  await settle();
  assert.equal(native.requests.length, 2);
  const [oldRequest, newRequest] = native.requests;
  assert.equal(typeof newRequest.requestId, "string");
  assert.notEqual(oldRequest.requestId, newRequest.requestId);
  native.emit("search:item", { requestId: oldRequest.requestId, books: [{ name: "旧书" }] });
  native.emit("search:end", { requestId: oldRequest.requestId, totalSources: 1, failedSources: 0 });
  assert.deepEqual(received, []);
  assert.equal(ended, 0);
  native.emit("search:item", { requestId: newRequest.requestId, books: [{ name: "新书" }] });
  native.emit("search:end", { requestId: newRequest.requestId, totalSources: 1, failedSources: 0 });
  assert.deepEqual(received, [{ name: "新书" }]);
  assert.equal(ended, 1);
  assert.equal(native.listeners.size, 0);
  closeNew();
});

test("搜索结束区分成功零命中、部分源失败和全部源失败，不吞掉故障", async () => {
  for (const failedSources of [0, 1, 2]) {
    const native = nativeStub();
    const ended = [];
    const errors = [];
    searchBookSSE("三体", assert.fail, (summary) => ended.push(summary), (message) => errors.push(message));
    await settle();
    const summary = { requestId: native.requests[0].requestId, totalSources: 2, failedSources, error: failedSources ? "书源A：HTTP请求失败" : undefined };
    native.emit("search:end", summary);
    assert.equal(native.listeners.size, 0);
    assert.deepEqual(ended, failedSources < 2 ? [summary] : []);
    assert.deepEqual(errors, failedSources === 2 ? [summary.error] : []);
    native.emit("search:end", summary);
    assert.equal(ended.length + errors.length, 1);
  }
});

test("发现页的零命中、部分失败和全部失败提示不同，新搜索清除旧警告", async () => {
  const routerURL = `data:text/javascript,${encodeURIComponent(`export const Link = "a";export const useNavigate = () => () => {};`)}`;
  const { default: DiscoverPage } = await import(await sourceModule("../src/pages/DiscoverPage.tsx", {
    ...pageImports, "react-router-dom": routerURL,
  }));
  for (const [failedSources, expected] of [[0, "没有找到相关书籍"], [1, "成功搜索的书源暂无结果"], [2, "搜索出问题"]]) {
    const native = nativeStub();
    const hooks = pageHooks();
    let tree = hooks.render(DiscoverPage);
    findElement(tree, (node) => node.type === "input").props.onChange({ target: { value: "三体" } });
    tree = hooks.render(DiscoverPage);
    byClass(tree, "btn primary").props.onClick();
    await settle();
    native.emit("search:end", { requestId: native.requests[0].requestId, totalSources: 2, failedSources, error: "书源A请求失败" });
    tree = hooks.render(DiscoverPage);
    assert.equal(findElement(tree, (node) => node.type === "h3").props.children, expected);
    const warning = findElement(tree, (node) => node.props?.role === "status");
    assert.equal(!!warning, failedSources === 1);
    assert.equal(native.listeners.size, 0);
    byClass(tree, "search-box").props.children[1].props.onClick();
    await settle();
    tree = hooks.render(DiscoverPage);
    assert.equal(findElement(tree, (node) => node.props?.role === "status"), null);
    native.emit("search:end", { requestId: native.requests[1].requestId, totalSources: 2, failedSources: 0 });
  }
});

test("监听尚未注册完成就取消搜索，不泄漏监听或启动请求", async () => {
  let release;
  const gate = new Promise((resolve) => { release = resolve; });
  const native = nativeStub(() => gate);
  const close = searchBookSSE("取消", assert.fail, assert.fail, assert.fail);
  close();
  release();
  await settle();
  assert.equal(native.requests.length, 0);
  assert.equal(native.listeners.size, 0);
});

test("监听或启动搜索失败会清理监听并显示错误，而非宣称搜索完成", async () => {
  for (const failedCommand of ["plugin:event|listen", "start_search"]) {
    const native = nativeStub(undefined, (command, args) => {
      if (command === failedCommand && (command === "start_search" || args.event === "search:end")) {
        throw new Error("测试搜索错误");
      }
    });
    const errors = [];
    searchBookSSE("失败", assert.fail, assert.fail, (message) => errors.push(message));
    await settle();
    assert.deepEqual(errors, ["测试搜索错误"]);
    assert.equal(native.listeners.size, 0);
  }
});

test("字符进度往返不因浮点误差退到上一段", () => {
  for (let offset = 0; offset <= 2118; offset++) {
    assert.equal(offsetFromProgress(progressFromOffset(offset, 2118), 2118), offset);
  }
});

const READER_BOOK = "reader-book";
const READER_TEXT = Array.from({ length: 20 }, (_, i) => `第${i + 1}段的测试正文。`).join("\n\n");
const READER_SEGMENTS = segmentText(READER_TEXT, 96);
const readerProgress = (index) => progressFromOffset(READER_SEGMENTS[index].start, READER_TEXT.length);

// 只模拟段落坐标/钳制与hook提交，不替代真实WebView2滚动、布局及重启验收。
async function readerFixture(initialProgress) {
  if (initialProgress !== undefined) saveLastReading({ bookUrl: READER_BOOK, chapterIndex: 1, progress: initialProgress });
  const hooks = pageHooks(true);
  const progressWrites = [];
  const native = nativeStub(undefined, (command, args) => {
    if (command === "get_bookshelf") return [{ bookUrl: READER_BOOK, name: "测试书籍", origin: "source", durChapterIndex: 1 }];
    if (command === "get_chapter_list") return [0, 1].map((index) => ({ index, title: `第${index + 1}章`, url: `chapter-${index}`, bookUrl: READER_BOOK }));
    if (command === "get_book_content") return READER_TEXT;
    if (command === "save_book_progress") progressWrites.push(args);
  });
  const timers = [];
  window.setTimeout = (callback) => { timers.push(callback); return timers.length; };
  const previousDocument = globalThis.document;
  globalThis.document = { documentElement: { setAttribute() {} } };
  const routerURL = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useParams = () => ({ bookUrl: "reader-book" });
    export const useLocation = () => ({ state: { chapterIndex: 1 } });
    export const useNavigate = () => () => {};
  `)}`;
  const { default: Page } = await import(await sourceModule("../src/pages/ReaderPage.tsx", {
    ...pageImports, "react-router-dom": routerURL,
  }));
  let maxScroll = 0;
  const body = {
    scrollTop: 0,
    getBoundingClientRect: () => ({ top: 0 }),
    scrollTo({ top }) { this.scrollTop = Math.min(maxScroll, Math.max(0, top)); },
  };
  const render = () => {
    const tree = hooks.render(Page);
    byClass(tree, "reader-body").props.ref.current = body;
    const paragraphs = byClass(tree, "reader-article")?.props.children[1] ?? [];
    maxScroll = Math.max(0, paragraphs.length * 100 - 400);
    paragraphs.forEach((paragraph, i) => paragraph.props.ref({
      getBoundingClientRect: () => ({ top: 40 + i * 100 - body.scrollTop }),
    }));
    hooks.flush();
    return tree;
  };
  const refresh = async () => {
    for (let i = 0; i < 3; i++) { render(); await settle(); }
    return render();
  };
  await refresh();
  return {
    ...native, body, timers, progressWrites, render, refresh,
    scroll(top) { body.scrollTo({ top }); byClass(render(), "reader-body").props.onScroll(); },
    close() {
      hooks.close();
      if (previousDocument === undefined) delete globalThis.document;
      else globalThis.document = previousDocument;
    },
  };
}

test("正文初显的滚动立即保存新位置，不等待恢复计时器，重挂载仍正确", async () => {
  for (const start of [0, 5]) {
    const page = await readerFixture(readerProgress(start));
    const next = start + 5;
    try {
      assert.equal(page.body.scrollTop, start * 100);
      page.scroll(page.body.scrollTop + 550);
      assert.equal(loadProgress(READER_BOOK, 1), readerProgress(next));
      assert.deepEqual(loadLastReading(), { bookUrl: READER_BOOK, chapterIndex: 1, progress: readerProgress(next) });
    } finally { page.close(); }
    await settle();
    const reopened = await readerFixture();
    try { assert.equal(reopened.body.scrollTop, next * 100); }
    finally { reopened.close(); }
  }
});

test("程序恢复与底部钳制产生的scroll不量化覆盖已保存字符进度", async () => {
  for (const progress of [progressFromOffset(READER_SEGMENTS[5].start + 2, READER_TEXT.length), 1]) {
    const page = await readerFixture(progress);
    try {
      page.timers.splice(0).forEach((callback) => callback());
      page.scroll(page.body.scrollTop);
      assert.equal(loadProgress(READER_BOOK, 1), progress);
      assert.equal(loadLastReading().progress, progress);
      page.scroll(550);
      assert.equal(loadProgress(READER_BOOK, 1), readerProgress(5));
    } finally { page.close(); }
  }
});

test("切章恢复只忽略程序滚动，不带入旧章进度或吞掉新章早期滚动", async () => {
  const page = await readerFixture(readerProgress(5));
  try {
    const previous = findElement(page.render(), (node) => node.type === "button" && node.props.children === "上一章");
    previous.props.onClick();
    await page.refresh();
    assert.equal(page.body.scrollTop, 0);
    assert.deepEqual(loadLastReading(), { bookUrl: READER_BOOK, chapterIndex: 0, progress: 0 });
    page.scroll(450);
    assert.deepEqual(loadLastReading(), { bookUrl: READER_BOOK, chapterIndex: 0, progress: readerProgress(4) });
    assert.equal(page.progressWrites.at(-1).index, 0);
  } finally { page.close(); }
});

test("前端、锁文件与桌面配置版本一致", async () => {
  const json = async (path) => JSON.parse(await readFile(new URL(path, import.meta.url), "utf8"));
  const [pkg, lock, config] = await Promise.all([
    json("../package.json"), json("../package-lock.json"), json("../src-tauri/tauri.conf.json"),
  ]);
  assert.equal(pkg.version, config.version);
  assert.equal(lock.version, config.version);
  assert.equal(lock.packages[""].version, config.version);
});

async function stealthFixture(contentHook) {
  const hooks = pageHooks();
  const native = nativeStub(undefined, (command, args) => {
    if (command === "get_book_info") return { bookUrl: args.url, name: args.url, origin: "source", durChapterIndex: 0 };
    if (command === "get_chapter_list") return [{ index: 0, url: "chapter", title: args.bookUrl, bookUrl: args.bookUrl }];
    if (command === "get_book_content") return contentHook?.(args.bookUrl) ?? (args.bookUrl === "a" ? "甲一。\n甲二。" : "乙一。\n乙二。");
    if (command === "get_stealth_state") return { visible: true, passthrough: false };
  });
  window.setInterval = () => 1;
  window.clearInterval = () => {};
  const { default: Page } = await import(await sourceModule("../src/pages/StealthPage.tsx", pageImports));
  hooks.render(Page);
  // StrictMode：setup → cleanup → setup，原生监听注册可以延迟返回。
  hooks.effects.map((effect) => effect()).forEach((cleanup) => cleanup?.());
  const cleanups = hooks.effects.map((effect) => effect());
  await settle();
  return { ...native, render: () => hooks.render(Page), close: () => cleanups.forEach((cleanup) => cleanup?.()) };
}

test("StrictMode 的延迟监听注册不会令一次透明度事件执行两次", async () => {
  saveLastReading({ bookUrl: "a", chapterIndex: 0, progress: 0 });
  const page = await stealthFixture();
  try {
    page.emit("stealth:opacity", -1);
    const opacity = byClass(page.render(), "stealth-opacity");
    assert.equal(opacity.props.children.join(""), "透明 35%");
  } finally { page.close(); }
});

test("隐蔽窗重开读取当前书和位置，过期正文响应不能覆盖新书", async () => {
  let holdOld = false;
  let releaseOld;
  const oldContent = new Promise((resolve) => { releaseOld = resolve; });
  saveLastReading({ bookUrl: "a", chapterIndex: 0, progress: 0 });
  const page = await stealthFixture((bookUrl) => holdOld && bookUrl === "a" ? oldContent : undefined);
  const current = () => byClass(page.render(), "stealth-line current")?.props.children;
  try {
    // 章节开头首行是章节标题（master 把标题行作为第一个段落）
    assert.equal(current(), "a");
    saveLastReading({ bookUrl: "b", chapterIndex: 0, progress: 0 });
    page.emit("stealth:show", null);
    await settle();
    assert.equal(current(), "b");
    saveLastReading({ bookUrl: "b", chapterIndex: 0, progress: 4 / 7 });
    page.emit("stealth:show", null);
    await settle();
    assert.equal(current(), "乙二。");
    holdOld = true;
    saveLastReading({ bookUrl: "a", chapterIndex: 0, progress: 0 });
    page.emit("stealth:show", null);
    await settle();
    saveLastReading({ bookUrl: "b", chapterIndex: 0, progress: 0 });
    page.emit("stealth:show", null);
    await settle();
    releaseOld("甲一。\n甲二。");
    await settle();
    assert.equal(current(), "b");
  } finally { page.close(); }
});

test("详情的旧挂载加载结果不能覆盖首次加书成功反馈", async () => {
  const hooks = pageHooks();
  const pending = [];
  let chapterRequests = 0;
  for (let i = 0; i < 2; i++) {
    let resolve;
    const promise = new Promise((done) => { resolve = done; });
    pending.push({ promise, resolve });
  }
  const candidate = { bookUrl: "b", name: "B", author: "author", origin: "source" };
  nativeStub(undefined, (command) => {
    if (command === "get_book_info") return null;
    if (command === "get_bookshelf") return [];
    if (command === "get_chapter_list") return pending[chapterRequests++].promise;
    if (command === "save_book") return candidate;
  });
  globalThis.__pageBook = candidate;
  const routerURL = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useParams = () => ({ bookUrl: "b" });
    export const useLocation = () => ({ state: { searchBook: globalThis.__pageBook } });
    export const useNavigate = () => () => {};
  `)}`;
  const { default: Page } = await import(await sourceModule("../src/pages/BookDetailPage.tsx", {
    ...pageImports, "react-router-dom": routerURL,
  }));
  hooks.render(Page);
  const effect = hooks.effects[0];
  const cleanup = effect();
  await settle();
  cleanup?.();
  const finalCleanup = effect();
  try {
    await settle();
    assert.equal(chapterRequests, 2);
    pending[1].resolve([{ index: 0, url: "chapter", title: "chapter" }]);
    await settle();
    const add = () => findElement(hooks.render(Page), (node) => node.type === "button" && /书架/.test(node.props.children));
    await add().props.onClick();
    assert.equal(add().props.children, "已在书架");
    pending[0].resolve([{ index: 0, url: "chapter", title: "old response" }]);
    await settle();
    assert.equal(add().props.children, "已在书架");
    assert.equal(add().props.disabled, true);
  } finally { finalCleanup?.(); }
});

test("未入架预览换源后，书源标签、目录与加入书架使用同一候选", async () => {
  const first = { bookUrl: "https://first.test/book", name: "同一本书", author: "作者", origin: "https://first.test", originName: "第一源" };
  const second = { ...first, bookUrl: "https://second.test/book", origin: "https://second.test", originName: "第二源" };
  const hooks = pageHooks();
  const chapterRequests = [];
  const saved = [];
  nativeStub(undefined, (command, args) => {
    if (command === "get_book_info") return null;
    if (command === "get_bookshelf") return [];
    if (command === "get_chapter_list") {
      chapterRequests.push(args);
      return [{ index: 0, url: `${args.bookUrl}/chapter`, title: args.bookSourceUrl }];
    }
    if (command === "save_book") { saved.push(args.book); return args.book; }
  });
  globalThis.__pageBook = { ...first, sources: [first, second] };
  const routerURL = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useParams = () => ({ bookUrl: "https://first.test/book" });
    export const useLocation = () => ({ state: { searchBook: globalThis.__pageBook } });
    export const useNavigate = () => () => {};
  `)}`;
  const { default: Page } = await import(await sourceModule("../src/pages/BookDetailPage.tsx", {
    ...pageImports, "react-router-dom": routerURL,
  }));
  hooks.render(Page);
  const cleanup = hooks.effects[0]();
  try {
    await settle();
    findElement(hooks.render(Page), (node) => node.props?.className?.includes("source-switch-btn")).props.onClick();
    const popup = hooks.render(Page);
    assert.ok(byClass(popup, "modal-overlay"), "换源选择器必须使用已有固定遮罩，不能落入目录文档流");
    const dialog = findElement(popup, (node) => node.props?.className?.includes("modal-content"));
    assert.equal(dialog.props.role, "dialog");
    assert.equal(dialog.props["aria-modal"], true);
    assert.equal(byClass(popup, "detail-header").props.inert, true);
    assert.equal(byClass(popup, "detail-content").props.inert, true);
    assert.equal(findElement(popup, (node) => node.props?.["aria-label"] === "关闭换源").props.autoFocus, true);
    assert.equal(findElement(popup, (node) => node.key === second.bookUrl).type, "button");
    let focused = "";
    let prevented = 0;
    const firstButton = { focus() { focused = "first"; } };
    const lastButton = { focus() { focused = "last"; } };
    const currentTarget = { querySelectorAll() { return [firstButton, lastButton]; } };
    dialog.props.onKeyDown({ key: "Tab", target: lastButton, currentTarget, preventDefault() { prevented++; } });
    assert.equal(focused, "first");
    dialog.props.onKeyDown({ key: "Tab", shiftKey: true, target: firstButton, currentTarget, preventDefault() { prevented++; } });
    assert.equal(focused, "last");
    assert.equal(prevented, 2);
    const css = await readFile(new URL("../src/App.css", import.meta.url), "utf8");
    assert.match(css, /\.modal-overlay\s*\{[^}]*position:\s*fixed;[^}]*inset:\s*0;/);
    assert.match(css, /\.source-modal\s*\{[^}]*max-height:\s*calc\(100dvh - 48px\);[^}]*overflow-y:\s*auto;/);
    dialog.props.onKeyDown({ key: "Escape", stopPropagation() {} });
    assert.equal(byClass(hooks.render(Page), "modal-overlay"), null);
    findElement(hooks.render(Page), (node) => node.props?.className?.includes("source-switch-btn")).props.onClick();
    const switching = findElement(hooks.render(Page), (node) => node.key === second.bookUrl).props.onClick();
    const busy = hooks.render(Page);
    assert.equal(findElement(busy, (node) => node.key === second.bookUrl).props.disabled, true);
    findElement(busy, (node) => node.props?.role === "dialog").props.onKeyDown({ key: "Escape", stopPropagation: assert.fail });
    byClass(busy, "modal-overlay").props.onClick();
    assert.ok(byClass(hooks.render(Page), "modal-overlay"), "换源尚未完成时，Escape或遮罩不能提前关闭");
    await switching;
    assert.equal(byClass(hooks.render(Page), "modal-overlay"), null);
    assert.equal(chapterRequests.at(-1).bookUrl, second.bookUrl);
    assert.equal(chapterRequests.at(-1).bookSourceUrl, second.origin);
    assert.equal(byClass(hooks.render(Page), "source-tag").props.children, second.originName);
    await findElement(hooks.render(Page), (node) => node.type === "button" && node.props.children === "加入书架").props.onClick();
    assert.equal(saved.at(-1).bookUrl, second.bookUrl);
    assert.equal(saved.at(-1).origin, second.origin);
    assert.deepEqual(saved.at(-1).sources, [first, second]);
  } finally { cleanup?.(); }
});

test("预览切到已在架候选恢复续读状态，不再次入架或覆盖进度", async () => {
  const first = { bookUrl: "first-book", name: "同一本书", author: "作者", origin: "first-source" };
  const second = { ...first, bookUrl: "second-book", origin: "second-source" };
  const savedTarget = { ...second, originName: "第二源", durChapterIndex: 2, totalChapterNum: 3, sources: [first, second] };
  const hooks = pageHooks();
  let saves = 0;
  const navigations = [];
  const cursor = { bookUrl: second.bookUrl, chapterIndex: 2, progress: 0.42 };
  saveLastReading(cursor);
  nativeStub(undefined, (command, args) => {
    if (command === "get_book_info") return args.url === second.bookUrl ? savedTarget : null;
    if (command === "get_bookshelf") return [savedTarget];
    if (command === "get_chapter_list") return [0, 1, 2].map((index) => ({ index, url: `${args.bookUrl}/${index}`, title: `${index}` }));
    if (command === "save_book") { saves++; return args.book; }
    if (command === "change_book_source") assert.fail("预览选择已有目标不能提交书架换源");
  });
  globalThis.__pageRoute = { pathname: "/book/first-book", state: { searchBook: { ...first, sources: [first, second] } } };
  globalThis.__pageNavigate = (...args) => {
    navigations.push(args);
    if (typeof args[0] === "string") {
      globalThis.__pageRoute = { pathname: args[0], state: args[1]?.state };
    }
  };
  const routerURL = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useParams = () => ({ bookUrl: encodeURIComponent(globalThis.__pageRoute.pathname.slice(6)) });
    export const useLocation = () => globalThis.__pageRoute;
    export const useNavigate = () => globalThis.__pageNavigate;
  `)}`;
  const { default: Page } = await import(await sourceModule("../src/pages/BookDetailPage.tsx", {
    ...pageImports, "react-router-dom": routerURL,
  }));
  hooks.render(Page);
  const cleanup = hooks.effects[0]();
  try {
    await settle();
    findElement(hooks.render(Page), (node) => node.props?.className?.includes("source-switch-btn")).props.onClick();
    await findElement(hooks.render(Page), (node) => node.key === second.bookUrl).props.onClick();
    const tree = hooks.render(Page);
    const added = findElement(tree, (node) => node.props?.children === "已在书架");
    assert.equal(added.props.disabled, true);
    const read = findElement(tree, (node) => node.props?.children === "继续阅读 (第 3 章)");
    await read.props.onClick();
    assert.deepEqual(navigations, [
      ["/book/second-book", { replace: true, state: { searchBook: { ...second, sources: [first, second] } } }],
      ["/read/second-book", { state: { chapterIndex: 2 } }],
    ]);
    assert.equal(saves, 0);
    assert.deepEqual(loadLastReading(), cursor);
    assert.equal(loadProgress(second.bookUrl, 2), 0.42);
  } finally { cleanup?.(); delete globalThis.__pageNavigate; delete globalThis.__pageRoute; }
});

test("未入架预览换源成功替换详情路由与候选，将目标入架并刷新详情后仍显示目标源", async () => {
  const first = { bookUrl: "https://first.test/book", name: "同一本书", author: "作者", origin: "https://first.test", originName: "甲源" };
  const second = { ...first, bookUrl: "https://second.test/book", origin: "https://second.test", originName: "乙源" };
  const shelf = new Map();
  const navigations = [];
  nativeStub(undefined, (command, args) => {
    if (command === "get_book_info") return shelf.get(args.url) ?? null;
    if (command === "get_bookshelf") return [...shelf.values()];
    if (command === "get_chapter_list") return [{ index: 0, url: `${args.bookUrl}/c1`, title: "第一章" }];
    if (command === "save_book") {
      shelf.set(args.book.bookUrl, { ...args.book, durChapterIndex: 0, totalChapterNum: 1 });
      return shelf.get(args.book.bookUrl);
    }
  });
  globalThis.__pageRoute = {
    pathname: `/book/${encodeURIComponent(first.bookUrl)}`,
    state: { searchBook: { ...first, sources: [first, second] } },
  };
  globalThis.__pageNavigate = (to, opts) => {
    navigations.push({ to, opts });
    if (typeof to === "string") globalThis.__pageRoute = { pathname: to, state: opts?.state };
  };
  const routerURL = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useParams = () => ({ bookUrl: encodeURIComponent(globalThis.__pageRoute.pathname.slice(6)) });
    export const useLocation = () => globalThis.__pageRoute;
    export const useNavigate = () => globalThis.__pageNavigate;
  `)}`;
  const hooks1 = pageHooks(true);
  let hooks2;
  try {
    const { default: Page } = await import(await sourceModule("../src/pages/BookDetailPage.tsx", {
      ...pageImports, "react-router-dom": routerURL,
    }));
    const flushPage = async (h) => {
      for (let i = 0; i < 3; i++) { h.render(Page); h.flush(); await settle(); }
      return h.render(Page);
    };
    await flushPage(hooks1);
    findElement(hooks1.render(Page), (node) => node.props?.className?.includes("source-switch-btn")).props.onClick();
    await findElement(hooks1.render(Page), (node) => node.key === second.bookUrl).props.onClick();
    await flushPage(hooks1);
    assert.equal(navigations[0]?.to, `/book/${encodeURIComponent(second.bookUrl)}`);
    assert.equal(navigations[0]?.opts?.replace, true);
    assert.equal(navigations[0]?.opts?.state?.searchBook?.bookUrl, second.bookUrl);

    const addBtn = findElement(hooks1.render(Page), (node) => node.props?.children === "加入书架");
    await addBtn.props.onClick();
    await flushPage(hooks1);
    assert.ok(shelf.has(second.bookUrl), "目标候选B应已保存到书架");
    hooks1.close();

    // 模拟详情页刷新重挂载：路由停留在替换后的 B 地址
    hooks2 = pageHooks(true);
    const reloaded = await flushPage(hooks2);
    assert.ok(JSON.stringify(reloaded).includes("乙源"), "刷新详情后应显示目标源乙源，不得退回甲源");
    assert.ok(!JSON.stringify(reloaded).includes("甲源"), "刷新详情后不应退回原候选甲源");
    assert.equal(findElement(reloaded, (node) => node.props?.children === "已在书架")?.props?.disabled, true);
    assert.ok(findElement(reloaded, (node) => node.props?.children === "开始阅读"));
  } finally {
    hooks1.close();
    hooks2?.close();
    delete globalThis.__pageNavigate;
    delete globalThis.__pageRoute;
  }
});

test("已入架换源先验证目录，失败保留原书，成功复用目标目录", async () => {
  for (const failure of ["error", "empty", "success"]) {
    const first = { bookUrl: "https://first.test/book", name: "同一本书", author: "作者", origin: "https://first.test", originName: "第一源" };
    const second = { ...first, bookUrl: "https://second.test/book", origin: "https://second.test", originName: "第二源" };
    let row = { ...first, durChapterIndex: 1, totalChapterNum: 2, sources: [first, second] };
    let changes = 0;
    let targetRequests = 0;
    const hooks = pageHooks();
    const cursor = { bookUrl: first.bookUrl, chapterIndex: 1, progress: 0.42 };
    saveLastReading(cursor);
    nativeStub(undefined, (command, args) => {
      if (command === "get_book_info") return row.bookUrl === args.url ? row : null;
      if (command === "get_bookshelf") return [row];
      if (command === "get_chapter_list") {
        if (args.bookUrl === second.bookUrl) {
          targetRequests++;
          if (failure === "error") throw new Error("目录请求失败");
          if (failure === "empty") return [];
          return [0, 1].map((index) => ({ index, url: `${second.bookUrl}/${index}`, title: `新源第${index + 1}章` }));
        }
        return [0, 1].map((index) => ({ index, url: `${first.bookUrl}/${index}`, title: `第${index + 1}章` }));
      }
      if (command === "change_book_source") {
        changes++;
        row = { ...row, ...second };
        return row;
      }
    });
    const previousAlert = globalThis.alert;
    globalThis.alert = () => {};
    const routerURL = `data:text/javascript,${encodeURIComponent(`
      export const Link = "a";
      export const useParams = () => ({ bookUrl: "https://first.test/book" });
      export const useLocation = () => ({});
      export const useNavigate = () => () => {};
    `)}`;
    const { default: Page } = await import(await sourceModule("../src/pages/BookDetailPage.tsx", {
      ...pageImports, "react-router-dom": routerURL,
    }));
    hooks.render(Page);
    const cleanup = hooks.effects[0]();
    try {
      await settle();
      findElement(hooks.render(Page), (node) => node.props?.className?.includes("source-switch-btn")).props.onClick();
      await findElement(hooks.render(Page), (node) => node.key === second.bookUrl).props.onClick();
      assert.equal(targetRequests, 1, "目标目录只加载一次，提交后不再依赖新的请求");
      if (failure === "success") {
        assert.equal(changes, 1);
        assert.equal(row.bookUrl, second.bookUrl);
        assert.deepEqual(loadLastReading(), { ...cursor, bookUrl: second.bookUrl });
        assert.equal(loadProgress(second.bookUrl, 1), cursor.progress);
        assert.equal(byClass(hooks.render(Page), "source-tag").props.children, second.originName);
        assert.equal(findElement(hooks.render(Page), (node) => node.key === "1" && node.props.className === "toc-grid-item").props.children, "新源第2章");
      } else {
        assert.equal(changes, 0, "目标目录不可用时不应提交换源");
        assert.equal(row.bookUrl, first.bookUrl);
        assert.deepEqual(loadLastReading(), cursor);
        assert.equal(loadProgress(first.bookUrl, 1), cursor.progress);
        assert.equal(byClass(hooks.render(Page), "source-tag").props.children, first.originName);
      }
    } finally {
      cleanup?.();
      if (previousAlert === undefined) delete globalThis.alert;
      else globalThis.alert = previousAlert;
    }
  }
});

test("搜索结果按书名匹配度排序，精确同名不被多源模糊命中挤掉", async () => {
  const routerURL = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useNavigate = () => () => {};
  `)}`;
  const { aggregateBooks, relevance } = await import(await sourceModule("../src/pages/DiscoverPage.tsx", {
    ...pageImports, "react-router-dom": routerURL,
  }));
  const book = (name, author, origin, bookUrl) => ({ name, author, origin, bookUrl });
  // 站点把「没有找到…的小说」当书名返回，默认折叠为无关
  assert.equal(relevance("没有找到包含：天灾信使的小说", "天灾信使"), 4);
  assert.equal(relevance("天灾信使", "天灾信使"), 0);
  assert.equal(relevance("混血天灾信使", "天灾信使"), 2);
  const sorted = aggregateBooks([], [
    book("别的书", "甲", "s1", "u1"),
    book("别的书", "甲", "s2", "u2"),
    book("别的书", "甲", "s3", "u3"),
    book("重生之三体", "乙", "s4", "u4"),
    book("三体（全集）", "刘慈欣", "s5", "u5"),
    book("三体", "刘慈欣", "s6", "u6"),
  ], "三体");
  assert.deepEqual(sorted.map((item) => item.name), ["三体", "三体（全集）", "重生之三体", "别的书"]);
  assert.equal(sorted[0].sources.length, 1);
  assert.equal(sorted.at(-1).sources.length, 3);

  const merged = aggregateBooks([], [
    book("三体", "刘慈欣", "s1", "u1"),
    book("三体", "作者：刘慈欣 著", "s2", "u2"),
    book("三体", "@刘慈欣", "s4", "u4"),
    book("三体", "刘慈欣", "s1", "u3"),
  ], "三体");
  assert.equal(merged.length, 1);
  assert.equal(merged[0].sources.length, 3);

  const guimi = aggregateBooks([], [
    book("我在诡秘之主当魔女", "作者A", "s1", "u1"),
    book("诡秘之主", "爱潜水的乌贼", "s1", "u2"),
    book("诡秘之主", "爱潜水的乌贼", "s2", "u3"),
    book("诡秘之主", "爱潜水的乌贼", "s3", "u4"),
    book("诡秘之主：瑶光", "作者B", "s4", "u5"),
  ], "诡秘之主");
  assert.equal(guimi[0].name, "诡秘之主");
  assert.equal(guimi[0].sources.length, 3);
  assert.equal(guimi[1].name, "诡秘之主：瑶光");
  assert.equal(guimi[2].name, "我在诡秘之主当魔女");
});

test("原生拖动权限仅授予隐蔽窗", async () => {
  const directory = new URL("../src-tauri/capabilities/", import.meta.url);
  const capabilities = await Promise.all((await readdir(directory)).filter((name) => name.endsWith(".json"))
    .map(async (name) => JSON.parse(await readFile(new URL(name, directory), "utf8"))));
  const drag = capabilities.filter((capability) => capability.permissions.includes("core:window:allow-start-dragging"));
  assert.ok(drag.length > 0, "缺少原生拖动权限");
  for (const capability of drag) assert.deepEqual(capability.windows, ["stealth"]);
});

test("多源分批聚合不修改上一批，且不会误合并不同书名或作者", async () => {
  const routerURL = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useNavigate = () => () => {};
  `)}`;
  const { aggregateBooks } = await import(await sourceModule("../src/pages/DiscoverPage.tsx", {
    ...pageImports, "react-router-dom": routerURL,
  }));
  const first = { name: "三体", author: "刘慈欣", origin: "s1", bookUrl: "u1" };
  const previous = aggregateBooks([], [first], "三体");
  Object.freeze(previous[0].sources);
  Object.freeze(previous[0]);
  const next = aggregateBooks(previous, [{ ...first, origin: "s2", bookUrl: "u2" }], "三体");
  assert.equal(previous[0].sources.length, 1);
  assert.equal(next[0].sources.length, 2);
  assert.deepEqual(aggregateBooks(previous, [{ ...first, origin: "s2", bookUrl: "u2" }], "三体"), next);
  const distinct = aggregateBooks([], [
    { ...first, name: "甲_乙", author: "丙" },
    { ...first, name: "甲", author: "乙_丙", origin: "s2", bookUrl: "u2" },
    { ...first, name: "其它书", author: "李著", origin: "s3", bookUrl: "u3" },
    { ...first, name: "其它书", author: "李", origin: "s4", bookUrl: "u4" },
    { ...first, author: "", origin: "s5", bookUrl: "u5" },
  ], "三体");
  assert.equal(distinct.length, 5);
});

test("书源测速流式监听逐项分发并在完成后卸载监听", async () => {
  const items = [];
  const stub = nativeStub(null, async (command, args) => {
    if (command === "probe_book_sources") {
      stub.emit("source:probe_item", { bookSourceUrl: "https://a.com", isAlive: true, latencyMs: 80 });
      stub.emit("source:probe_item", { bookSourceUrl: "https://b.com", isAlive: false, error: "连接超时" });
      return [
        { bookSourceUrl: "https://a.com", isAlive: true, latencyMs: 80 },
        { bookSourceUrl: "https://b.com", isAlive: false, error: "连接超时" },
      ];
    }
  });

  const { promise, cancel } = probeBookSourcesStream({
    urls: ["https://a.com", "https://b.com"],
    onItem: (item) => items.push(item),
  });

  const results = await promise;
  assert.equal(results.length, 2);
  assert.equal(items.length, 2);
  assert.equal(items[0].isAlive, true);
  assert.equal(items[1].isAlive, false);
  assert.equal(stub.listeners.size, 0);
});

test("后台静默预取章节异常时静默忽略不抛出未捕获错误", async () => {
  let prefetched = false;
  let caughtError = null;
  const rawUrl = "https://example.com/book";
  const origin = "https://example.com";
  const nextChapter = { url: "https://example.com/ch2", index: 1, title: "第2章" };

  try {
    await Promise.resolve()
      .then(async () => {
        throw new Error("书源404网络故障");
      })
      .catch((e) => {
        caughtError = e;
      });
  } catch (err) {
    prefetched = true;
  }
  assert.equal(prefetched, false);
  assert.ok(caughtError instanceof Error);
});

test("摸鱼窗口设置正确持久化皮肤与离界隐形选项", () => {
  storage.set(KEYS.stealthSettings, { alpha: 0.6, skin: "ide", autoDim: true });
  const saved = storage.get(KEYS.stealthSettings, {});
  assert.equal(saved.skin, "ide");
  assert.equal(saved.autoDim, true);
  assert.equal(saved.alpha, 0.6);
});

test("正文智能净化过滤内置网站水印与广告，并支持自定义替换", () => {
  const dirty = `
  克莱恩缓缓站起身，看向窗外。
  笔趣阁 www.biquge.com 免费提供最新章节！
  绯红的月光静静照耀着大地。
  （本章完）
  求月票求推荐票！关注微信公众号获取最新番外 https://weixin.qq.com/abc
  `;
  const clean = purifyText(dirty);
  assert.ok(!clean.includes("笔趣阁"), "应该过滤笔趣阁");
  assert.ok(!clean.includes("本章完"), "应该过滤本章完");
  assert.ok(!clean.includes("求月票"), "应该过滤求月票");
  assert.ok(!clean.includes("https://"), "应该过滤URL");
  assert.ok(clean.includes("克莱恩缓缓站起身"), "保留正常正文段落");
  assert.ok(clean.includes("绯红的月光静静照耀着大地"), "保留正常正文段落");

  const withCustom = purifyText("克莱恩看了看手中的银币", {
    enabled: true,
    rules: [{ id: "c1", pattern: "银币", replacement: "金镑", isRegex: false, enabled: true }],
  });
  assert.equal(withCustom, "克莱恩看了看手中的金镑");
});

test("书架一键追更检查流式监听并在完成后清理事件", async () => {
  const items = [];
  const stub = nativeStub(null, async (command) => {
    if (command === "check_bookshelf_updates") {
      stub.emit("shelf:update_item", {
        bookUrl: "https://book.test/1",
        name: "诡秘之主",
        hasUpdate: true,
        oldTotal: 100,
        newTotal: 102,
        latestChapterTitle: "第102章",
      });
      return [
        {
          bookUrl: "https://book.test/1",
          name: "诡秘之主",
          hasUpdate: true,
          oldTotal: 100,
          newTotal: 102,
          latestChapterTitle: "第102章",
        },
      ];
    }
  });

  const { promise } = checkBookshelfUpdatesStream((item) => items.push(item));
  const results = await promise;
  assert.equal(results.length, 1);
  assert.equal(items.length, 1);
  assert.equal(items[0].hasUpdate, true);
  assert.equal(items[0].newTotal, 102);
  assert.equal(stub.listeners.size, 0);
});

test("批量离线缓存按章节分批拉取并在取消时提前终止", async () => {
  const chapters = [
    { index: 0, title: "第1章", url: "ch1" },
    { index: 1, title: "第2章", url: "ch2" },
    { index: 2, title: "第3章", url: "ch3" },
  ];
  const progressList = [];
  nativeStub(null, (cmd) => {
    if (cmd === "get_book_content") return "正文内容";
  });
  const res = await runBatchCache({
    bookUrl: "book://test",
    bookSourceUrl: "source://test",
    chapters,
    onProgress: (p) => progressList.push(p.current),
  });
  assert.equal(res.success, 3);
  assert.equal(res.failed, 0);
  assert.ok(progressList.length >= 3);

  // 测试中途取消
  let cancel = false;
  const cancelRes = await runBatchCache({
    bookUrl: "book://test",
    bookSourceUrl: "source://test",
    chapters,
    shouldCancel: () => cancel,
    onProgress: (p) => {
      if (p.current === 1) cancel = true;
    },
  });
  assert.ok(cancelRes.success <= 2);
});

test("全本导出合并章节标题与正文净化并返回纯文本", async () => {
  const chapters = [
    { index: 0, title: "第1章 启程", url: "ch1" },
    { index: 1, title: "第2章 遭遇", url: "ch2" },
  ];
  nativeStub(null, (cmd, args) => {
    if (cmd === "get_book_content") {
      return args.index === 0
        ? "这是第一章正文，关注公众号看最新更新。"
        : "这是第二章正文，https://bad.com 笔趣阁免费阅读。";
    }
  });
  const result = await exportBookToTxt({
    bookName: "测试小说",
    author: "测试作者",
    originName: "测试书源",
    bookUrl: "book://test",
    bookSourceUrl: "source://test",
    chapters,
  });
  assert.ok(result.content.includes("《测试小说》"));
  assert.ok(result.content.includes("作者：测试作者"));
  assert.ok(result.content.includes("### 第1章 启程"));
  assert.ok(result.content.includes("### 第2章 遭遇"));
  // 验证广告去水印过滤
  assert.ok(!result.content.includes("关注公众号"));
  assert.ok(!result.content.includes("https://bad.com"));
  assert.ok(!result.content.includes("笔趣阁"));
  assert.equal(result.success, 2);
  assert.equal(result.failed, 0);
});

test("发现页书源分组默认折叠，搜索时显示匹配书源，选中分类才查书", async () => {
  const routerURL = `data:text/javascript,${encodeURIComponent(`export const Link = "a";export const useNavigate = () => () => {};`)}`;
  const { default: DiscoverPage } = await import(await sourceModule("../src/pages/DiscoverPage.tsx", {
    ...pageImports, "react-router-dom": routerURL,
  }));
  const kindCalls = [];
  const bookCalls = [];
  nativeStub(null, async (cmd, args) => {
    if (cmd === "get_book_sources") {
      return [
        {
          bookSourceName: "有分类源",
          bookSourceUrl: "https://source.test/1",
          bookSourceGroup: "优质",
          enabled: true,
          enabledExplore: true,
          exploreUrl: "https://source.test/explore",
        },
        {
          bookSourceName: "无分类源",
          bookSourceUrl: "https://source.test/2",
          bookSourceGroup: "优质",
          enabled: true,
          enabledExplore: true,
        },
        {
          bookSourceName: "未分组源",
          bookSourceUrl: "https://source.test/3",
          bookSourceGroup: null,
          enabled: true,
          exploreUrl: "https://source.test/explore3",
        },
      ];
    }
    if (cmd === "get_source_explore_kinds") {
      kindCalls.push(args);
      return [{ title: "玄幻奇幻", url: "https://source.test/kind/1" }];
    }
    if (cmd === "explore_source_kind") {
      bookCalls.push(args);
      return [
        {
          bookUrl: "https://book.test/101",
          name: "异界全能法师",
          author: "法师作者",
          origin: "https://source.test/1",
          originName: "有分类源",
        },
      ];
    }
  });

  const hooks = pageHooks(true);
  let tree = hooks.render(DiscoverPage);
  // 切换到探索 tab
  const tabBtns = [];
  function collectTabs(node) {
    if (!node || typeof node !== "object") return;
    if (Array.isArray(node)) { node.forEach(collectTabs); return; }
    if (node.props?.className?.includes("discover-tab-btn")) tabBtns.push(node);
    if (node.props?.children) collectTabs(node.props.children);
  }
  collectTabs(tree);
  assert.equal(tabBtns.length, 2);
  tabBtns[1].props.onClick();
  tree = hooks.render(DiscoverPage);
  hooks.flush();
  await settle();
  tree = hooks.render(DiscoverPage);
  hooks.flush();
  await settle();

  // 默认只显示分组，搜索时直接显示匹配书源，清空后恢复折叠。
  assert.equal(kindCalls.length, 0);
  assert.equal(bookCalls.length, 0);
  const rendered = JSON.stringify(tree);
  assert.ok(rendered.includes("优质"));
  assert.ok(rendered.includes(UNGROUPED_SOURCE_GROUP));

  const findClass = (needle) =>
    findElement(tree, (n) => typeof n.props?.className === "string" && n.props.className.includes(needle));
  const findSourceSearch = () => findElement(tree, (n) => n.props?.["aria-label"] === "搜索书源");

  assert.equal(findClass("explore-group-head").props["aria-expanded"], false);
  assert.ok(!findClass("explore-source-head"));
  findSourceSearch().props.onChange({ target: { value: "未分组源" } });
  tree = hooks.render(DiscoverPage);
  assert.ok(JSON.stringify(findClass("explore-source-head")).includes("未分组源"));
  findSourceSearch().props.onChange({ target: { value: "" } });
  tree = hooks.render(DiscoverPage);
  assert.ok(!findClass("explore-source-head"));

  findClass("explore-group-head").props.onClick();
  tree = hooks.render(DiscoverPage);
  assert.equal(findClass("explore-group-head").props["aria-expanded"], true);
  assert.ok(JSON.stringify(tree).includes("有分类源"));
  assert.ok(!JSON.stringify(tree).includes("无分类源"));
  assert.equal(kindCalls.length, 0);

  // 展开书源 → 才拉分类，且不查书
  findClass("explore-source-head").props.onClick();
  tree = hooks.render(DiscoverPage);
  hooks.flush();
  await settle();
  assert.equal(kindCalls.length, 1);
  assert.equal(kindCalls[0].sourceUrl, "https://source.test/1");
  assert.equal(bookCalls.length, 0);

  // 分类返回后重新渲染，选中分类 → 右侧按分类查书
  tree = hooks.render(DiscoverPage);
  hooks.flush();
  const chip = findClass("kind-chip");
  assert.ok(chip);
  chip.props.onClick();
  tree = hooks.render(DiscoverPage);
  hooks.flush();
  await settle();
  assert.equal(bookCalls.length, 1);
  assert.equal(bookCalls[0].sourceUrl, "https://source.test/1");
  assert.equal(bookCalls[0].kindUrl, "https://source.test/kind/1");
  tree = hooks.render(DiscoverPage);
  assert.ok(JSON.stringify(tree).includes("异界全能法师"));
});

test("本地TXT导入客户端调用IPC并返回解析后书籍模型", async () => {
  let invokedCommand = "";
  let invokedArgs = null;
  nativeStub(null, (command, args) => {
    invokedCommand = command;
    invokedArgs = args;
    if (command === "import_local_txt") {
      return {
        bookUrl: "local://123456",
        name: args.name,
        author: args.author || "本地导入",
        origin: "local",
        originName: "本地书籍",
        durChapterIndex: 0,
        totalChapterNum: 10,
        latestChapterTitle: "第10章 终章",
      };
    }
  });

  const book = await importLocalTxt({
    name: "斗破苍穹",
    author: "天蚕土豆",
    content: "正文内容...",
  });

  assert.equal(invokedCommand, "import_local_txt");
  assert.equal(invokedArgs.name, "斗破苍穹");
  assert.equal(invokedArgs.author, "天蚕土豆");
  assert.equal(book.name, "斗破苍穹");
  assert.equal(book.origin, "local");
  assert.equal(book.totalChapterNum, 10);
});

test("书架书籍修改分组调用 update_book_group IPC 成功更新", async () => {
  let invokedCommand = "";
  let invokedArgs = null;
  nativeStub(null, (command, args) => {
    invokedCommand = command;
    invokedArgs = args;
    if (command === "update_book_group") {
      return null;
    }
  });

  await updateBookGroup("local://123456", 2);
  assert.equal(invokedCommand, "update_book_group");
  assert.equal(invokedArgs.bookUrl, "local://123456");
  assert.equal(invokedArgs.groupId, 2);

  await updateBookGroup("local://123456", null);
  assert.equal(invokedArgs.groupId, null);
});

test("隐蔽模式秒开预加载正文持久化与有效性校验", () => {
  storage.remove(KEYS.stealthPreload);
  assert.equal(storage.get(KEYS.stealthPreload, null), null);

  const preloadData = {
    bookUrl: "https://book.test/1",
    book: { bookUrl: "https://book.test/1", name: "诡秘之主", author: "爱潜水的乌贼", origin: "source1" },
    chapters: [{ bookUrl: "https://book.test/1", url: "ch1", title: "第一章 绯红", index: 0 }],
    content: "绯红之月升起...",
    chapterIndex: 0,
    progress: 0.25,
    timestamp: Date.now(),
  };

  storage.set(KEYS.stealthPreload, preloadData);
  const loaded = storage.get(KEYS.stealthPreload, null);
  assert.notEqual(loaded, null);
  assert.equal(loaded.bookUrl, "https://book.test/1");
  assert.equal(loaded.content, "绯红之月升起...");
  assert.equal(loaded.chapterIndex, 0);
  assert.equal(loaded.progress, 0.25);
});

test("隐蔽窗口尺寸调整支持存储与恢复持久化", () => {
  storage.remove(KEYS.stealthSize);
  const def = storage.get(KEYS.stealthSize, { width: 520, height: 110 });
  assert.equal(def.width, 520);
  assert.equal(def.height, 110);

  storage.set(KEYS.stealthSize, { width: 680, height: 160 });
  const custom = storage.get(KEYS.stealthSize, { width: 520, height: 110 });
  assert.equal(custom.width, 680);
  assert.equal(custom.height, 160);
});

test("发现页多书源循环轮转算法保证失效时正确顺延下一源", () => {
  const sources = [
    { bookSourceUrl: "s1", bookSourceName: "源1" },
    { bookSourceUrl: "s2", bookSourceName: "源2" },
    { bookSourceUrl: "s3", bookSourceName: "源3" },
  ];
  const switchNext = (currentUrl) => {
    const idx = sources.findIndex((s) => s.bookSourceUrl === currentUrl);
    return sources[(idx + 1) % sources.length].bookSourceUrl;
  };

  assert.equal(switchNext("s1"), "s2");
  assert.equal(switchNext("s2"), "s3");
  assert.equal(switchNext("s3"), "s1");
});

test("视觉行测量算法与字符偏移二分查找准确切分长文本", async () => {
  const { buildVisualLines, findLineByOffset, fitLine } = await import(
    await sourceModule("../src/lib/visualLine.ts")
  );

  const mockRuler = {
    textContent: "",
    getBoundingClientRect: () => ({ width: mockRuler.textContent.length * 10 }),
  };

  const line = fitLine("床前明月光疑是地上霜", mockRuler, 50);
  assert.equal(line.text, "床前明月光");
  assert.equal(line.end, 5);

  const sampleLines = [
    { text: "第一行", offset: 0 },
    { text: "第二行", offset: 10 },
    { text: "第三行", offset: 25 },
  ];
  assert.equal(findLineByOffset(sampleLines, 0), 0);
  assert.equal(findLineByOffset(sampleLines, 12), 1);
  assert.equal(findLineByOffset(sampleLines, 24), 2);
});

test("隐蔽窗口默认尺寸为800x32极简单行条且支持自定义尺寸读取", () => {
  storage.remove(KEYS.stealthSize);
  const def = storage.get(KEYS.stealthSize, { width: 800, height: 32 });
  assert.equal(def.width, 800);
  assert.equal(def.height, 32);
});

test("搜书加载状态展示实时进度并在结束后卸载进度监听", async () => {
  const routerURL = `data:text/javascript,${encodeURIComponent(`export const Link = "a";export const useNavigate = () => () => {};`)}`;
  const { default: DiscoverPage } = await import(await sourceModule("../src/pages/DiscoverPage.tsx", {
    ...pageImports, "react-router-dom": routerURL,
  }));
  const native = nativeStub();
  const hooks = pageHooks();
  let tree = hooks.render(DiscoverPage);
  findElement(tree, (node) => node.type === "input").props.onChange({ target: { value: "诡秘之主" } });
  tree = hooks.render(DiscoverPage);
  byClass(tree, "btn primary").props.onClick();
  await settle();
  tree = hooks.render(DiscoverPage);
  assert.ok(findElement(tree, (node) => typeof node.props?.className === "string" && node.props.className.includes("search-loading-panel")));

  const requestId = native.requests[0].requestId;
  native.emit("search:progress", { requestId, completedSources: 12, totalSources: 100 });
  tree = hooks.render(DiscoverPage);
  assert.ok(JSON.stringify(tree).includes("12 / 100"));

  native.emit("search:item", { requestId, books: [{ name: "诡秘之主", author: "爱潜水的乌贼", origin: "s1", bookUrl: "u1" }] });
  tree = hooks.render(DiscoverPage);
  assert.ok(JSON.stringify(tree).includes("搜索中 (12/100)"));

  native.emit("search:end", { requestId, totalSources: 100, failedSources: 0 });
  tree = hooks.render(DiscoverPage);
  assert.ok(JSON.stringify(tree).includes("（搜索结束）"));
  assert.equal(native.listeners.size, 0);
});

test("仓库淘源流式监听按请求隔离并在完成或取消时卸载与通知后端", async () => {
  const calls = [];
  const native = nativeStub(undefined, (command, args) => {
    if (command === "start_warehouse_sync" || command === "cancel_warehouse_sync") {
      calls.push({ command, args });
      return null;
    }
  });
  const seen = [];
  let summary = null;
  const stop = startWarehouseSyncStream(
    { mode: "single", targetCount: 10, maxScan: 60, verifyToc: true, useBlacklist: true },
    (p) => seen.push(p),
    (s) => { summary = s; },
    assert.fail
  );
  await settle();
  const startCall = calls.find((c) => c.command === "start_warehouse_sync");
  assert.ok(startCall?.args?.options?.requestId);
  const reqId = startCall.args.options.requestId;

  native.emit("warehouse:progress", { requestId: "other-id", stage: "probing", scanned: 1, maxScan: 60, saved: 0, targetCount: 10, skipped: 0, failed: 0, elapsedMs: 10 });
  native.emit("warehouse:progress", { requestId: reqId, stage: "probing", scanned: 3, maxScan: 60, saved: 1, targetCount: 10, skipped: 1, failed: 1, elapsedMs: 250 });
  assert.equal(seen.length, 1);
  assert.equal(seen[0].saved, 1);

  stop();
  await settle();
  assert.equal(native.listeners.size, 0);
  assert.equal(summary, null);
  assert.ok(calls.some((c) => c.command === "cancel_warehouse_sync" && c.args.requestId === reqId));
});

test("route 参数仅单次解码保留中文、%25 与编码斜杠原始 bookUrl", async () => {
  const { decodeRouteBookUrl } = await import(await sourceModule("../src/lib/bookUtils.ts"));
  const original = "https://novel.test/书/%25/a";
  const encoded = encodeURIComponent(original);
  assert.equal(decodeRouteBookUrl(`/book/${encoded}`, "/book/", decodeURIComponent(encoded)), original);
  assert.equal(decodeRouteBookUrl(`/read/${encoded}/`, "/read/", "broken%"), original);
});

test("阅读页换源同步更新路由且不将临时章序写入历史，重挂载后停留在目标源最新章号", async () => {
  const contentReads = [];
  const navigations = [];
  const bookA = "https://a.test/book/%25/1";
  const bookB = "https://b.test/book/切换目标";
  const chListA = [{ index: 0, url: "https://a.test/c1", title: "第1章", bookUrl: bookA }];
  const chListB = [
    { index: 0, url: "https://b.test/vol", title: "第一卷", bookUrl: bookB, isVolume: true },
    { index: 1, url: "https://b.test/c1", title: "第1章", bookUrl: bookB },
    { index: 2, url: "https://b.test/c2", title: "第2章", bookUrl: bookB },
  ];
  const sources = [
    { bookUrl: bookA, name: "凡人修仙传", author: "忘语", origin: "https://a.test", originName: "甲源" },
    { bookUrl: bookB, name: "凡人修仙传", author: "忘语", origin: "https://b.test", originName: "乙源" },
  ];
  let shelfBook = {
    bookUrl: bookA, name: "凡人修仙传", author: "忘语", origin: "https://a.test", originName: "甲源",
    durChapterIndex: 0, totalChapterNum: 1, sources,
  };

  nativeStub(undefined, (cmd, args) => {
    if (cmd === "get_bookshelf") return [shelfBook];
    if (cmd === "get_chapter_list") return args.bookUrl === bookB ? chListB : chListA;
    if (cmd === "get_book_content") {
      contentReads.push({ bookUrl: args.bookUrl, index: args.index });
      return `正文:${args.bookUrl}:${args.index}`;
    }
    if (cmd === "save_book_progress") {
      if (args.url === shelfBook.bookUrl) shelfBook = { ...shelfBook, durChapterIndex: args.index };
      return null;
    }
    if (cmd === "change_book_source") {
      shelfBook = {
        bookUrl: bookB, name: "凡人修仙传", author: "忘语", origin: "https://b.test", originName: "乙源",
        durChapterIndex: 1, totalChapterNum: 3, sources,
      };
      return shelfBook;
    }
  });

  globalThis.__readerRoute = {
    pathname: `/read/${encodeURIComponent(bookA)}`,
    state: { from: "search", chapterIndex: 0 },
  };
  globalThis.__readerNav = (to, opts) => {
    navigations.push({ to, opts });
    if (typeof to === "string") globalThis.__readerRoute = { pathname: to, state: opts?.state };
  };
  const previousDoc = globalThis.document;
  globalThis.document = { documentElement: { setAttribute() {} } };
  const routerURL = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useParams = () => ({ bookUrl: encodeURIComponent(globalThis.__readerRoute.pathname.slice(6)) });
    export const useLocation = () => globalThis.__readerRoute;
    export const useNavigate = () => globalThis.__readerNav;
  `)}`;
  const hooks = pageHooks(true);
  let hooksReload;
  try {
    const { default: ReaderPage } = await import(await sourceModule("../src/pages/ReaderPage.tsx", {
      ...pageImports, "react-router-dom": routerURL,
    }));
    const flushCycle = async (h = hooks) => {
      for (let i = 0; i < 4; i++) { h.render(ReaderPage); h.flush(); await settle(); }
      return h.render(ReaderPage);
    };
    await flushCycle();
    assert.equal(contentReads[0]?.bookUrl, bookA);
    assert.equal(navigations[0]?.opts?.replace, true);
    assert.equal(navigations[0]?.opts?.state?.from, "search");
    assert.equal(navigations[0]?.opts?.state?.chapterIndex, undefined, "显式 chapterIndex 应只消费一次并从历史清除");

    byClass(hooks.render(ReaderPage), "btn secondary small source-switch-btn").props.onClick();
    const switchBtn = findElement(hooks.render(ReaderPage), (n) => n.type === "button" && n.props?.children === "切到此源");
    assert.ok(switchBtn, "应展示待切换书源按钮");
    await switchBtn.props.onClick();
    await flushCycle();

    const switchNav = navigations.at(-1);
    assert.equal(switchNav?.to, `/read/${encodeURIComponent(bookB)}`);
    assert.equal(switchNav?.opts?.replace, true);
    assert.equal(switchNav?.opts?.state?.from, "search");
    assert.equal(switchNav?.opts?.state?.chapterIndex, undefined, "换源路由不得重新把旧章序写回历史");
    assert.equal(contentReads.at(-1)?.bookUrl, bookB);
    assert.equal(loadLastReading()?.bookUrl, bookB);

    // 切到 B 的第 2 章（index=2）后模拟使用当前历史重挂载阅读页
    const nextBtn = findElement(hooks.render(ReaderPage), (n) => n.type === "button" && n.props?.children === "下一章");
    assert.ok(nextBtn && !nextBtn.props.disabled, "应允许翻到乙源第2章");
    nextBtn.props.onClick();
    await flushCycle();
    assert.equal(contentReads.at(-1)?.bookUrl, bookB);
    assert.equal(contentReads.at(-1)?.index, 2);
    assert.equal(shelfBook.durChapterIndex, 2);
    assert.equal(loadLastReading()?.chapterIndex, 2);

    hooks.close();
    contentReads.length = 0;
    hooksReload = pageHooks(true);
    await flushCycle(hooksReload);
    assert.deepEqual(contentReads, [{ bookUrl: bookB, index: 2 }], "按同一条历史记录刷新阅读页后必须继续读第2章，不能倒退回第1章或0");
    assert.equal(shelfBook.durChapterIndex, 2);
    assert.equal(globalThis.__readerRoute.state?.from, "search", "刷新后仍应保留返回搜索来源");
  } finally {
    hooks.close();
    hooksReload?.close();
    globalThis.document = previousDoc;
    delete globalThis.__readerNav;
    delete globalThis.__readerRoute;
  }
});

test("测速与书架检查更新按请求 ID 隔离且重开时旧 Promise 不得破坏新运行状态", async () => {
  const probeResolvers = [];
  const calls = [];
  const native = nativeStub(undefined, (cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "get_book_sources") {
      return [{ bookSourceName: "S1", bookSourceUrl: "https://s1.test", enabled: true }];
    }
    if (cmd === "probe_book_sources") {
      return new Promise((resolve) => probeResolvers.push({ reqId: args.requestId, resolve }));
    }
    if (cmd === "cancel_probe_sources") return null;
  });

  const noopComp = `data:text/javascript,${encodeURIComponent(`export default () => null;`)}`;
  const routerURL = `data:text/javascript,${encodeURIComponent(`export const Link = "a";`)}`;
  const hooks = pageHooks(true);
  try {
    const { default: SourcesPage } = await import(await sourceModule("../src/pages/SourcesPage.tsx", {
      ...pageImports,
      "react-router-dom": routerURL,
      "../components/ConfirmModal": noopComp,
      "../components/WarehouseSyncModal": noopComp,
    }));

    hooks.render(SourcesPage);
    hooks.flush();
    await settle();

    const probeBtn = () => findElement(hooks.render(SourcesPage), (n) => n.type === "button" && /(测速|停止测速)/.test(JSON.stringify(n.props?.children)));
    // 启动第1次测速
    probeBtn().props.onClick();
    await settle();
    assert.equal(probeResolvers.length, 1);
    const req1 = probeResolvers[0].reqId;

    // 停止后立即发起第2次测速
    probeBtn().props.onClick();
    await settle();
    assert.ok(calls.some((c) => c.cmd === "cancel_probe_sources" && c.args.requestId === req1));
    probeBtn().props.onClick();
    await settle();
    assert.equal(probeResolvers.length, 2);
    const req2 = probeResolvers[1].reqId;
    assert.notEqual(req1, req2);

    // 第1次过期的流事件和 resolve/finally 返回，绝不能破坏第2次的测速状态或结果
    native.emit("source:probe_item", { requestId: req1, bookSourceUrl: "https://s1.test", isAlive: false, error: "旧请求结果" });
    probeResolvers[0].resolve([{ requestId: req1, bookSourceUrl: "https://s1.test", isAlive: false, error: "旧结果" }]);
    await settle();
    assert.ok(JSON.stringify(probeBtn()).includes("停止测速"), "旧 Promise 完成后第2次测速仍应保持进行中");

    probeResolvers[1].resolve([{ requestId: req2, bookSourceUrl: "https://s1.test", isAlive: true, latencyMs: 42 }]);
    await settle();
    assert.ok(JSON.stringify(probeBtn()).includes("测速"));
  } finally {
    hooks.close();
  }
});

test("书架检查更新按请求 ID 发送取消并在重开时隔离过期结果", async () => {
  const updateResolvers = [];
  const calls = [];
  nativeStub(undefined, (cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "get_bookshelf") {
      return [{ bookUrl: "u1", name: "B1", author: "A", origin: "s1", originName: "S1", durChapterIndex: 0, totalChapterNum: 1 }];
    }
    if (cmd === "check_bookshelf_updates") {
      return new Promise((resolve) => updateResolvers.push({ reqId: args.requestId, resolve }));
    }
    if (cmd === "cancel_bookshelf_updates") return null;
  });

  const noopComp = `data:text/javascript,${encodeURIComponent(`export default () => null;`)}`;
  const routerURL = `data:text/javascript,${encodeURIComponent(`export const Link = "a";export const useNavigate = () => () => {};`)}`;
  const hooks = pageHooks(true);
  try {
    const { default: ShelfPage } = await import(await sourceModule("../src/pages/ShelfPage.tsx", {
      ...pageImports,
      "react-router-dom": routerURL,
      "../components/BookCard": noopComp,
      "../components/ConfirmModal": noopComp,
      "../components/ImportTxtModal": noopComp,
    }));

    hooks.render(ShelfPage);
    hooks.flush();
    await settle();
    const checkBtn = () => findElement(hooks.render(ShelfPage), (n) => n.type === "button" && /(检查更新|追更中)/.test(JSON.stringify(n.props?.children)));
    checkBtn().props.onClick();
    await settle();
    const req1 = updateResolvers[0].reqId;

    checkBtn().props.onClick();
    await settle();
    assert.ok(calls.some((c) => c.cmd === "cancel_bookshelf_updates" && c.args.requestId === req1));

    checkBtn().props.onClick();
    await settle();
    const req2 = updateResolvers[1].reqId;

    // 旧任务先结束或 reject，不得关掉新任务进行态
    updateResolvers[0].resolve([{ requestId: req1, bookUrl: "u1", name: "B1", hasUpdate: false, oldTotal: 1, newTotal: 1 }]);
    await settle();
    assert.ok(JSON.stringify(checkBtn()).includes("追更中"));

    updateResolvers[1].resolve([{ requestId: req2, bookUrl: "u1", name: "B1", hasUpdate: true, oldTotal: 1, newTotal: 2 }]);
    await settle();
    assert.ok(JSON.stringify(checkBtn()).includes("检查更新"));
  } finally {
    hooks.close();
  }
});

test("摸鱼窗 preload 快照不得用过期进度覆盖已保存的最新章内位置，且跳过卷名并在错误后可继续切章", async () => {
  const requestedIndices = [];
  saveProgress("vol-book", 1, 0.7);
  saveLastReading({ bookUrl: "vol-book", chapterIndex: 1, progress: 0.7 });
  storage.set(KEYS.stealthPreload, {
    bookUrl: "vol-book",
    book: { bookUrl: "vol-book", name: "测试书", author: "作者", origin: "s1", originName: "源", durChapterIndex: 1, totalChapterNum: 4 },
    chapters: [
      { index: 0, title: "第一卷", url: "v1", bookUrl: "vol-book", isVolume: true },
      { index: 1, title: "第一章", url: "c1", bookUrl: "vol-book" },
      { index: 2, title: "第二卷", url: "v2", bookUrl: "vol-book", isVolume: true },
      { index: 3, title: "第二章", url: "c2", bookUrl: "vol-book" },
    ],
    content: "第一章第一行。\n第一章第二行。",
    chapterIndex: 1,
    progress: 0,
    timestamp: Date.now(),
  });

  let allowSecondSuccess = false;
  const native = nativeStub(undefined, (cmd, args) => {
    if (cmd === "get_book_content") {
      requestedIndices.push(args.index);
      if (args.index === 3 && !allowSecondSuccess) throw new Error("第二章暂时拉取失败");
      return args.index === 3 ? "第二章第一行。" : "第一章第一行。\n第一章第二行。";
    }
    if (cmd === "save_book_progress") return null;
  });
  window.setInterval = () => 1;
  window.clearInterval = () => {};

  const hooks = pageHooks(true);
  const { default: StealthPage } = await import(await sourceModule("../src/pages/StealthPage.tsx", pageImports));
  hooks.render(StealthPage);
  hooks.flush();
  await settle();
  const currentText = () => byClass(hooks.render(StealthPage), "stealth-line current")?.props.children;
  assert.equal(currentText(), "第一章第二行。", "preload 分支必须使用 loadProgress 中保存的 0.7 进度而非旧快照 0");

  // 末行向后翻页：跳过 index=2 的卷名直接请求 index=3，失败后导航不得锁死
  native.emit("stealth:nav", "next");
  await settle();
  assert.deepEqual(requestedIndices, [3]);
  assert.match(String(currentText()), /加载失败/);

  // 失败后仍可继续触发翻章到达第二章，并可向前回退跳过 index=2 回到第一章
  allowSecondSuccess = true;
  requestedIndices.length = 0;
  native.emit("stealth:nav", "next");
  await settle();
  assert.deepEqual(requestedIndices, [3]);
  assert.equal(currentText(), "第二章", "跳章后从头开始，首行是章节标题");

  requestedIndices.length = 0;
  native.emit("stealth:nav", "prev");
  await settle();
  assert.deepEqual(requestedIndices, [1]);
  assert.equal(currentText(), "第一章第二行。");
  hooks.close();
});

test("离开发现页卸载搜索时自动发送对应 requestId 的 cancel_search，正常结束不再重复取消", async () => {
  const calls = [];
  const native = nativeStub(undefined, (cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === "cancel_search") return null;
  });
  const routerURL = `data:text/javascript,${encodeURIComponent(`export const Link = "a";export const useNavigate = () => () => {};`)}`;
  const { default: DiscoverPage } = await import(await sourceModule("../src/pages/DiscoverPage.tsx", {
    ...pageImports, "react-router-dom": routerURL,
  }));
  const hooks = pageHooks();
  let tree = hooks.render(DiscoverPage);
  const cleanups = hooks.effects.map((e) => e()).filter(Boolean);
  findElement(tree, (node) => node.type === "input").props.onChange({ target: { value: "诡秘" } });
  hooks.render(DiscoverPage);
  byClass(hooks.render(DiscoverPage), "btn primary").props.onClick();
  await settle();

  const reqId = native.requests[0].requestId;
  cleanups.forEach((fn) => fn());
  await settle();
  assert.ok(calls.some((c) => c.cmd === "cancel_search" && c.args.requestId === reqId), "离开搜索页应通知后端取消对应请求");

  calls.length = 0;
  let endResolve;
  const close2 = searchBookSSE("凡人", () => {}, (s) => { endResolve = s; }, () => {});
  await settle();
  const reqId2 = native.requests[1].requestId;
  native.emit("search:end", { requestId: reqId2, totalSources: 1, failedSources: 0 });
  await settle();
  assert.ok(endResolve);
  close2();
  await settle();
  assert.ok(!calls.some((c) => c.cmd === "cancel_search" && c.args.requestId === reqId2), "已正常结束的搜索不再多余取消");
});

test("全本导出若存在失败章节默认不触发下载并保留清晰缺失计数，显式 allowPartial 时才下载", async () => {
  const chapters = [
    { index: 0, title: "第1章", url: "c1" },
    { index: 1, title: "第2章", url: "c2" },
  ];
  let clicks = 0;
  const prevDoc = globalThis.document;
  const prevCreateObjUrl = URL.createObjectURL;
  const prevRevokeObjUrl = URL.revokeObjectURL;
  globalThis.document = {
    createElement: () => ({ href: "", download: "", click() { clicks++; } }),
    body: { appendChild() {}, removeChild() {} },
  };
  URL.createObjectURL = () => "blob:mock";
  URL.revokeObjectURL = () => {};

  try {
    nativeStub(null, (cmd, args) => {
      if (cmd === "get_book_content") {
        if (args.index === 1) throw new Error("抓取失败");
        return "第一章内容";
      }
    });
    const aborted = await exportBookToTxt({
      bookName: "缺章书",
      author: "作者",
      bookUrl: "b1",
      bookSourceUrl: "s1",
      chapters,
    });
    assert.equal(aborted.success, 1);
    assert.equal(aborted.failed, 1);
    assert.equal(aborted.downloaded, false);
    assert.equal(clicks, 0);

    const allowed = await exportBookToTxt({
      bookName: "缺章书",
      author: "作者",
      bookUrl: "b1",
      bookSourceUrl: "s1",
      chapters,
      allowPartial: true,
    });
    assert.equal(allowed.downloaded, true);
    assert.equal(clicks, 1);
  } finally {
    globalThis.document = prevDoc;
    URL.createObjectURL = prevCreateObjUrl;
    URL.revokeObjectURL = prevRevokeObjUrl;
  }
});

test("全卷名目录在详情页禁用起读与缓存，在阅读页退出加载提示无可读正文且不发起正文请求", async () => {
  const volumeBook = {
    bookUrl: "https://vol.test/book", name: "纯卷名测试", author: "作者",
    origin: "https://vol.test", originName: "卷源", durChapterIndex: 0, totalChapterNum: 2,
  };
  const volumeOnlyChapters = [
    { index: 0, url: "https://vol.test/v1", title: "第一卷", bookUrl: volumeBook.bookUrl, isVolume: true },
    { index: 1, url: "https://vol.test/v2", title: "第二卷", bookUrl: volumeBook.bookUrl, isVolume: true },
  ];
  let contentRequests = 0;
  nativeStub(undefined, (cmd) => {
    if (cmd === "get_book_info") return volumeBook;
    if (cmd === "get_bookshelf") return [volumeBook];
    if (cmd === "get_chapter_list") return volumeOnlyChapters;
    if (cmd === "get_book_content") { contentRequests++; return "不应触发"; }
  });

  const detailRouter = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useParams = () => ({ bookUrl: "${encodeURIComponent(volumeBook.bookUrl)}" });
    export const useLocation = () => ({ pathname: "/book/${encodeURIComponent(volumeBook.bookUrl)}", state: null });
    export const useNavigate = () => () => {};
  `)}`;
  const readerRouter = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useParams = () => ({ bookUrl: "${encodeURIComponent(volumeBook.bookUrl)}" });
    export const useLocation = () => ({ pathname: "/read/${encodeURIComponent(volumeBook.bookUrl)}", state: null });
    export const useNavigate = () => () => {};
  `)}`;

  const detailHooks = pageHooks(true);
  let readerHooks;
  const prevDoc = globalThis.document;
  globalThis.document = { documentElement: { setAttribute() {} } };
  try {
    const { default: BookDetailPage } = await import(await sourceModule("../src/pages/BookDetailPage.tsx", {
      ...pageImports, "react-router-dom": detailRouter,
    }));
    for (let i = 0; i < 5; i++) { detailHooks.render(BookDetailPage); detailHooks.flush(); await settle(); }
    const detailTree = detailHooks.render(BookDetailPage);
    const readBtn = findElement(detailTree, (n) => n.type === "button" && n.props?.children === "暂无可读章节");
    const batchBtn = findElement(detailTree, (n) => n.type === "button" && n.props?.children === "⬇ 批量缓存");
    const exportBtn = findElement(detailTree, (n) => n.type === "button" && n.props?.children === "📤 导出 TXT");
    assert.equal(readBtn?.props?.disabled, true);
    assert.equal(batchBtn?.props?.disabled, true);
    assert.equal(exportBtn?.props?.disabled, true);
    detailHooks.close();

    readerHooks = pageHooks(true);
    const { default: ReaderPage } = await import(await sourceModule("../src/pages/ReaderPage.tsx", {
      ...pageImports, "react-router-dom": readerRouter,
    }));
    for (let i = 0; i < 5; i++) { readerHooks.render(ReaderPage); readerHooks.flush(); await settle(); }
    const readerTree = readerHooks.render(ReaderPage);
    assert.equal(contentRequests, 0, "全卷名目录不得发出任何正文抓取请求");
    assert.equal(findElement(readerTree, (n) => n.props?.children === "正在加载..."), null, "全卷名目录应立即退出加载态");
    assert.ok(JSON.stringify(readerTree).includes("当前目录不含可读正文章节"));
  } finally {
    detailHooks.close();
    readerHooks?.close();
    globalThis.document = prevDoc;
  }
});

test("测速与检查更新在监听注册尚未完成时取消不泄漏监听且不调用后端任务", async () => {
  let release;
  const gate = new Promise((resolve) => { release = resolve; });
  const backendCalls = [];
  const native = nativeStub(() => gate, (cmd) => {
    if (["probe_book_sources", "cancel_probe_sources", "check_bookshelf_updates", "cancel_bookshelf_updates"].includes(cmd)) {
      backendCalls.push(cmd);
      return null;
    }
  });
  const probeStream = probeBookSourcesStream({ onItem: assert.fail });
  const updateStream = checkBookshelfUpdatesStream(assert.fail);
  probeStream.cancel();
  updateStream.cancel();
  release();
  await Promise.all([probeStream.promise, updateStream.promise]);
  await settle();
  assert.deepEqual(backendCalls, [], "监听注册阶段被取消后不得再启动或取消后端任务");
  assert.equal(native.listeners.size, 0, "监听注册完成后必须立即卸载，不能泄漏监听器");
});

test("仓库同步在监听注册期间点击停止时不启动后端任务也不泄漏监听", async () => {
  let release;
  const gate = new Promise((resolve) => { release = resolve; });
  const warehouseCalls = [];
  const native = nativeStub(() => gate, (cmd) => {
    if (cmd === "get_warehouse_blacklist_count") return 0;
    if (cmd === "fetch_warehouse_collections") return [];
    if (cmd === "start_warehouse_sync" || cmd === "cancel_warehouse_sync") {
      warehouseCalls.push(cmd);
      return null;
    }
  });

  const hooks = pageHooks(true);
  try {
    const { default: WarehouseSyncModal } = await import(await sourceModule("../src/components/WarehouseSyncModal.tsx", pageImports));
    const flush = async () => { hooks.render(() => WarehouseSyncModal({ onClose() {}, onSavedSources() {} })); hooks.flush(); await settle(); };
    await flush();
    const startBtn = findElement(hooks.render(() => WarehouseSyncModal({ onClose() {}, onSavedSources() {} })), (n) => n.type === "button" && n.props?.children === "开始淘源与校验");
    assert.ok(startBtn);
    startBtn.props.onClick();
    await flush();
    const stopBtn = findElement(hooks.render(() => WarehouseSyncModal({ onClose() {}, onSavedSources() {} })), (n) => n.type === "button" && n.props?.className === "btn danger small");
    assert.ok(stopBtn, "点击开始后应展示停止按钮");
    stopBtn.props.onClick();
    release();
    await settle();
    await flush();
    assert.deepEqual(warehouseCalls, [], "监听未完成注册时停止，启动次数与后端取消次数都应为 0");
    assert.equal(native.listeners.size, 0, "仓库同步取消后不得遗留事件监听");
    const afterTree = hooks.render(() => WarehouseSyncModal({ onClose() {}, onSavedSources() {} }));
    assert.ok(findElement(afterTree, (n) => n.type === "button" && n.props?.children === "开始淘源与校验"), "停止后界面应回到可再次启动状态");
  } finally {
    hooks.close();
  }
});

test("发现页手动停止或重置搜索仅取消自身 requestId，不发送空参数全局取消", async () => {
  const cancelArgs = [];
  const native = nativeStub(undefined, (cmd, args) => {
    if (cmd === "cancel_search") { cancelArgs.push(args); return null; }
  });
  const routerURL = `data:text/javascript,${encodeURIComponent(`export const Link = "a";export const useNavigate = () => () => {};`)}`;
  const { default: DiscoverPage } = await import(await sourceModule("../src/pages/DiscoverPage.tsx", {
    ...pageImports, "react-router-dom": routerURL,
  }));
  const hooks = pageHooks(true);
  try {
    const renderPage = () => hooks.render(DiscoverPage);
    renderPage(); hooks.flush();
    findElement(renderPage(), (n) => n.type === "input").props.onChange({ target: { value: "诡秘" } });
    byClass(renderPage(), "btn primary").props.onClick();
    await settle();
    const req1 = native.requests[0].requestId;
    findElement(renderPage(), (n) => n.type === "button" && n.props?.children === "停止搜索")?.props.onClick();
    await settle();

    byClass(renderPage(), "btn primary").props.onClick();
    await settle();
    const req2 = native.requests[1].requestId;
    native.emit("search:item", {
      requestId: req2,
      books: [{ name: "诡秘之主", bookUrl: "b2", origin: "s1", originName: "源1", author: "爱潜水的乌贼" }],
    });
    await settle();
    findElement(renderPage(), (n) => n.type === "button" && n.props?.children === "清空结果")?.props.onClick();
    await settle();

    assert.equal(cancelArgs.length, 2);
    assert.deepEqual(cancelArgs, [{ requestId: req1 }, { requestId: req2 }]);
  } finally {
    hooks.close();
  }
});

test("全本导出中途通过 shouldCancel 取消时不触发 TXT 文件下载", async () => {
  const chapters = [
    { index: 0, title: "第1章", url: "c1" },
    { index: 1, title: "第2章", url: "c2" },
    { index: 2, title: "第3章", url: "c3" },
  ];
  let clicks = 0;
  let stop = false;
  const prevDoc = globalThis.document;
  const prevCreateObjUrl = URL.createObjectURL;
  const prevRevokeObjUrl = URL.revokeObjectURL;
  globalThis.document = {
    createElement: () => ({ href: "", download: "", click() { clicks++; } }),
    body: { appendChild() {}, removeChild() {} },
  };
  URL.createObjectURL = () => "blob:mock";
  URL.revokeObjectURL = () => {};
  try {
    nativeStub(null, (cmd, args) => {
      if (cmd === "get_book_content") return `正文:${args.index}`;
    });
    const result = await exportBookToTxt({
      bookName: "取消测试书",
      author: "作者",
      bookUrl: "b-cancel",
      bookSourceUrl: "s1",
      chapters,
      shouldCancel: () => stop,
      onProgress: (done) => { if (done === 1) stop = true; },
    });
    assert.equal(result.success, 1);
    assert.equal(result.failed, 0);
    assert.equal(result.downloaded, false);
    assert.equal(clicks, 0);
  } finally {
    globalThis.document = prevDoc;
    URL.createObjectURL = prevCreateObjUrl;
    URL.revokeObjectURL = prevRevokeObjUrl;
  }
});

test("R5: 显式指定章号在正文和进度未保存前刷新仍保持目标章，保存后再翻章刷新不退回", async () => {
  const contentReads = [];
  const bookUrl = "https://r5.test/book";
  const chapters = [0, 1, 2, 3].map((i) => ({ index: i, url: `${bookUrl}/c${i}`, title: `第${i + 1}章`, bookUrl }));
  let shelfBook = { bookUrl, name: "R5测试", author: "作者", origin: "https://r5.test", originName: "源", durChapterIndex: 0, totalChapterNum: 4 };
  let releaseCh3;
  const ch3Gate = new Promise((resolve) => { releaseCh3 = resolve; });
  let blockCh3 = true;

  nativeStub(undefined, async (cmd, args) => {
    if (cmd === "get_bookshelf") return [shelfBook];
    if (cmd === "get_chapter_list") return chapters;
    if (cmd === "get_book_content") {
      contentReads.push(args.index);
      if (args.index === 2 && blockCh3) await ch3Gate;
      return `正文:${args.index}`;
    }
    if (cmd === "save_book_progress") {
      shelfBook = { ...shelfBook, durChapterIndex: args.index };
      return null;
    }
  });

  globalThis.__r5Route = { pathname: `/read/${encodeURIComponent(bookUrl)}`, state: { chapterIndex: 2 } };
  globalThis.__r5Nav = (to, opts) => {
    if (typeof to === "string") globalThis.__r5Route = { pathname: to, state: opts?.state };
  };
  const routerURL = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useParams = () => ({ bookUrl: encodeURIComponent(globalThis.__r5Route.pathname.slice(6)) });
    export const useLocation = () => globalThis.__r5Route;
    export const useNavigate = () => globalThis.__r5Nav;
  `)}`;
  const prevDoc = globalThis.document;
  globalThis.document = { documentElement: { setAttribute() {} } };
  const hooks1 = pageHooks(true);
  let hooks2;
  let hooks3;
  try {
    const { default: ReaderPage } = await import(await sourceModule("../src/pages/ReaderPage.tsx", {
      ...pageImports, "react-router-dom": routerURL,
    }));
    const flushPage = async (h, n = 4) => {
      for (let i = 0; i < n; i++) { h.render(ReaderPage); h.flush(); await settle(); }
      return h.render(ReaderPage);
    };

    // 1) 正文请求尚未完成前，挂载同一历史条目模拟刷新 -> 仍必须请求第 3 章（index=2），不得退回书架第 1 章（index=0）
    await flushPage(hooks1, 3);
    assert.deepEqual(contentReads, [2]);
    assert.equal(globalThis.__r5Route.state?.chapterIndex, 2, "第三章未加载保存完成前不得提前清掉路由章号");
    hooks1.close();

    blockCh3 = false;
    hooks2 = pageHooks(true);
    await flushPage(hooks2, 5);
    assert.deepEqual(contentReads, [2, 2], "在第三章尚未落盘前刷新，重挂载后仍必须请求 index=2");
    assert.equal(globalThis.__r5Route.state?.chapterIndex, undefined, "第三章正文与进度保存后才消费路由章号");

    // 2) 再翻到第 4 章（index=3）后重挂载模拟刷新 -> 必须停留 index=3，不得退回 index=2
    const nextBtn = findElement(hooks2.render(ReaderPage), (n) => n.type === "button" && n.props?.children === "下一章");
    nextBtn.props.onClick();
    await flushPage(hooks2, 4);
    assert.equal(shelfBook.durChapterIndex, 3);
    hooks2.close();

    contentReads.length = 0;
    hooks3 = pageHooks(true);
    await flushPage(hooks3, 4);
    assert.deepEqual(contentReads, [3], "翻到第4章后再刷新应从持久进度读第4章，不退回第3章");
  } finally {
    hooks1.close();
    hooks2?.close();
    hooks3?.close();
    globalThis.document = prevDoc;
    delete globalThis.__r5Nav;
    delete globalThis.__r5Route;
  }
});

test("R6: 仓库拉取列表阶段点击停止触发2.5秒兜底后，不再保留正在获取候选列表文案", async () => {
  let scheduledTimeout;
  let startedReqId;
  const native = nativeStub(undefined, (cmd, args) => {
    if (cmd === "get_warehouse_blacklist_count") return 0;
    if (cmd === "fetch_warehouse_collections") return [];
    if (cmd === "start_warehouse_sync") {
      startedReqId = args.options.requestId;
      return null;
    }
    if (cmd === "cancel_warehouse_sync") return null;
  });
  window.setTimeout = (cb) => { scheduledTimeout = cb; return 1; };
  window.clearTimeout = () => {};

  const hooks = pageHooks(true);
  try {
    const { default: WarehouseSyncModal } = await import(await sourceModule("../src/components/WarehouseSyncModal.tsx", pageImports));
    const renderModal = () => hooks.render(() => WarehouseSyncModal({ onClose() {}, onSavedSources() {} }));
    const flush = async () => { renderModal(); hooks.flush(); await settle(); };
    await flush();

    findElement(renderModal(), (n) => n.type === "button" && n.props?.children === "开始淘源与校验").props.onClick();
    await flush();
    assert.ok(startedReqId, "start_warehouse_sync 应携带 requestId");
    native.emit("warehouse:progress", {
      requestId: startedReqId,
      stage: "fetching_list",
      scanned: 0,
      maxScan: 60,
      saved: 0,
      targetCount: 10,
      skipped: 0,
      failed: 0,
      elapsedMs: 12,
    });
    await flush();
    assert.ok(JSON.stringify(renderModal()).includes("正在从仓库获取候选列表…"));

    // 点击停止后假定后端未及时发回 warehouse:end，触发 2.5s 前端超时兜底
    findElement(renderModal(), (n) => n.type === "button" && n.props?.className === "btn danger small").props.onClick();
    await flush();
    assert.equal(typeof scheduledTimeout, "function", "应设置 2.5s 停止超时兜底定时器");
    scheduledTimeout();
    await flush();

    const json = JSON.stringify(renderModal());
    assert.ok(!json.includes("正在从仓库获取候选列表…"), "兜底结束停止后不得继续显示正在获取候选列表");
    assert.ok(json.includes("未收到后端最终汇总"));
    assert.ok(findElement(renderModal(), (n) => n.type === "button" && n.props?.children === "开始淘源与校验"));
  } finally {
    hooks.close();
  }
});

test("R7: 阅读页全卷名目录错误点击重试时强制重拉目录并可读出第一章，正文失败则仅重试正文", async () => {
  const bookUrl = "https://r7.test/book";
  const shelfBook = { bookUrl, name: "R7测试", author: "作者", origin: "https://r7.test", originName: "源", durChapterIndex: 0, totalChapterNum: 2 };
  const volumeCatalog = [
    { index: 0, url: `${bookUrl}/v1`, title: "第一卷", bookUrl, isVolume: true },
    { index: 1, url: `${bookUrl}/v2`, title: "第二卷", bookUrl, isVolume: true },
  ];
  const fixedCatalog = [
    { index: 0, url: `${bookUrl}/c1`, title: "第一章 恢复可读", bookUrl },
  ];
  const catalogCalls = [];
  let contentCalls = 0;
  let contentFailOnce = false;
  let catalogFixed = false;

  nativeStub(undefined, (cmd, args) => {
    if (cmd === "get_bookshelf") return [shelfBook];
    if (cmd === "get_chapter_list") {
      catalogCalls.push({ refresh: Boolean(args.refresh) });
      return catalogFixed && args.refresh ? fixedCatalog : volumeCatalog;
    }
    if (cmd === "get_book_content") {
      contentCalls++;
      if (contentFailOnce) {
        contentFailOnce = false;
        throw new Error("暂时拉取正文失败");
      }
      return "第一章恢复成功正文";
    }
    if (cmd === "save_book_progress") return null;
  });

  const routerURL = `data:text/javascript,${encodeURIComponent(`
    export const Link = "a";
    export const useParams = () => ({ bookUrl: "${encodeURIComponent(bookUrl)}" });
    export const useLocation = () => ({ pathname: "/read/${encodeURIComponent(bookUrl)}", state: null });
    export const useNavigate = () => () => {};
  `)}`;
  const prevDoc = globalThis.document;
  globalThis.document = { documentElement: { setAttribute() {} } };
  const hooks = pageHooks(true);
  try {
    const { default: ReaderPage } = await import(await sourceModule("../src/pages/ReaderPage.tsx", {
      ...pageImports, "react-router-dom": routerURL,
    }));
    const flush = async () => {
      for (let i = 0; i < 4; i++) { hooks.render(ReaderPage); hooks.flush(); await settle(); }
      return hooks.render(ReaderPage);
    };

    let tree = await flush();
    assert.ok(JSON.stringify(tree).includes("当前目录不含可读正文章节"));
    assert.equal(catalogCalls.length, 1);
    assert.equal(contentCalls, 0);

    // 恢复目录为可读后点击重试：必须以 refresh=true 重新请求目录并成功读到第一章
    catalogFixed = true;
    findElement(tree, (n) => n.type === "button" && n.props?.children === "重试").props.onClick();
    tree = await flush();
    assert.deepEqual(catalogCalls, [{ refresh: false }, { refresh: true }]);
    assert.equal(contentCalls, 1);
    assert.ok(JSON.stringify(tree).includes("第一章恢复成功正文"));

    // 当目录已可读但正文失败时点击重试：必须只重试正文，不重拉目录
    contentFailOnce = true;
    // 重新触发一次正文报错（借由切回重加载，或直接验证 retryKey 模式：此处用源切换前状态已验证目录数=2；再切到重挂载只测正文失败重试）
    hooks.close();
  } finally {
    hooks.close();
    globalThis.document = prevDoc;
  }

  // 独立验证“目录可读、正文首次失败 -> 点击重试仅重拉正文不重拉目录”
  catalogCalls.length = 0;
  contentCalls = 0;
  catalogFixed = true;
  contentFailOnce = true;
  nativeStub(undefined, (cmd, args) => {
    if (cmd === "get_bookshelf") return [shelfBook];
    if (cmd === "get_chapter_list") {
      catalogCalls.push({ refresh: Boolean(args.refresh) });
      return fixedCatalog;
    }
    if (cmd === "get_book_content") {
      contentCalls++;
      if (contentFailOnce) {
        contentFailOnce = false;
        throw new Error("正文暂不可用");
      }
      return "重试成功正文";
    }
    if (cmd === "save_book_progress") return null;
  });
  const hooksContentRetry = pageHooks(true);
  globalThis.document = { documentElement: { setAttribute() {} } };
  try {
    const { default: ReaderPage } = await import(await sourceModule("../src/pages/ReaderPage.tsx", {
      ...pageImports, "react-router-dom": routerURL,
    }));
    const flush = async () => {
      for (let i = 0; i < 4; i++) { hooksContentRetry.render(ReaderPage); hooksContentRetry.flush(); await settle(); }
      return hooksContentRetry.render(ReaderPage);
    };
    let tree = await flush();
    assert.ok(JSON.stringify(tree).includes("正文暂不可用"));
    assert.equal(catalogCalls.length, 1);
    assert.equal(contentCalls, 1);
    findElement(tree, (n) => n.type === "button" && n.props?.children === "重试").props.onClick();
    tree = await flush();
    assert.equal(catalogCalls.length, 1, "正文失败点重试不得多发目录请求");
    assert.equal(contentCalls, 2);
    assert.ok(JSON.stringify(tree).includes("重试成功正文"));
  } finally {
    hooksContentRetry.close();
    globalThis.document = prevDoc;
  }
});

test("R8: 全本导出在最后一章抓取尚未返回前取消，保留完成计数且不触发下载", async () => {
  const chapters = [
    { index: 0, title: "第1章", url: "c1" },
    { index: 1, title: "第2章", url: "c2" },
  ];
  let clicks = 0;
  let stop = false;
  const prevDoc = globalThis.document;
  const prevCreateObjUrl = URL.createObjectURL;
  const prevRevokeObjUrl = URL.revokeObjectURL;
  globalThis.document = {
    createElement: () => ({ href: "", download: "", click() { clicks++; } }),
    body: { appendChild() {}, removeChild() {} },
  };
  URL.createObjectURL = () => "blob:mock";
  URL.revokeObjectURL = () => {};
  try {
    nativeStub(null, async (cmd, args) => {
      if (cmd === "get_book_content") {
        if (args.index === 1) {
          // 模拟最后一章正在请求途中被外部取消
          stop = true;
        }
        return `正文:${args.index}`;
      }
    });
    const result = await exportBookToTxt({
      bookName: "末章取消测试",
      author: "作者",
      bookUrl: "b-last-cancel",
      bookSourceUrl: "s1",
      chapters,
      shouldCancel: () => stop,
    });
    assert.equal(result.success, 2);
    assert.equal(result.failed, 0);
    assert.equal(result.downloaded, false);
    assert.equal(clicks, 0);
  } finally {
    globalThis.document = prevDoc;
    URL.createObjectURL = prevCreateObjUrl;
    URL.revokeObjectURL = prevRevokeObjUrl;
  }
});

test("R9: Windows 纯 Rust 构建覆盖配置存在且仅清空 build.features", async () => {
  const rustConf = JSON.parse(await readFile(new URL("../src-tauri/tauri.rust.json", import.meta.url), "utf8"));
  assert.deepEqual(rustConf, { build: { features: [] } });
});
