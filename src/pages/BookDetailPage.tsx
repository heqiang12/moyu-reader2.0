import { useEffect, useRef, useState } from "react";
import { Link, useLocation, useNavigate, useParams } from "react-router-dom";
import { changeBookSource, getBookInfo, getBookshelf, getChapterList, saveBook } from "../api/client";
import type { Book, BookChapter, SearchBook } from "../api/types";
import { exportBookToTxt, runBatchCache } from "../lib/batchCache";
import { decodeRouteBookUrl, findFirstReadableChapter, resolveReadableChapter } from "../lib/bookUtils";

export default function BookDetailPage() {
  const { bookUrl } = useParams<{ bookUrl: string }>();
  const location = useLocation();
  const navigate = useNavigate();
  const rawUrl = decodeRouteBookUrl(location.pathname, "/book/", bookUrl);

  const searchBookFromState = location.state?.searchBook as (SearchBook & { sources?: SearchBook[] }) | undefined;

  const [book, setBook] = useState<Book | null>(null);
  const [chapters, setChapters] = useState<BookChapter[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const [inShelf, setInShelf] = useState(false);
  const [showSourceModal, setShowSourceModal] = useState(false);
  const [switchingSource, setSwitchingSource] = useState(false);
  const [showBatchModal, setShowBatchModal] = useState(false);
  const [caching, setCaching] = useState(false);
  const [cacheDone, setCacheDone] = useState(false);
  const [cacheProgress, setCacheProgress] = useState({ current: 0, total: 0, success: 0, failed: 0 });
  const cancelCacheRef = useRef(false);

  const [exporting, setExporting] = useState(false);
  const [exportProgress, setExportProgress] = useState({ current: 0, total: 0 });
  const cancelExportRef = useRef(false);
  const loadRequestRef = useRef(0);
  const skipNextLoadRef = useRef<string | null>(null);
  const sourceSwitchRef = useRef<HTMLButtonElement>(null);

  const loadData = async (targetUrl: string, candidateOrigin?: string) => {
    const request = ++loadRequestRef.current;
    setLoading(true);
    setError("");
    try {
      let bookInfo: Book | null = null;
      try {
        bookInfo = await getBookInfo(targetUrl);
      } catch {
        // 本地书架中没有此书
      }
      if (request !== loadRequestRef.current) return;

      const candidate = searchBookFromState?.bookUrl === targetUrl
        ? searchBookFromState
        : searchBookFromState?.sources?.find((source) => source.bookUrl === targetUrl);
      if (!bookInfo && candidate) {
        bookInfo = {
          bookUrl: candidate.bookUrl,
          name: candidate.name,
          author: candidate.author,
          kind: candidate.kind,
          coverUrl: candidate.coverUrl || book?.coverUrl,
          intro: candidate.intro,
          origin: candidate.origin,
          originName: candidate.originName || candidate.origin,
          durChapterIndex: 0,
          totalChapterNum: 0,
          latestChapterTitle: candidate.latestChapterTitle || book?.latestChapterTitle,
          wordCount: candidate.wordCount,
          sources: searchBookFromState?.sources || [candidate],
        };
      }

      if (!bookInfo) {
        throw new Error("找不到该书籍信息");
      }

      const origin = candidateOrigin || bookInfo.origin;
      const [list, shelf] = await Promise.all([
        getChapterList(targetUrl, origin),
        getBookshelf().catch(() => [] as Book[]),
      ]);
      if (request !== loadRequestRef.current) return;

      setBook(bookInfo);
      setChapters(list);
      setInShelf(shelf.some((b) => b.bookUrl === bookInfo!.bookUrl));
    } catch (e) {
      if (request === loadRequestRef.current) setError(e instanceof Error ? e.message : "书籍详情加载失败");
    } finally {
      if (request === loadRequestRef.current) setLoading(false);
    }
  };

  useEffect(() => {
    if (!rawUrl) return;
    if (skipNextLoadRef.current === rawUrl) {
      skipNextLoadRef.current = null;
      return;
    }
    loadData(rawUrl);
    return () => { loadRequestRef.current++; };
  }, [rawUrl]);

  useEffect(() => {
    if (showSourceModal) return () => sourceSwitchRef.current?.focus();
  }, [showSourceModal]);

  const handleSave = async () => {
    if (!book || inShelf || saving) return;
    setSaving(true);
    try {
      const payload: SearchBook = {
        bookUrl: book.bookUrl,
        name: book.name,
        author: book.author,
        origin: book.origin,
        originName: book.originName,
        coverUrl: book.coverUrl,
        intro: book.intro,
        wordCount: book.wordCount,
        kind: book.kind,
        latestChapterTitle: book.latestChapterTitle,
        sources: book.sources,
      };
      await saveBook(payload);
      setInShelf(true);
    } catch (e) {
      alert(e instanceof Error ? e.message : "加入书架失败");
    } finally {
      setSaving(false);
    }
  };

  const startRead = async (index: number) => {
    if (!book) return;
    // 如果尚未入库，自动加书架以便记录阅读进度
    if (!inShelf) {
      try {
        await saveBook({
          bookUrl: book.bookUrl,
          name: book.name,
          author: book.author,
          origin: book.origin,
          originName: book.originName,
          coverUrl: book.coverUrl,
          intro: book.intro,
          wordCount: book.wordCount,
          kind: book.kind,
          sources: book.sources,
        });
        setInShelf(true);
      } catch {
        // 忽略静默入库异常
      }
    }
    navigate(`/read/${encodeURIComponent(book.bookUrl)}`, {
      state: location.state?.from
        ? { chapterIndex: index, from: location.state.from }
        : { chapterIndex: index },
    });
  };

  const handleSelectSource = async (targetSource: SearchBook) => {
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
      let nextBookUrl = targetSource.bookUrl;
      if (inShelf) {
        const updated = await changeBookSource(
          book.bookUrl,
          targetSource.bookUrl,
          targetSource.origin,
          targetSource.originName || targetSource.origin
        );
        nextBookUrl = updated.bookUrl;
        setBook({ ...updated, sources: updated.sources?.length ? updated.sources : book.sources });
      } else {
        const savedTarget = await getBookInfo(targetSource.bookUrl).catch((e: unknown) => {
          if (e instanceof Error && e.message === "书籍不存在") return null;
          throw e;
        });
        const nextBook: Book = {
          ...book,
          ...targetSource,
          originName: targetSource.originName || targetSource.origin,
          coverUrl: targetSource.coverUrl || book.coverUrl,
          latestChapterTitle: targetSource.latestChapterTitle || book.latestChapterTitle,
          sources: book.sources,
          durChapterIndex: 0,
          totalChapterNum: list.length,
        };
        const resolvedBook = savedTarget ? { ...savedTarget, sources: book.sources } : nextBook;
        nextBookUrl = resolvedBook.bookUrl;
        setBook(resolvedBook);
        setInShelf(!!savedTarget);
      }
      setChapters(list);
      setShowSourceModal(false);
      if (nextBookUrl !== rawUrl) {
        skipNextLoadRef.current = nextBookUrl;
        const baseState = location.state && typeof location.state === "object" ? location.state : {};
        const nextState = searchBookFromState
          ? {
              ...baseState,
              searchBook: {
                ...targetSource,
                sources: book.sources ?? searchBookFromState.sources,
              },
            }
          : location.state;
        navigate(`/book/${encodeURIComponent(nextBookUrl)}`, { replace: true, state: nextState });
      }
    } catch (e) {
      alert(e instanceof Error ? e.message : "换源失败");
    } finally {
      setSwitchingSource(false);
    }
  };

  const handleStartBatchCache = async (count: number) => {
    if (!book || chapters.length === 0) return;
    setCaching(true);
    setCacheDone(false);
    cancelCacheRef.current = false;
    const start = startIndex;
    const targets = count === -1 ? chapters : chapters.slice(start, start + count);
    setCacheProgress({ current: 0, total: targets.length, success: 0, failed: 0 });

    try {
      const res = await runBatchCache({
        bookUrl: book.bookUrl,
        bookSourceUrl: book.origin,
        chapters: targets,
        shouldCancel: () => cancelCacheRef.current,
        onProgress: (p) => {
          setCacheProgress((prev) => ({
            ...prev,
            current: p.current,
            total: p.total,
          }));
        },
      });
      setCacheProgress((prev) => ({
        ...prev,
        success: res.success,
        failed: res.failed,
      }));
      setCacheDone(true);
    } finally {
      setCaching(false);
    }
  };

  const handleExportTxt = async () => {
    if (!book || chapters.length === 0 || exporting) return;
    setExporting(true);
    cancelExportRef.current = false;
    setExportProgress({ current: 0, total: chapters.length });
    try {
      const res = await exportBookToTxt({
        bookName: book.name,
        author: book.author,
        originName: book.originName,
        bookUrl: book.bookUrl,
        bookSourceUrl: book.origin,
        chapters,
        shouldCancel: () => cancelExportRef.current,
        onProgress: (current, total) => {
          setExportProgress({ current, total });
        },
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

  const fromSearch = location.state?.from === "search";
  const handleBack = () => {
    if (fromSearch) {
      navigate("/discover");
    } else {
      navigate(-1);
    }
  };

  if (loading) {
    return (
      <div className="page detail-page">
        <header className="detail-header">
          <button onClick={handleBack} className="btn secondary small">
            ← {fromSearch ? "返回搜索" : "返回"}
          </button>
          <h2>书籍详情</h2>
          <div className="detail-header-spacer" />
        </header>
        <div className="detail-loading">
          <div className="loader" />
          <p>加载中…</p>
        </div>
      </div>
    );
  }

  if (error || !book) {
    return (
      <div className="page detail-page">
        <header className="detail-header">
          <button onClick={handleBack} className="btn secondary small">
            ← {fromSearch ? "返回搜索" : "返回"}
          </button>
          <h2>书籍详情</h2>
          <div className="detail-header-spacer" />
        </header>
        <div className="empty-state">
          <div className="empty-icon">⚠️</div>
          <h3>出错了</h3>
          <p>{error || "找不到这本书"}</p>
          <div style={{ display: "flex", gap: "10px", justifyContent: "center", marginTop: "12px" }}>
            <button onClick={handleBack} className="btn secondary small">
              ← {fromSearch ? "返回搜索" : "返回上一页"}
            </button>
            <Link to="/discover" className="btn secondary small">
              🔍 搜索
            </Link>
            <Link to="/shelf" className="btn secondary small">
              📚 回书架
            </Link>
          </div>
        </div>
      </div>
    );
  }

  const cover = book.coverUrl || book.customCoverUrl;
  const intro = book.customIntro || book.intro || "暂无简介";
  const firstReadable = findFirstReadableChapter(chapters);
  const hasReadableChapters = Boolean(firstReadable);
  const startIndex = resolveReadableChapter(chapters, book.durChapterIndex > 0 ? book.durChapterIndex : 0)?.index ?? 0;
  const availableSources = book.sources || [];

  return (
    <div className="page detail-page">
      <header className="detail-header" inert={showSourceModal || showBatchModal}>
        <button onClick={handleBack} className="btn secondary small">
          ← {fromSearch ? "返回搜索" : "返回"}
        </button>
        <h2>书籍详情</h2>
        <div className="detail-header-spacer" />
      </header>
      <div className="detail-content" inert={showSourceModal || showBatchModal}>
        <div className="detail-hero">
          <div className="book-cover large">
            {cover ? (
              <img src={cover} alt={book.name} />
            ) : (
              <div className="cover-placeholder">{(book.name || "?").slice(0, 1)}</div>
            )}
          </div>
          <div className="detail-info">
            <h1 className="detail-title">{book.name}</h1>
            <div className="detail-meta-row">
              <span>{book.author}</span>
              <span className="meta-sep">·</span>
              <span className="source-tag">{book.originName}</span>
              {availableSources.length > 1 && (
                <button
                  ref={sourceSwitchRef}
                  className="btn secondary small source-switch-btn"
                  aria-haspopup="dialog"
                  aria-expanded={showSourceModal}
                  onClick={() => setShowSourceModal(true)}
                >
                  换源 ({availableSources.length} 个可用)
                </button>
              )}
            </div>
            <div className="detail-stats">
              <span>{chapters.length} 章</span>
              {book.wordCount && (
                <>
                  <span className="meta-sep">·</span>
                  <span>{book.wordCount}</span>
                </>
              )}
            </div>
            <p className="detail-intro">{intro}</p>
            <div className="detail-actions">
              <button
                className="btn primary"
                onClick={handleSave}
                disabled={inShelf || saving}
              >
                {inShelf ? "已在书架" : saving ? "加入中…" : "加入书架"}
              </button>
              <button
                className="btn secondary"
                onClick={() => startRead(startIndex)}
                disabled={!hasReadableChapters}
              >
                {!hasReadableChapters
                  ? "暂无可读章节"
                  : inShelf && book.durChapterIndex > 0
                  ? `继续阅读 (第 ${startIndex + 1} 章)`
                  : "开始阅读"}
              </button>
              <button
                className="btn secondary"
                onClick={() => {
                  setCacheDone(false);
                  setShowBatchModal(true);
                }}
                disabled={!hasReadableChapters}
              >
                ⬇ 批量缓存
              </button>
              <button
                className="btn secondary"
                onClick={handleExportTxt}
                disabled={!hasReadableChapters || exporting}
              >
                {exporting ? `导出中 (${exportProgress.current}/${exportProgress.total})` : "📤 导出 TXT"}
              </button>
            </div>
          </div>
        </div>
        <div className="detail-toc">
          <h3 className="toc-title">
            目录 <span className="chapter-count">共 {chapters.length} 章</span>
          </h3>
          <div className="toc-grid">
            {chapters.map((chapter) => (
              chapter.isVolume ? (
                <div
                  key={chapter.index}
                  className="toc-grid-item volume"
                  aria-disabled="true"
                  title={chapter.title}
                >
                  {chapter.title}
                </div>
              ) : (
                <div
                  key={chapter.index}
                  className="toc-grid-item"
                  onClick={() => startRead(chapter.index)}
                  title={chapter.title}
                >
                  {chapter.title}
                </div>
              )
            ))}
          </div>
        </div>
      </div>

      {showSourceModal && (
        <div className="modal-overlay" onClick={() => !switchingSource && setShowSourceModal(false)}>
          <div
            className="modal-content source-modal"
            role="dialog"
            aria-modal={true}
            aria-labelledby="source-modal-title"
            onClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => {
              if (e.key === "Tab") {
                const buttons = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>("button:not(:disabled)"));
                const first = buttons[0];
                const last = buttons[buttons.length - 1];
                if (!first || (e.shiftKey ? e.target === first : e.target === last)) {
                  e.preventDefault();
                  (e.shiftKey ? last : first)?.focus();
                }
              }
              if (e.key === "Escape" && !switchingSource) {
                e.stopPropagation();
                setShowSourceModal(false);
              }
            }}
          >
            <div className="modal-header">
              <h3 id="source-modal-title">切换书源</h3>
              <button
                className="btn secondary small"
                aria-label="关闭换源"
                autoFocus
                onClick={() => setShowSourceModal(false)}
                disabled={switchingSource}
              >
                ✕
              </button>
            </div>
            <div className="modal-body sources-list">
              {availableSources.map((s) => {
                const isCurrent = s.bookUrl === book.bookUrl;
                return (
                  <button
                    type="button"
                    key={s.bookUrl}
                    className={`btn secondary source-item ${isCurrent ? "selected" : ""}`}
                    aria-pressed={isCurrent}
                    disabled={switchingSource}
                    onClick={() => !switchingSource && handleSelectSource(s)}
                  >
                    <span className="source-main">
                      <span className="source-name">
                        {s.originName || s.origin}
                        {isCurrent && " · 当前"}
                      </span>
                      <span className="source-url">
                        最新: {s.latestChapterTitle || "未知"}
                      </span>
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      )}
      {showBatchModal && (
        <div className="modal-overlay" onClick={() => !caching && setShowBatchModal(false)}>
          <div
            className="modal-content batch-cache-modal"
            role="dialog"
            aria-modal={true}
            aria-labelledby="batch-cache-modal-title"
            onClick={(e) => e.stopPropagation()}
            onKeyDown={(e) => {
              if (e.key === "Escape" && !caching) {
                e.stopPropagation();
                setShowBatchModal(false);
              }
            }}
          >
            <div className="modal-header">
              <h3 id="batch-cache-modal-title">批量离线缓存</h3>
              <button
                className="btn secondary small"
                aria-label="关闭批量缓存"
                onClick={() => {
                  if (caching) cancelCacheRef.current = true;
                  setShowBatchModal(false);
                }}
              >
                ✕
              </button>
            </div>
            <div className="modal-body batch-cache-body">
              {!caching && !cacheDone && (
                <div className="batch-options">
                  <p className="batch-desc">
                    《{book.name}》共 {chapters.length} 章。选择您要预先下载缓存的章节范围：
                  </p>
                  <div className="batch-btn-group">
                    <button
                      className="btn secondary"
                      onClick={() => handleStartBatchCache(20)}
                    >
                      缓存后续 20 章
                    </button>
                    <button
                      className="btn secondary"
                      onClick={() => handleStartBatchCache(50)}
                    >
                      缓存后续 50 章
                    </button>
                    <button
                      className="btn secondary"
                      onClick={() => handleStartBatchCache(100)}
                    >
                      缓存后续 100 章
                    </button>
                    <button
                      className="btn primary"
                      onClick={() => handleStartBatchCache(-1)}
                    >
                      缓存全本 ({chapters.length} 章)
                    </button>
                  </div>
                </div>
              )}

              {caching && (
                <div className="batch-progress-section">
                  <p className="batch-status-text">
                    正在缓存正文：{cacheProgress.current} / {cacheProgress.total} 章
                  </p>
                  <div className="progress-bar-container">
                    <div
                      className="progress-bar-fill"
                      style={{
                        width: `${cacheProgress.total > 0 ? (cacheProgress.current / cacheProgress.total) * 100 : 0}%`,
                      }}
                    />
                  </div>
                  <button
                    className="btn secondary small batch-cancel-btn"
                    onClick={() => {
                      cancelCacheRef.current = true;
                    }}
                  >
                    ⏹ 取消缓存
                  </button>
                </div>
              )}

              {cacheDone && (
                <div className="batch-done-section">
                  <div className="batch-done-icon">✅</div>
                  <h4>缓存完成</h4>
                  <p className="batch-done-text">
                    已成功缓存 {cacheProgress.success} 章
                    {cacheProgress.failed > 0 && `，${cacheProgress.failed} 章下载失败`}。
                  </p>
                  <button
                    className="btn primary"
                    onClick={() => setShowBatchModal(false)}
                  >
                    确定
                  </button>
                </div>
              )}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
