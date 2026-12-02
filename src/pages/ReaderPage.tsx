import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Link, useLocation, useNavigate, useParams } from "react-router-dom";
import {
  changeBookSource,
  getBookContent,
  getBookInfo,
  getBookshelf,
  getChapterList,
  listenForPage,
  saveBookProgress,
} from "../api/client";
import type { Book, BookChapter, ReadingCursor, SearchBook, Segment } from "../api/types";
import {
  offsetFromProgress,
  progressFromOffset,
  segmentIndexAtOffset,
  segmentText,
} from "../lib/segment";
import { purifyText } from "../lib/purify";
import { exportBookToTxt, runBatchCache } from "../lib/batchCache";
import {
  decodeRouteBookUrl,
  findAdjacentReadableChapter,
  findFirstReadableChapter,
  resolveReadableChapter,
} from "../lib/bookUtils";
import { KEYS, loadLastReading, loadProgress, saveLastReading, saveProgress, storage } from "../lib/storage";

type Theme = "light" | "dark";

export default function ReaderPage() {
  const { bookUrl } = useParams<{ bookUrl: string }>();
  const location = useLocation();
  const navigate = useNavigate();
  const fromSearch = (location.state as { from?: string } | null)?.from === "search";
  const rawUrl = decodeRouteBookUrl(location.pathname, "/read/", bookUrl);
  const initialIndex =
    (location.state as { chapterIndex?: number } | null)?.chapterIndex ?? null;

  const [book, setBook] = useState<Book | null>(null);
  const activeBookUrl = book?.bookUrl || rawUrl;
  const [chapters, setChapters] = useState<BookChapter[]>([]);
  const [chapterIndex, setChapterIndex] = useState<number | null>(initialIndex);
  const [content, setContent] = useState("");
  const [segments, setSegments] = useState<Segment[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [catalogError, setCatalogError] = useState(false);
  const [catalogRetryKey, setCatalogRetryKey] = useState(0);
  const [retryKey, setRetryKey] = useState(0);
  const [showToc, setShowToc] = useState(false);
  const [showSourceModal, setShowSourceModal] = useState(false);
  const [switchingSource, setSwitchingSource] = useState(false);
  const [fontSize, setFontSize] = useState(() => storage.get(KEYS.fontSize, 18));
  const [theme, setTheme] = useState<Theme>(() => storage.get(KEYS.theme, "light"));
  const [caching, setCaching] = useState(false);
  const [cacheProgress, setCacheProgress] = useState({ current: 0, total: 0 });
  const [exporting, setExporting] = useState(false);
  const [exportProgress, setExportProgress] = useState({ current: 0, total: 0 });

  const bodyRef = useRef<HTMLDivElement>(null);
  const paragraphRefs = useRef<(HTMLParagraphElement | null)[]>([]);
  const isRestoring = useRef(false);
  const restoredScrollTopRef = useRef<number | null>(null);
  const pendingProgressRef = useRef<number | null>(null);
  const prefetchedRef = useRef<Set<string>>(new Set());
  const skipNextLoadRef = useRef<string | null>(null);
  const forceRefreshCatalogRef = useRef(false);
  const tocListRef = useRef<HTMLDivElement | null>(null);
  const initialTargetRef = useRef<{ url: string; index: number | null }>({
    url: rawUrl,
    index: initialIndex,
  });
  if (initialTargetRef.current.url !== rawUrl) {
    initialTargetRef.current = { url: rawUrl, index: initialIndex };
  }

  // 初始化书籍与目录
  useEffect(() => {
    if (!rawUrl) return;
    if (skipNextLoadRef.current === rawUrl) {
      skipNextLoadRef.current = null;
      return;
    }
    let alive = true;
    const forceRefresh = forceRefreshCatalogRef.current;
    forceRefreshCatalogRef.current = false;
    const load = async () => {
      setLoading(true);
      setError("");
      setCatalogError(false);
      try {
        const shelf = await getBookshelf().catch(() => [] as Book[]);
        const fromShelf = shelf.find((b) => b.bookUrl === rawUrl);
        const info = fromShelf || (await getBookInfo(rawUrl));
        const list = await getChapterList(rawUrl, info.origin, forceRefresh);
        if (!alive) return;
        const firstReadable = findFirstReadableChapter(list);
        if (!firstReadable) {
          setBook(info);
          setChapters(list);
          setChapterIndex(null);
          setCatalogError(true);
          setError("当前目录不含可读正文章节");
          setLoading(false);
          return;
        }
        setBook(info);
        setChapters(list);
        setChapterIndex((prev) => {
          const desired = prev ?? (info.durChapterIndex > 0 ? info.durChapterIndex : 0);
          return resolveReadableChapter(list, desired)?.index ?? firstReadable.index;
        });
      } catch (e) {
        if (!alive) return;
        setCatalogError(true);
        setError(e instanceof Error ? e.message : "书籍加载失败");
        setLoading(false);
      }
    };
    load();
    return () => {
      alive = false;
    };
  }, [rawUrl, catalogRetryKey]);

  // 加载章节正文
  useEffect(() => {
    if (!book || chapters.length === 0 || chapterIndex === null) return;
    const chapter = chapters.find((c) => c.index === chapterIndex);
    if (!chapter || chapter.isVolume) {
      const nextReadable = chapter
        ? resolveReadableChapter(chapters, chapter.index)
        : findFirstReadableChapter(chapters);
      if (nextReadable && nextReadable.index !== chapterIndex) {
        setChapterIndex(nextReadable.index);
      } else {
        setCatalogError(true);
        setError("当前目录不含可读正文章节");
        setLoading(false);
      }
      return;
    }

    const currentBookUrl = book.bookUrl;
    let alive = true;
    const load = async () => {
      isRestoring.current = true;
      restoredScrollTopRef.current = null;
      setLoading(true);
      setError("");
      setCatalogError(false);
      const progress = pendingProgressRef.current ?? loadProgress(currentBookUrl, chapter.index, book.durChapterIndex) ?? 0;
      pendingProgressRef.current = null;
      try {
        const text = await getBookContent({
          bookUrl: currentBookUrl,
          chapterUrl: chapter.url,
          index: chapter.index,
          bookSourceUrl: book.origin,
        });
        if (!alive) return;
        const cleanText = purifyText(text);
        pendingProgressRef.current = progress;
        setContent(cleanText);
        setSegments(segmentText(cleanText, 96));
        saveLastReading({ bookUrl: currentBookUrl, chapterIndex: chapter.index, progress });
        let progressSaved = false;
        try {
          await saveBookProgress({ bookUrl: currentBookUrl, index: chapter.index, title: chapter.title });
          progressSaved = true;
        } catch {
          // 进度入库未完成前不提前消费路由中的显式章号
        }
        // 显式指定章号保留到正文加载成功且进度持久化后才消费，避免慢章节未读完刷新丢失目标章。
        if (alive && progressSaved && initialTargetRef.current.index !== null) {
          initialTargetRef.current.index = null;
          const currentPath = location.pathname || `/read/${encodeURIComponent(currentBookUrl)}`;
          navigate(currentPath, {
            replace: true,
            state: fromSearch ? { from: "search" } : undefined,
          });
        }
      } catch (e) {
        if (!alive) return;
        setError(e instanceof Error ? e.message : "正文加载失败");
      } finally {
        if (alive) setLoading(false);
      }
    };
    load();
    return () => {
      alive = false;
    };
  }, [book, chapters, chapterIndex, retryKey]);

  // 章节正文静默后台预加载（无感翻页，跳过卷名）
  useEffect(() => {
    if (loading || error || !book || chapters.length === 0 || chapterIndex === null) return;
    const firstNext = findAdjacentReadableChapter(chapters, chapterIndex, 1);
    const secondNext = firstNext ? findAdjacentReadableChapter(chapters, firstNext.index, 1) : undefined;
    const candidates = [firstNext, secondNext].filter((c): c is BookChapter => Boolean(c));
    if (candidates.length === 0) return;

    const currentBookUrl = book.bookUrl;
    let cancelled = false;
    const timer = setTimeout(async () => {
      for (const target of candidates) {
        if (cancelled) break;
        const cacheKey = `${currentBookUrl}::${target.index}`;
        if (prefetchedRef.current.has(cacheKey)) continue;

        try {
          await getBookContent({
            bookUrl: currentBookUrl,
            chapterUrl: target.url,
            index: target.index,
            bookSourceUrl: book.origin,
          });
          prefetchedRef.current.add(cacheKey);
        } catch {
          // 静默忽略预加载异常，不干扰当前用户正常阅读
          break;
        }
      }
    }, 600);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [loading, error, book, chapters, chapterIndex]);

  const scrollToProgress = useCallback((progress: number) => {
    const body = bodyRef.current;
    if (!body) return;
    const segIdx = segmentIndexAtOffset(segments, offsetFromProgress(progress, content.length));
    const el = paragraphRefs.current[segIdx];
    const top = progress > 0 && el
      ? body.scrollTop + el.getBoundingClientRect().top - body.getBoundingClientRect().top - 40
      : 0;
    isRestoring.current = true;
    body.scrollTo({ top: Math.max(0, top), behavior: "instant" });
    // 只忽略程序恢复位置的scroll，包含浏览器底部钳制；用户移动后立即保存。
    restoredScrollTopRef.current = body.scrollTop;
    isRestoring.current = false;
  }, [segments, content.length]);

  // 正文可见前完成恢复，不用固定计时窗口吞掉早期用户滚动。
  useLayoutEffect(() => {
    if (loading || error || segments.length === 0 || chapterIndex === null) return;
    const saved = pendingProgressRef.current ?? loadProgress(activeBookUrl, chapterIndex) ?? 0;
    pendingProgressRef.current = null;
    scrollToProgress(saved);
  }, [loading, error, chapterIndex, activeBookUrl, scrollToProgress]);

  // 打开目录时把当前章节滚动到列表中部，避免长目录从头开始找
  useLayoutEffect(() => {
    if (!showToc) return;
    const list = tocListRef.current;
    if (!list) return;
    const active = list.querySelector<HTMLElement>(".toc-item.active");
    if (!active) return;
    const listRect = list.getBoundingClientRect();
    const activeRect = active.getBoundingClientRect();
    list.scrollTop = Math.max(
      0,
      activeRect.top - listRect.top + list.scrollTop - (list.clientHeight - activeRect.height) / 2
    );
  }, [showToc, chapters.length, chapterIndex]);

  // 主题持久化
  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
    storage.set(KEYS.theme, theme);
  }, [theme]);

  // 字号持久化
  useEffect(() => {
    storage.set(KEYS.fontSize, fontSize);
  }, [fontSize]);

  const currentProgress = useCallback(() => {
    if (!bodyRef.current || segments.length === 0) return 0;
    const body = bodyRef.current;
    const threshold = body.getBoundingClientRect().top + 60;
    let currentIndex = 0;
    for (let i = 0; i < paragraphRefs.current.length; i++) {
      const el = paragraphRefs.current[i];
      if (el && el.getBoundingClientRect().top <= threshold) {
        currentIndex = i;
      } else if (el) {
        break;
      }
    }
    const seg = segments[currentIndex];
    return seg ? progressFromOffset(seg.start, content.length) : 0;
  }, [segments, content.length]);

  const handleScroll = useCallback(() => {
    if (loading || error || chapterIndex === null || isRestoring.current) return;
    const body = bodyRef.current;
    if (!body || restoredScrollTopRef.current === body.scrollTop) return;
    restoredScrollTopRef.current = null;
    saveLastReading({ bookUrl: activeBookUrl, chapterIndex, progress: currentProgress() });
  }, [loading, error, chapterIndex, activeBookUrl, currentProgress]);

  const currentChapter = chapters.find((c) => c.index === chapterIndex);
  const chapterOrder = currentChapter
    ? chapters.findIndex((c) => c.index === currentChapter.index) + 1
    : 0;
  const prevReadableChapter =
    chapterIndex !== null ? findAdjacentReadableChapter(chapters, chapterIndex, -1) : undefined;
  const nextReadableChapter =
    chapterIndex !== null ? findAdjacentReadableChapter(chapters, chapterIndex, 1) : undefined;

  const goChapter = (targetIndex: number) => {
    const target = chapters.find((c) => c.index === targetIndex);
    if (!target || target.isVolume) return;
    setChapterIndex(target.index);
    setShowToc(false);
  };

  const prevChapter = () => {
    if (prevReadableChapter) setChapterIndex(prevReadableChapter.index);
  };

  const nextChapter = () => {
    if (nextReadableChapter) setChapterIndex(nextReadableChapter.index);
  };

  const changeFontSize = (delta: number) => {
    setFontSize((s) => Math.min(32, Math.max(12, s + delta)));
  };

  const openStealth = async () => {
    if (!book || loading || error || chapterIndex === null) return;
    const targetBookUrl = book.bookUrl;
    const progress = currentProgress();
    const cursor: ReadingCursor = { bookUrl: targetBookUrl, chapterIndex, progress };
    saveLastReading(cursor);
    saveProgress(targetBookUrl, chapterIndex, progress);

    // 预写入秒开缓存，使得隐蔽模式窗口启动时 0ms 秒出，无需重新网络或规则解析
    storage.set(KEYS.stealthPreload, {
      bookUrl: targetBookUrl,
      book,
      chapters,
      content,
      chapterIndex,
      progress,
      timestamp: Date.now(),
    });

    try {
      await invoke("open_stealth_window");
    } catch (e) {
      alert(e instanceof Error ? e.message : typeof e === "string" ? e : "打开隐蔽窗口失败");
    }
  };

  // 两个窗口都按正文字符进度定位，不能使用滚动高度比例。
  useEffect(() => {
    const handleFocus = () => {
      const saved = loadLastReading();
      if (!saved || saved.bookUrl !== activeBookUrl) return;
      if (saved.chapterIndex !== chapterIndex) {
        pendingProgressRef.current = saved.progress;
        setChapterIndex(saved.chapterIndex);
      } else {
        scrollToProgress(saved.progress);
      }
    };
    if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
      window.addEventListener("focus", handleFocus);
    }

    const unlisten = listenForPage<ReadingCursor>("stealth-cursor", (event) => {
      const c = event.payload;
      if (c.bookUrl !== activeBookUrl) return;
      if (c.chapterIndex !== chapterIndex) {
        pendingProgressRef.current = c.progress;
        setChapterIndex(c.chapterIndex);
      } else {
        scrollToProgress(c.progress);
      }
    });

    return () => {
      if (typeof window !== "undefined" && typeof window.removeEventListener === "function") {
        window.removeEventListener("focus", handleFocus);
      }
      unlisten();
    };
  }, [activeBookUrl, chapterIndex, scrollToProgress]);

  const handleSwitchSource = async (targetSource: SearchBook) => {
    if (!book || targetSource.bookUrl === book.bookUrl) {
      setShowSourceModal(false);
      return;
    }
    setSwitchingSource(true);
    try {
      const list = await getChapterList(targetSource.bookUrl, targetSource.origin);
      if (list.length === 0 || !findFirstReadableChapter(list)) {
        throw new Error("目标书源没有可用目录，未切换书源");
      }
      const updated = await changeBookSource(
        book.bookUrl,
        targetSource.bookUrl,
        targetSource.origin,
        targetSource.originName || targetSource.origin
      );
      const nextBook: Book = {
        ...updated,
        sources: updated.sources?.length ? updated.sources : book.sources,
      };
      const desiredIndex = updated.durChapterIndex >= 0 ? updated.durChapterIndex : 0;
      const resolvedIndex =
        resolveReadableChapter(list, desiredIndex)?.index ?? findFirstReadableChapter(list)?.index ?? 0;

      skipNextLoadRef.current = nextBook.bookUrl;
      initialTargetRef.current = { url: nextBook.bookUrl, index: null };
      prefetchedRef.current.clear();
      setBook(nextBook);
      setChapters(list);
      setChapterIndex(resolvedIndex);
      setShowSourceModal(false);
      setRetryKey((k) => k + 1);
      if (nextBook.bookUrl !== rawUrl) {
        navigate(`/read/${encodeURIComponent(nextBook.bookUrl)}`, {
          replace: true,
          state: fromSearch ? { from: "search" } : undefined,
        });
      }
    } catch (e) {
      alert(e instanceof Error ? e.message : "换源失败");
    } finally {
      setSwitchingSource(false);
    }
  };

  const handleBatchCache50 = async () => {
    if (!book || chapters.length === 0 || caching || chapterIndex === null) return;
    setCaching(true);
    const currIdx = chapters.findIndex((c) => c.index === chapterIndex);
    const start = Math.max(0, currIdx);
    const targets = chapters.slice(start, start + 50);
    setCacheProgress({ current: 0, total: targets.length });
    try {
      await runBatchCache({
        bookUrl: activeBookUrl,
        bookSourceUrl: book.origin,
        chapters: targets,
        onProgress: (p) => setCacheProgress({ current: p.current, total: p.total }),
      });
    } finally {
      setCaching(false);
    }
  };

  const handleExportTxt = async () => {
    if (!book || chapters.length === 0 || exporting) return;
    setExporting(true);
    setExportProgress({ current: 0, total: chapters.length });
    try {
      const res = await exportBookToTxt({
        bookName: book.name,
        author: book.author,
        originName: book.originName,
        bookUrl: activeBookUrl,
        bookSourceUrl: book.origin,
        chapters,
        onProgress: (current, total) => setExportProgress({ current, total }),
      });
      if (res.failed > 0 && !res.downloaded) {
        alert(`导出中止：成功 ${res.success} 章，失败 ${res.failed} 章。未生成不完整 TXT，请稍后重试。`);
      }
    } catch (e) {
      alert(e instanceof Error ? e.message : "导出失败");
    } finally {
      setExporting(false);
    }
  };

  if (!book && !loading && error) {
    return (
      <div className="reader-page">
        <header className="reader-header">
          <div className="reader-header-left">
            <Link
              to={fromSearch ? "/discover" : "/shelf"}
              className="btn secondary small"
            >
              ← {fromSearch ? "搜索" : "书架"}
            </Link>
            {fromSearch && (
              <Link to="/shelf" className="btn secondary small">
                书架
              </Link>
            )}
          </div>
        </header>
        <div className="empty-state">
          <div className="empty-icon">⚠️</div>
          <h3>出错了</h3>
          <p>{error}</p>
          <div style={{ display: "flex", gap: "10px", justifyContent: "center", marginTop: "12px" }}>
            <Link to={fromSearch ? "/discover" : "/shelf"} className="btn secondary small">
              ← {fromSearch ? "返回搜索" : "返回书架"}
            </Link>
            <Link to="/shelf" className="btn primary small">
              📚 回书架
            </Link>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="reader-page">
      <header className="reader-header">
        <div className="reader-header-left">
          <Link
            to={fromSearch ? "/discover" : "/shelf"}
            className="btn secondary small"
            title={fromSearch ? "返回搜索结果" : "返回书架"}
          >
            ← {fromSearch ? "搜索" : "书架"}
          </Link>
          {fromSearch && (
            <Link to="/shelf" className="btn secondary small" title="返回书架">
              书架
            </Link>
          )}
          <div className="reader-book-info">
            <h2>{book?.name || "加载中…"}</h2>
            <span>
              {currentChapter?.title || ""} ({chapterOrder}/{chapters.length})
            </span>
          </div>
        </div>
        <div className="reader-settings">
          <button className="btn secondary small" onClick={() => setShowToc(true)}>
            目录
          </button>
          {book && (book.sources?.length ?? 0) > 1 && (
            <button
              className="btn secondary small source-switch-btn"
              onClick={() => setShowSourceModal(true)}
              title="切换当前书籍的来源书源"
            >
              换源 ({book.sources?.length}源)
            </button>
          )}
          <button className="btn secondary small stealth-btn" onClick={openStealth} disabled={loading || Boolean(error)}>
            隐蔽阅读
          </button>
          <div className="font-size-control">
            <button onClick={() => changeFontSize(-1)} disabled={fontSize <= 12}>
              A-
            </button>
            <span>{fontSize}px</span>
            <button onClick={() => changeFontSize(1)} disabled={fontSize >= 32}>
              A+
            </button>
          </div>
          <button
            className="btn secondary small"
            onClick={() => setTheme((t) => (t === "light" ? "dark" : "light"))}
          >
            {theme === "light" ? "暗色" : "浅色"}
          </button>
        </div>
      </header>

      <div className="reader-body" ref={bodyRef} onScroll={handleScroll}>
        {loading ? (
          <div className="reader-loading">
            <div className="loader" />
            <p>正文加载中…</p>
          </div>
        ) : error ? (
          <div className="reader-error">
            <p>{error}</p>
            <div className="reader-error-actions">
              <button
                className="btn primary"
                onClick={() => {
                  if (catalogError || chapterIndex === null || chapters.length === 0) {
                    forceRefreshCatalogRef.current = true;
                    setCatalogRetryKey((k) => k + 1);
                  } else {
                    setRetryKey((k) => k + 1);
                  }
                }}
              >
                重试
              </button>
              {book && (book.sources?.length ?? 0) > 1 && (
                <button className="btn secondary" onClick={() => setShowSourceModal(true)}>
                  换其它书源试试
                </button>
              )}
            </div>
          </div>
        ) : (
          <article className="reader-article" style={{ fontSize: `${fontSize}px` }}>
            <h1 className="chapter-title">{currentChapter?.title}</h1>
            {segments.map((seg, i) => (
              <p
                key={i}
                ref={(el) => { paragraphRefs.current[i] = el; }}
                className="reader-paragraph"
              >
                {seg.text}
              </p>
            ))}
          </article>
        )}
      </div>

      <footer className="reader-footer">
        <button className="btn secondary small" onClick={prevChapter} disabled={!prevReadableChapter}>
          上一章
        </button>
        <span>
          {chapterOrder} / {chapters.length}
        </span>
        <button
          className="btn secondary small"
          onClick={nextChapter}
          disabled={!nextReadableChapter}
        >
          下一章
        </button>
      </footer>

      {showToc && (
        <>
          <div className="reader-overlay" onClick={() => setShowToc(false)} />
          <aside className="reader-sidebar">
            <div className="toc-panel">
              <div className="toc-header">
                <h3>目录</h3>
                <button className="btn secondary small" onClick={() => setShowToc(false)}>
                  关闭
                </button>
              </div>
              <div className="toc-toolbar">
                <button
                  className="btn secondary small"
                  disabled={caching || !book}
                  onClick={handleBatchCache50}
                  title="离线缓存后续 50 章"
                >
                  {caching ? `缓存 (${cacheProgress.current}/${cacheProgress.total})` : "⬇ 缓存后50章"}
                </button>
                <button
                  className="btn secondary small"
                  disabled={exporting || !book}
                  onClick={handleExportTxt}
                  title="全本导出为 TXT"
                >
                  {exporting ? `导出 (${exportProgress.current}/${exportProgress.total})` : "📤 导出 TXT"}
                </button>
              </div>
              <div className="toc-list" ref={tocListRef}>
                {chapters.map((chapter) => (
                  chapter.isVolume ? (
                    <div
                      key={chapter.index}
                      className="toc-item volume"
                      aria-disabled="true"
                    >
                      <span className="toc-index">卷</span>
                      <span className="toc-title">{chapter.title}</span>
                    </div>
                  ) : (
                    <div
                      key={chapter.index}
                      className={`toc-item ${chapter.index === chapterIndex ? "active" : ""}`}
                      onClick={() => goChapter(chapter.index)}
                    >
                      <span className="toc-index">{chapter.index + 1}</span>
                      <span className="toc-title">{chapter.title}</span>
                    </div>
                  )
                ))}
              </div>
            </div>
          </aside>
        </>
      )}

      {showSourceModal && book && (
        <div className="modal-overlay" onClick={() => setShowSourceModal(false)}>
          <div className="modal-card source-modal" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <div>
                <h3 className="modal-title">切换书源</h3>
                <p className="modal-subtitle">
                  《{book.name}》· 当前: {book.originName}
                </p>
              </div>
              <button
                type="button"
                className="btn secondary small close-btn"
                onClick={() => setShowSourceModal(false)}
              >
                ✕
              </button>
            </div>
            <div className="modal-source-list">
              {(book.sources ?? []).map((s, idx) => (
                <div key={s.bookUrl || idx} className="modal-source-item">
                  <div className="modal-source-main">
                    <div className="modal-source-header">
                      <span className="modal-source-name">{s.originName || s.origin}</span>
                      {s.origin === book.origin && (
                        <span className="current-badge">正在使用</span>
                      )}
                    </div>
                    <div className="modal-source-chapter">
                      {s.latestChapterTitle ? `最新: ${s.latestChapterTitle}` : "已获取目录索引"}
                    </div>
                  </div>
                  <div className="modal-source-actions">
                    <button
                      type="button"
                      className="btn primary small"
                      disabled={s.origin === book.origin || switchingSource}
                      onClick={() => handleSwitchSource(s)}
                    >
                      {s.origin === book.origin ? "当前源" : switchingSource ? "切换中…" : "切到此源"}
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
