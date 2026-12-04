// 本地原生 IPC 通信封装：直接调用 Tauri 内置 Rust 内核，零网络端口暴露，极速直连
import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen, type EventCallback } from "@tauri-apps/api/event";
import type { Book, BookChapter, BookSource, BookUpdateResult, ExploreKind, SearchBatch, SearchBook, SearchEnd, SearchProgress, ShortcutConfig, ShortcutSaveResult, SourceHealthResult, WarehouseCollectionItem, WarehouseSyncOptions, WarehouseSyncProgress } from "./types";
import { KEYS, loadLastReading, progressKey, storage } from "../lib/storage";

export const isTauri = (): boolean => {
  return typeof window !== "undefined" && Boolean((window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__);
};

// 安全封装 invoke：若在普通浏览器打开时给出清晰中文指引，防止控制台抛 undefined 崩溃
const safeInvoke = async <T>(cmd: string, args?: Record<string, unknown>): Promise<T> => {
  if (!isTauri()) {
    throw new Error(
      "【环境提示】您当前是在外部 Web 浏览器 (Chrome/Edge) 中直接打开了网页。摸鱼阅读 2.0 默认通过桌面端原生 Tauri Rust IPC 与随包核心运行时工作（无需外部服务端口），请在已启动的【桌面客户端窗口】中进行操作，或运行桌面客户端 exe。"
    );
  }
  try {
    return await tauriInvoke<T>(cmd, args);
  } catch (error) {
    throw error instanceof Error ? error : new Error(String(error));
  }
};

export const health = async (): Promise<boolean> => {
  return true;
};

// 主窗口关闭事件由 Rust 拦截，前端决定退出还是留在托盘。
export const resolveMainClose = async (action: "tray" | "quit"): Promise<void> => {
  await safeInvoke("resolve_main_close", { action });
};

// 页面卸载可能早于原生监听注册返回，迟到的监听也必须清理。
export const listenForPage = <T>(event: string, handler: EventCallback<T>): (() => void) => {
  let active = true;
  let unlisten: (() => void) | null = null;
  tauriListen<T>(event, (payload) => { if (active) handler(payload); })
    .then((stop) => {
      if (active) unlisten = stop;
      else return stop();
    })
    .catch((e) => { if (active) console.error("监听事件失败:", event, e); });
  return () => {
    active = false;
    unlisten?.();
    unlisten = null;
  };
};

// ---- 书架管理 ----
export const getBookshelf = async (): Promise<Book[]> => {
  try {
    return await safeInvoke<Book[]>("get_bookshelf");
  } catch (e) {
    console.error("获取书架失败:", e);
    return [];
  }
};

export const checkBookshelfUpdates = async (requestId?: string): Promise<BookUpdateResult[]> => {
  return await safeInvoke<BookUpdateResult[]>("check_bookshelf_updates", {
    requestId: requestId ?? null,
  });
};

export const cancelBookshelfUpdates = async (requestId?: string): Promise<void> => {
  if (!isTauri()) return;
  await safeInvoke<void>("cancel_bookshelf_updates", { requestId: requestId ?? null }).catch(() => {});
};

export const checkBookshelfUpdatesStream = (
  onItem?: (item: BookUpdateResult) => void
): {
  promise: Promise<BookUpdateResult[]>;
  cancel: () => void;
  requestId: string;
} => {
  const requestId = crypto.randomUUID();
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  let started = false;
  let finished = false;

  const cancel = () => {
    cancelled = true;
    unlisten?.();
    unlisten = null;
    if (started && !finished && isTauri()) {
      void cancelBookshelfUpdates(requestId);
    }
  };

  const promise = (async () => {
    try {
      if (isTauri() && onItem) {
        const stop = await tauriListen<BookUpdateResult>("shelf:update_item", (event) => {
          if (!cancelled && onItem && (!event.payload.requestId || event.payload.requestId === requestId)) {
            onItem(event.payload);
          }
        });
        if (cancelled) {
          stop();
          return [];
        }
        unlisten = stop;
      }
      if (cancelled) return [];
      started = true;
      const results = await checkBookshelfUpdates(requestId);
      if (cancelled) return [];
      return results;
    } finally {
      finished = true;
      unlisten?.();
      unlisten = null;
    }
  })();

  return { promise, cancel, requestId };
};

export const saveBook = async (book: SearchBook, _sources?: SearchBook[]): Promise<Book> => {
  return await safeInvoke<Book>("save_book", { book });
};

export const deleteBook = async (book: Book | SearchBook): Promise<string> => {
  await safeInvoke<void>("delete_book", { bookUrl: book.bookUrl });
  storage.remove(progressKey(book.bookUrl));
  if (loadLastReading()?.bookUrl === book.bookUrl) storage.remove(KEYS.lastReading);
  return "success";
};

export const getBookInfo = async (bookUrl: string): Promise<Book> => {
  const book = await safeInvoke<Book | null>("get_book_info", { url: bookUrl });
  if (!book) throw new Error("书籍不存在");
  return book;
};

export const importLocalTxt = async (params: {
  name: string;
  author?: string;
  content: string;
}): Promise<Book> => {
  return await safeInvoke<Book>("import_local_txt", {
    name: params.name,
    author: params.author || null,
    content: params.content,
  });
};

export const updateBookGroup = async (
  bookUrl: string,
  groupId: number | null
): Promise<void> => {
  await safeInvoke<void>("update_book_group", {
    bookUrl,
    groupId,
  });
};

// ---- 章节与正文 ----
export const getChapterList = async (
  bookUrl: string,
  bookSourceUrl?: string,
  refresh?: boolean
): Promise<BookChapter[]> => {
  return await safeInvoke<BookChapter[]>("get_chapter_list", {
    bookUrl,
    bookSourceUrl: bookSourceUrl || null,
    ...(refresh ? { refresh: true } : {}),
  });
};

export const getBookContent = async (params: {
  bookUrl: string;
  chapterUrl: string;
  index: number;
  cache?: number;
  refresh?: number;
  bookSourceUrl?: string;
}): Promise<string> => {
  return await safeInvoke<string>("get_book_content", {
    bookUrl: params.bookUrl,
    chapterUrl: params.chapterUrl,
    index: params.index,
    bookSourceUrl: params.bookSourceUrl || null,
  });
};

export const saveBookProgress = async (params: {
  bookUrl: string;
  index: number;
  title?: string;
}): Promise<void> => {
  await safeInvoke<void>("save_book_progress", {
    url: params.bookUrl,
    index: params.index,
    title: params.title || null,
  });
};

// ---- 书源管理 ----
export const getBookSources = async (): Promise<BookSource[]> => {
  try {
    return await safeInvoke<BookSource[]>("get_book_sources");
  } catch (e) {
    console.error("获取书源失败:", e);
    return [];
  }
};

export const saveBookSources = async (sources: unknown[]): Promise<void> => {
  await safeInvoke<void>("save_book_sources", { sources });
};

export const saveBookSource = async (source: BookSource): Promise<void> => {
  await safeInvoke<void>("save_book_source", { source });
};

export const deleteBookSource = async (bookSourceUrl: string): Promise<void> => {
  await safeInvoke<void>("delete_book_source", { bookSourceUrl });
};

export const deleteBookSources = async (sources: BookSource[]): Promise<void> => {
  for (const s of sources) {
    await safeInvoke<void>("delete_book_source", { bookSourceUrl: s.bookSourceUrl });
  }
};

export const deleteAllBookSources = async (): Promise<void> => {
  await safeInvoke<void>("delete_all_book_sources");
};

export const readRemoteSourceFile = async (url: string): Promise<string> => {
  const count = await safeInvoke<number>("import_remote_sources", { url });
  return `成功导入 ${count} 个书源`;
};

export const probeBookSources = async (params?: {
  urls?: string[];
  timeoutMs?: number;
  requestId?: string;
}): Promise<SourceHealthResult[]> => {
  return await safeInvoke<SourceHealthResult[]>("probe_book_sources", {
    urls: params?.urls ?? null,
    timeoutMs: params?.timeoutMs ?? null,
    requestId: params?.requestId ?? null,
  });
};

export const cancelProbeSources = async (requestId?: string): Promise<void> => {
  if (!isTauri()) return;
  await safeInvoke<void>("cancel_probe_sources", { requestId: requestId ?? null }).catch(() => {});
};

export const probeBookSourcesStream = (
  options: {
    urls?: string[];
    timeoutMs?: number;
    onItem?: (item: SourceHealthResult) => void;
  } = {}
): {
  promise: Promise<SourceHealthResult[]>;
  cancel: () => void;
  requestId: string;
} => {
  const requestId = crypto.randomUUID();
  let unlisten: (() => void) | null = null;
  let cancelled = false;
  let started = false;
  let finished = false;

  const cancel = () => {
    cancelled = true;
    unlisten?.();
    unlisten = null;
    if (started && !finished && isTauri()) {
      void cancelProbeSources(requestId);
    }
  };

  const promise = (async () => {
    try {
      if (isTauri() && options.onItem) {
        const stop = await tauriListen<SourceHealthResult>("source:probe_item", (event) => {
          if (!cancelled && options.onItem && (!event.payload.requestId || event.payload.requestId === requestId)) {
            options.onItem(event.payload);
          }
        });
        if (cancelled) {
          stop();
          return [];
        }
        unlisten = stop;
      }
      if (cancelled) return [];
      started = true;
      const results = await probeBookSources({
        urls: options.urls,
        timeoutMs: options.timeoutMs,
        requestId,
      });
      if (cancelled) return [];
      return results;
    } finally {
      finished = true;
      unlisten?.();
      unlisten = null;
    }
  })();

  return { promise, cancel, requestId };
};

// ---- 换源 ----
export const getAvailableBookSource = async (
  bookUrl: string,
  _refresh = 0
): Promise<SearchBook[]> => {
  try {
    const book = await safeInvoke<Book | null>("get_book_info", { url: bookUrl });
    return book?.sources || [];
  } catch {
    return [];
  }
};

export const changeBookSource = async (
  bookUrl: string,
  newBookUrl: string,
  newOrigin: string,
  newOriginName: string
): Promise<Book> => {
  const updated = await safeInvoke<Book | null>("change_book_source", {
    bookUrl,
    newBookUrl,
    newOrigin,
    newOriginName,
  });
  if (!updated) throw new Error("换源更新失败");
  if (updated.bookUrl !== bookUrl) {
    // 保留旧地址进度，避免迁移写入失败时丢掉已有位置。
    const progress = storage.get<number | { chapterIndex: number; progress: number } | null>(progressKey(bookUrl), null);
    if (progress === null) storage.remove(progressKey(updated.bookUrl));
    else storage.set(progressKey(updated.bookUrl), typeof progress === "number" ? progress : { ...progress, chapterIndex: updated.durChapterIndex });
    const cursor = loadLastReading();
    if (cursor?.bookUrl === bookUrl) storage.set(KEYS.lastReading, { ...cursor, bookUrl: updated.bookUrl, chapterIndex: updated.durChapterIndex });
  }
  return updated;
};

// ---- 书源分类发现浏览 ----
export const getSourceExploreKinds = async (
  sourceUrl: string
): Promise<ExploreKind[]> => {
  return await safeInvoke<ExploreKind[]>("get_source_explore_kinds", {
    sourceUrl,
  });
};

export const exploreSourceKind = async (
  sourceUrl: string,
  kindUrl: string,
  page = 1
): Promise<SearchBook[]> => {
  return await safeInvoke<SearchBook[]>("explore_source_kind", {
    sourceUrl,
    kindUrl,
    page,
  });
};

export const cancelSearch = async (requestId?: string): Promise<void> => {
  if (!isTauri()) return;
  await safeInvoke<void>("cancel_search", { requestId: requestId ?? null }).catch(() => {});
};

// ---- 流式并发搜索 ----
export const searchBookSSE = (
  key: string,
  onData: (data: SearchBook[]) => void,
  onEnd: (summary: SearchEnd) => void,
  onError: (msg: string) => void,
  onProgress?: (progress: SearchProgress) => void
): (() => void) => {
  const requestId = crypto.randomUUID();
  let unlistenItem: (() => void) | null = null;
  let unlistenProgress: (() => void) | null = null;
  let unlistenEnd: (() => void) | null = null;
  let cancelled = false;
  let started = false;
  let ended = false;

  const close = () => {
    cancelled = true;
    unlistenItem?.();
    unlistenProgress?.();
    unlistenEnd?.();
    unlistenItem = null;
    unlistenProgress = null;
    unlistenEnd = null;
    if (started && !ended && isTauri()) {
      void cancelSearch(requestId);
    }
  };

  const init = async () => {
    try {
      if (!isTauri()) throw new Error("请在桌面客户端中搜索书籍");
      unlistenItem = await tauriListen<SearchBatch>("search:item", (event) => {
        if (!cancelled && event.payload.requestId === requestId) onData(event.payload.books);
      });
      if (cancelled) { close(); return; }
      if (onProgress) {
        unlistenProgress = await tauriListen<SearchProgress>("search:progress", (event) => {
          if (!cancelled && event.payload.requestId === requestId) onProgress(event.payload);
        });
        if (cancelled) { close(); return; }
      }
      unlistenEnd = await tauriListen<SearchEnd>("search:end", (event) => {
        if (!cancelled && event.payload.requestId === requestId) {
          ended = true;
          close();
          const summary = event.payload;
          if (summary.totalSources > 0 && summary.failedSources === summary.totalSources) {
            onError(summary.error ?? "所有已启用书源均搜索失败，请检查书源或网络");
          } else { onEnd(summary); }
        }
      });
      if (cancelled) { close(); return; }
      started = true;
      await safeInvoke("start_search", { keyword: key, requestId });
      if (cancelled && !ended) {
        void cancelSearch(requestId);
      }
    } catch (e) {
      ended = true;
      if (cancelled) return;
      close();
      onError(e instanceof Error ? e.message : String(e));
    }
  };

  init();
  return close;
};

// ---- 源仓库自动拉取与双级校验 ----
export const fetchWarehouseCollections = async (): Promise<WarehouseCollectionItem[]> => {
  return await safeInvoke<WarehouseCollectionItem[]>("fetch_warehouse_collections");
};

export const getWarehouseBlacklistCount = async (): Promise<number> => {
  return await safeInvoke<number>("get_warehouse_blacklist_count");
};

export const clearWarehouseBlacklist = async (): Promise<number> => {
  return await safeInvoke<number>("clear_warehouse_blacklist");
};

export const cancelWarehouseSync = async (requestId?: string): Promise<void> => {
  if (!isTauri()) return;
  await safeInvoke<void>("cancel_warehouse_sync", { requestId: requestId ?? null }).catch(() => {});
};

export type WarehouseSyncControl = (() => void) & {
  cancelGracefully?: (onImmediateStop?: () => void) => boolean;
};

export const startWarehouseSyncStream = (
  options: WarehouseSyncOptions,
  onProgress: (progress: WarehouseSyncProgress) => void,
  onEnd: (summary: WarehouseSyncProgress) => void,
  onError: (msg: string) => void
): WarehouseSyncControl => {
  const requestId = options.requestId || crypto.randomUUID();
  let unlistenProgress: (() => void) | null = null;
  let unlistenEnd: (() => void) | null = null;
  let cancelled = false;
  let started = false;
  let invoking = false;
  let ended = false;
  let stopRequested = false;

  const close = () => {
    cancelled = true;
    stopRequested = true;
    unlistenProgress?.();
    unlistenEnd?.();
    unlistenProgress = null;
    unlistenEnd = null;
    if ((started || invoking) && !ended && isTauri()) {
      void cancelWarehouseSync(requestId);
    }
  };

  const control: WarehouseSyncControl = Object.assign(close, {
    cancelGracefully(onImmediateStop?: () => void): boolean {
      if (ended || (!invoking && !started)) {
        // 尚在注册监听且未发起 start_warehouse_sync：直接中断启动并立刻释放，无需等待后端结束事件。
        cancelled = true;
        stopRequested = true;
        unlistenProgress?.();
        unlistenEnd?.();
        unlistenProgress = null;
        unlistenEnd = null;
        onImmediateStop?.();
        return false;
      }
      stopRequested = true;
      if (isTauri()) {
        void cancelWarehouseSync(requestId);
      }
      return true;
    },
  });

  const init = async () => {
    try {
      if (!isTauri()) throw new Error("请在桌面客户端中使用仓库淘源");
      const stopProg = await tauriListen<WarehouseSyncProgress>("warehouse:progress", (event) => {
        if (!cancelled && event.payload.requestId === requestId) onProgress(event.payload);
      });
      if (cancelled) { stopProg(); close(); return; }
      unlistenProgress = stopProg;

      const stopEnd = await tauriListen<WarehouseSyncProgress>("warehouse:end", (event) => {
        if (!cancelled && event.payload.requestId === requestId) {
          ended = true;
          started = false;
          close();
          onEnd(event.payload);
        }
      });
      if (cancelled) { stopEnd(); close(); return; }
      unlistenEnd = stopEnd;

      invoking = true;
      await safeInvoke("start_warehouse_sync", {
        options: {
          ...options,
          requestId,
        },
      });
      started = true;
      if ((cancelled || stopRequested) && !ended) {
        void cancelWarehouseSync(requestId);
      }
    } catch (e) {
      ended = true;
      invoking = false;
      started = false;
      if (cancelled) return;
      close();
      onError(e instanceof Error ? e.message : String(e));
    }
  };

  init();
  return control;
};

// ---- 全局快捷键 ----

export const getShortcuts = async (): Promise<ShortcutConfig> => {
  return await safeInvoke<ShortcutConfig>("get_shortcuts");
};

export const saveShortcuts = async (config: ShortcutConfig): Promise<ShortcutSaveResult> => {
  return await safeInvoke<ShortcutSaveResult>("save_shortcuts", { config });
};

export const resetShortcuts = async (): Promise<ShortcutSaveResult> => {
  return await safeInvoke<ShortcutSaveResult>("reset_shortcuts");
};

/** 录制新组合键前暂停全局热键，避免旧热键吞掉按下的按键 */
export const suspendShortcuts = async (): Promise<void> => {
  if (!isTauri()) return;
  await safeInvoke<void>("suspend_shortcuts");
};

export const resumeShortcuts = async (): Promise<void> => {
  if (!isTauri()) return;
  await safeInvoke<void>("resume_shortcuts").catch(() => {});
};
