import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { exploreSourceKind, getBookSources, getSourceExploreKinds, searchBookSSE } from "../api/client";
import type { BookSource, ExploreKind, SearchBook } from "../api/types";
import { clearSearchState, loadSearchState, saveSearchState } from "../lib/storage";
import { groupExploreSources, hasExploreEntry, matchesSourceQuery } from "../lib/sources";

const HOT_WORDS = ["诡秘之主", "三体", "红楼梦", "道诡异仙", "凡人修仙传"];

type AggregatedBook = SearchBook & { sources?: SearchBook[] };

// 书名与关键词越接近越靠前：完全同名 > 前缀 > 包含 > 作者匹配 > 其它，避免模糊命中的其它书挤掉正主。
export const relevance = (name: string, keyword: string, author = "") => {
  const bookName = (name || "").trim().toLowerCase();
  const authorName = (author || "").trim().toLowerCase();
  const key = (keyword || "").trim().toLowerCase();
  if (!key || !bookName) return 4;
  // 站点把「没有找到包含：xxx 的小说」当书名返回，不能因为含关键词就算相关。
  if (/没有找到|未找到|找不到|没有相关|抱歉/.test(bookName)) return 4;
  if (bookName === key) return 0;
  if (bookName.startsWith(key)) return 1;
  if (bookName.includes(key)) return 2;
  if (authorName && (authorName === key || authorName.includes(key))) return 3;
  return 4;
};

export const aggregateBooks = (
  prev: AggregatedBook[],
  next: SearchBook[],
  keyword = ""
): AggregatedBook[] => {
  // 仅去掉明确的作者标签、@前缀和分隔的“著”，不截掉作者姓名本身的末字。
  const authorKey = (author: string) =>
    (author || "")
      .trim()
      .replace(/^作者\s*[:：]\s*/, "")
      .replace(/^@+/, "")
      .replace(/\s+著$/, "")
      .replace(/\s+/g, "")
      .toLowerCase();
  const keyOf = (book: SearchBook) => JSON.stringify([(book.name || "").trim(), authorKey(book.author)]);
  const map = new Map<string, AggregatedBook>();
  prev.forEach((b) => map.set(keyOf(b), { ...b, sources: [...(b.sources ?? [b])] }));
  next.forEach((book) => {
    const key = keyOf(book);
    const existing = map.get(key);
    if (existing) {
      if (!existing.sources) existing.sources = [existing];
      if (!existing.sources.some((s) => s.origin === book.origin)) {
        existing.sources.push(book);
      }
      // 保留更完整的信息（如封面、简介、最新章节）
      if (!existing.coverUrl && book.coverUrl) existing.coverUrl = book.coverUrl;
      if (!existing.intro && book.intro) existing.intro = book.intro;
      if (!existing.latestChapterTitle && book.latestChapterTitle) existing.latestChapterTitle = book.latestChapterTitle;
    } else {
      map.set(key, { ...book, sources: [book] });
    }
  });
  return Array.from(map.values()).sort((a, b) => {
    const rank = relevance(a.name, keyword, a.author) - relevance(b.name, keyword, b.author);
    if (rank !== 0) return rank;
    const aCount = a.sources?.length ?? 1;
    const bCount = b.sources?.length ?? 1;
    if (bCount !== aCount) return bCount - aCount;
    const aLenDiff = Math.abs((a.name || "").length - keyword.length);
    const bLenDiff = Math.abs((b.name || "").length - keyword.length);
    if (aLenDiff !== bLenDiff) return aLenDiff - bLenDiff;
    return (a.name || "").localeCompare(b.name || "", "zh-Hans-CN");
  });
};

export default function DiscoverPage() {
  const savedState = useRef(loadSearchState());
  const [keyword, setKeyword] = useState(() => savedState.current?.keyword ?? "");
  const [submittedKeyword, setSubmittedKeyword] = useState(() => savedState.current?.submittedKeyword ?? "");
  const [results, setResults] = useState<AggregatedBook[]>(() => (savedState.current?.results as AggregatedBook[]) ?? []);
  const [loading, setLoading] = useState(false);
  const [searchProgress, setSearchProgress] = useState<{ completed: number; total: number } | null>(null);
  const [error, setError] = useState("");
  const [warning, setWarning] = useState(() => savedState.current?.warning ?? "");
  const [finished, setFinished] = useState(() => savedState.current?.finished ?? false);
  const [selectedBookForSources, setSelectedBookForSources] = useState<AggregatedBook | null>(null);
  const [showIrrelevant, setShowIrrelevant] = useState(false);
  const closeRef = useRef<(() => void) | null>(null);
  const navigate = useNavigate();

  const [activeTab, setActiveTab] = useState<"search" | "explore">(() => savedState.current?.activeTab ?? "search");

  // 分类与榜单探索：左侧分组书源树，右侧所选分类的书籍；默认不发起任何查询
  const [sources, setSources] = useState<BookSource[]>([]);
  const [sourcesLoaded, setSourcesLoaded] = useState(false);
  const [loadingSources, setLoadingSources] = useState(false);
  const [sourcesError, setSourcesError] = useState("");
  const [expandedGroups, setExpandedGroups] = useState<Set<string>>(() => new Set());
  const [collapsedSearchGroups, setCollapsedSearchGroups] = useState<Set<string>>(() => new Set());
  const [sourceQuery, setSourceQuery] = useState("");
  const [expandedSources, setExpandedSources] = useState<Set<string>>(
    () => new Set(savedState.current?.exploreExpanded ?? [])
  );
  const [kindsBySource, setKindsBySource] = useState<Record<string, ExploreKind[]>>(
    () => savedState.current?.exploreKinds ?? {}
  );
  const [loadingKinds, setLoadingKinds] = useState<Record<string, boolean>>({});
  const [kindsErrors, setKindsErrors] = useState<Record<string, string>>({});
  const [selectedSourceUrl, setSelectedSourceUrl] = useState(() => savedState.current?.selectedSourceUrl ?? "");
  const [selectedKindUrl, setSelectedKindUrl] = useState(() => savedState.current?.selectedKindUrl ?? "");
  const [exploreBooks, setExploreBooks] = useState<SearchBook[]>(() => savedState.current?.exploreBooks ?? []);
  const [explorePage, setExplorePage] = useState(() => savedState.current?.explorePage ?? 1);
  const [loadingExplore, setLoadingExplore] = useState(false);
  const [exploreError, setExploreError] = useState("");
  const exploreResultsRef = useRef<HTMLElement>(null);
  const exploreRequestRef = useRef(0);
  const kindsRequestsRef = useRef<Record<string, number>>({});

  const exploreGroups = useMemo(
    () => groupExploreSources(sources.filter((source) => matchesSourceQuery(source, sourceQuery))),
    [sources, sourceQuery],
  );
  const searchingSources = Boolean(sourceQuery.trim());
  const selectedSource = sources.find((s) => s.bookSourceUrl === selectedSourceUrl);
  const selectedKind = kindsBySource[selectedSourceUrl]?.find((k) => k.url === selectedKindUrl);
  const hasSelection = Boolean(selectedSourceUrl && selectedKindUrl);

  // 书源搜不到时经常返回推荐列表，默认折叠书名不含关键词的结果，避免刷屏；不删除数据。
  const relevantResults = useMemo(
    () => results.filter((book) => relevance(book.name, submittedKeyword, book.author) < 4),
    [results, submittedKeyword],
  );
  const visibleResults = showIrrelevant ? results : relevantResults;
  const hiddenCount = results.length - relevantResults.length;

  // 当搜索结果或关键字变更时，自动同步持久化
  useEffect(() => {
    if (results.length > 0 || submittedKeyword || activeTab === "explore") {
      saveSearchState({
        keyword,
        submittedKeyword,
        results,
        warning,
        finished,
        activeTab,
        selectedSourceUrl,
        selectedKindUrl,
        exploreBooks,
        explorePage,
        exploreKinds: kindsBySource,
        exploreExpanded: Array.from(expandedSources),
      });
    }
  }, [keyword, submittedKeyword, results, warning, finished, activeTab, selectedSourceUrl, selectedKindUrl, exploreBooks, explorePage, kindsBySource, expandedSources]);

  const handleOpenSourceDetail = (book: AggregatedBook, targetSource: SearchBook) => {
    const customBook: AggregatedBook = {
      ...book,
      bookUrl: targetSource.bookUrl,
      origin: targetSource.origin,
      originName: targetSource.originName || targetSource.origin,
      latestChapterTitle: targetSource.latestChapterTitle || book.latestChapterTitle,
      coverUrl: targetSource.coverUrl || book.coverUrl,
      sources: book.sources,
    };
    setSelectedBookForSources(null);
    navigate(`/book/${encodeURIComponent(targetSource.bookUrl)}`, { state: { searchBook: customBook, from: "search" } });
  };

  const resetSearch = () => {
    if (closeRef.current) {
      closeRef.current();
      closeRef.current = null;
    }
    setLoading(false);
    setSearchProgress(null);
    setResults([]);
    setError("");
    setWarning("");
    setFinished(false);
    setShowIrrelevant(false);
    clearSearchState();
  };

  const handleStopSearch = () => {
    closeRef.current?.();
    closeRef.current = null;
    setLoading(false);
    setFinished(true);
  };

  const handleSearch = (term = keyword) => {
    const key = term.trim();
    if (!key) return;
    resetSearch();
    setSubmittedKeyword(key);
    setLoading(true);
    setSearchProgress(null);

    closeRef.current = searchBookSSE(
      key,
      (batch) => {
        setResults((prev) => aggregateBooks(prev, batch, key));
      },
      (summary) => {
        closeRef.current = null;
        setLoading(false);
        setFinished(true);
        if (summary.failedSources > 0) {
          setWarning(`${summary.totalSources} 个书源中有 ${summary.failedSources} 个搜索失败。${summary.error ?? ""}`);
        }
      },
      (msg) => {
        closeRef.current = null;
        setLoading(false);
        setError(msg);
      },
      (progress) => {
        setSearchProgress({ completed: progress.completedSources, total: progress.totalSources });
      }
    );
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") handleSearch();
  };

  const handleHotWord = (word: string) => {
    setKeyword(word);
    handleSearch(word);
  };

  // 只加载启用的、真正配置了分类探索规则的书源；默认不选中、不查询
  useEffect(() => {
    if (activeTab !== "explore" || sourcesLoaded) return;
    let alive = true;
    setLoadingSources(true);
    setSourcesError("");
    getBookSources()
      .then((all) => {
        if (!alive) return;
        setSources(all.filter((s) => s.enabled !== false && hasExploreEntry(s)));
      })
      .catch((e) => {
        if (!alive) return;
        setSourcesError(e instanceof Error ? e.message : "书源加载失败");
      })
      .finally(() => {
        if (!alive) return;
        setLoadingSources(false);
        setSourcesLoaded(true);
      });
    return () => {
      alive = false;
    };
  }, [activeTab, sourcesLoaded]);

  const fetchKinds = (sourceUrl: string) => {
    const request = (kindsRequestsRef.current[sourceUrl] ?? 0) + 1;
    kindsRequestsRef.current[sourceUrl] = request;
    setLoadingKinds((prev) => ({ ...prev, [sourceUrl]: true }));
    setKindsErrors((prev) => ({ ...prev, [sourceUrl]: "" }));
    getSourceExploreKinds(sourceUrl)
      .then((list) => {
        if (kindsRequestsRef.current[sourceUrl] !== request) return;
        setKindsBySource((prev) => ({ ...prev, [sourceUrl]: list }));
      })
      .catch((e) => {
        if (kindsRequestsRef.current[sourceUrl] !== request) return;
        setKindsErrors((prev) => ({
          ...prev,
          [sourceUrl]: e instanceof Error ? e.message : "获取书源分类失败",
        }));
      })
      .finally(() => {
        if (kindsRequestsRef.current[sourceUrl] === request) {
          setLoadingKinds((prev) => ({ ...prev, [sourceUrl]: false }));
        }
      });
  };

  const handleToggleGroup = (name: string) => {
    const setGroups = searchingSources ? setCollapsedSearchGroups : setExpandedGroups;
    setGroups((prev) => {
      const next = new Set(prev);
      if (next.has(name)) next.delete(name);
      else next.add(name);
      return next;
    });
  };

  const handleToggleSource = (sourceUrl: string) => {
    const opening = !expandedSources.has(sourceUrl);
    setExpandedSources((prev) => {
      const next = new Set(prev);
      if (opening) next.add(sourceUrl);
      else next.delete(sourceUrl);
      return next;
    });
    // 展开时才拉分类；已有缓存或正在加载则不重复请求
    if (opening && kindsBySource[sourceUrl] === undefined && !loadingKinds[sourceUrl]) {
      fetchKinds(sourceUrl);
    }
  };

  const loadExploreBooks = (sourceUrl: string, kindUrl: string, page: number) => {
    const request = ++exploreRequestRef.current;
    if (exploreResultsRef.current) exploreResultsRef.current.scrollTop = 0;
    setLoadingExplore(true);
    setExploreError("");
    exploreSourceKind(sourceUrl, kindUrl, page)
      .then((books) => {
        if (request !== exploreRequestRef.current) return;
        setExploreBooks(books);
      })
      .catch((e) => {
        if (request !== exploreRequestRef.current) return;
        setExploreError(e instanceof Error ? e.message : "加载分类书籍失败");
      })
      .finally(() => {
        if (request === exploreRequestRef.current) setLoadingExplore(false);
      });
  };

  const handleSelectKind = (sourceUrl: string, kindUrl: string) => {
    if (
      sourceUrl === selectedSourceUrl &&
      kindUrl === selectedKindUrl &&
      exploreBooks.length > 0 &&
      !exploreError
    ) {
      return;
    }
    setSelectedSourceUrl(sourceUrl);
    setSelectedKindUrl(kindUrl);
    setExplorePage(1);
    loadExploreBooks(sourceUrl, kindUrl, 1);
  };

  const handlePrevPage = () => {
    if (!selectedSourceUrl || !selectedKindUrl || explorePage <= 1) return;
    const next = explorePage - 1;
    setExplorePage(next);
    loadExploreBooks(selectedSourceUrl, selectedKindUrl, next);
  };

  const handleNextPage = () => {
    if (!selectedSourceUrl || !selectedKindUrl || exploreBooks.length === 0) return;
    const next = explorePage + 1;
    setExplorePage(next);
    loadExploreBooks(selectedSourceUrl, selectedKindUrl, next);
  };

  useEffect(() => {
    return () => {
      closeRef.current?.();
    };
  }, []);

  return (
    <div className={`page discover-page${activeTab === "explore" ? " discover-exploring" : ""}`}>
      <header className="topbar">
        <Link to="/shelf" className="btn secondary small">
          ← 书架
        </Link>
        <div className="brand">发现</div>
        <div className="topbar-actions">
          <Link to="/sources" className="btn secondary small">
            书源
          </Link>
          <Link to="/settings" className="btn secondary small">
            设置
          </Link>
        </div>
      </header>

      <main className="page-content">
        <div className="discover-nav-tabs">
          <button
            type="button"
            className={`discover-tab-btn ${activeTab === "search" ? "active" : ""}`}
            onClick={() => setActiveTab("search")}
          >
            🔍 搜书找书
          </button>
          <button
            type="button"
            className={`discover-tab-btn ${activeTab === "explore" ? "active" : ""}`}
            onClick={() => setActiveTab("explore")}
          >
            🧭 书源探索与榜单
          </button>
        </div>

        {activeTab === "search" && (
          <>
            <div className="search-box-wrapper">
              <div className="search-box">
                <input
                  type="text"
                  value={keyword}
                  onChange={(e) => setKeyword(e.target.value)}
                  onKeyDown={handleKeyDown}
                  placeholder="搜书名或作者…"
                  autoFocus
                />
                <button className="btn primary" onClick={() => handleSearch()} disabled={!keyword.trim()}>
                  {loading ? "搜索中…" : "搜索"}
                </button>
              </div>
            </div>

            {warning && <p className="results-meta" role="status">{warning}</p>}

            {results.length === 0 && loading && !error && (
              <div className="explore-loading search-loading-panel">
                <div className="loader" />
                <p>
                  正在并发搜索《{submittedKeyword}》
                  {searchProgress ? `（已检测 ${searchProgress.completed} / ${searchProgress.total} 个书源）` : "…"}
                </p>
                <button type="button" className="btn secondary small" onClick={handleStopSearch}>
                  停止搜索
                </button>
              </div>
            )}

            {results.length === 0 && !loading && !error && (
              <div className="empty-state">
                <div className="empty-icon">🔍</div>
                <h3>{finished ? (warning ? "成功搜索的书源暂无结果" : "没有找到相关书籍") : "想看点什么？"}</h3>
                <p>{finished ? (warning ? "部分书源未能完成搜索，请检查书源后再试。" : `“${submittedKeyword}” 的搜索已结束，请换个关键词或检查书源。`) : "输入关键词，多书源会同时帮你找。"}</p>
                <div className="hot-words">
                  {HOT_WORDS.map((word) => (
                    <button key={word} className="btn secondary small" onClick={() => handleHotWord(word)}>
                      {word}
                    </button>
                  ))}
                </div>
              </div>
            )}

            {error && (
              <div className="empty-state">
                <div className="empty-icon">⚠️</div>
                <h3>搜索出问题</h3>
                <p>{error}</p>
                <button className="btn primary" onClick={() => handleSearch()}>
                  再试一次
                </button>
              </div>
            )}

            {results.length > 0 && (
              <div className="discover-results">
                <div className="results-meta" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "8px", flexWrap: "wrap" }}>
                  <span className="search-meta-status">
                    {loading && <span className="inline-loader" aria-hidden="true" />}
                    <span>
                      “{submittedKeyword}” 找到 {relevantResults.length} 本相关书籍
                      {loading && (
                        <span className="results-searching">
                          {searchProgress
                            ? ` · 搜索中 (${searchProgress.completed}/${searchProgress.total})`
                            : " · 正在继续搜索书源…"}
                        </span>
                      )}
                      {finished && !loading && <span className="results-done">（搜索结束）</span>}
                    </span>
                  </span>
                  <div style={{ display: "flex", gap: "8px" }}>
                    {hiddenCount > 0 && (
                      <button
                        type="button"
                        className="btn secondary small"
                        onClick={() => setShowIrrelevant((shown) => !shown)}
                        title="这些书名的字面与关键词无关，多为书源搜不到时返回的推荐列表"
                      >
                        {showIrrelevant ? `隐藏 ${hiddenCount} 条无关结果` : `显示 ${hiddenCount} 条无关结果`}
                      </button>
                    )}
                    {loading && (
                      <button
                        type="button"
                        className="btn secondary small"
                        onClick={handleStopSearch}
                        title="停止继续搜索剩余书源"
                      >
                        停止搜索
                      </button>
                    )}
                    <button
                      type="button"
                      className="btn secondary small"
                      onClick={resetSearch}
                      title="清空当前搜索结果"
                    >
                      清空结果
                    </button>
                  </div>
                </div>
                <div className="result-list">
                  {visibleResults.map((book) => (
                    <div
                      key={`${book.bookUrl}::${book.origin}::${book.author}`}
                      className="result-card"
                      onClick={() => navigate(`/book/${encodeURIComponent(book.bookUrl)}`, { state: { searchBook: book, from: "search" } })}
                    >
                      <div className="result-cover">
                        {book.coverUrl ? (
                          <img src={book.coverUrl} alt={book.name} loading="lazy" />
                        ) : (
                          <div className="cover-placeholder small">
                            {(book.name || "?").slice(0, 1)}
                          </div>
                        )}
                      </div>
                      <div className="result-info">
                        <div className="result-title-row">
                          <span className="result-title">{book.name}</span>
                          <span
                            className="result-source-badge"
                            onClick={(e) => {
                              e.stopPropagation();
                              setSelectedBookForSources(book);
                            }}
                            title="点击查看所有命中的书源"
                          >
                            ({book.sources?.length ?? 1}书源)
                          </span>
                        </div>
                        <div className="result-author">{book.author}</div>
                        {book.intro && <div className="result-intro">{book.intro}</div>}
                        <div className="result-footer-row">
                          <div className="result-origin-tag">
                            <span>源: {book.originName || "默认书源"}</span>
                            {book.latestChapterTitle && (
                              <span className="result-latest-chapter"> · 最新: {book.latestChapterTitle}</span>
                            )}
                          </div>
                          <button
                            type="button"
                            className="btn secondary small btn-view-sources"
                            onClick={(e) => {
                              e.stopPropagation();
                              setSelectedBookForSources(book);
                            }}
                          >
                            查看书源 ({(book.sources?.length ?? 1)})
                          </button>
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </>
        )}

        {activeTab === "explore" && (
          <div className="explore-layout">
            <aside className="explore-pane explore-source-pane">
              <div className="explore-pane-head">
                <span>书源分类</span>
                <span className="explore-count">{sources.length}</span>
              </div>

              {sources.length > 0 && (
                <div className="search-box source-search">
                  <input
                    type="search"
                    aria-label="搜索书源"
                    value={sourceQuery}
                    onChange={(e) => {
                      setSourceQuery(e.target.value);
                      setCollapsedSearchGroups(new Set());
                    }}
                    placeholder="搜索书源名称、分组或地址"
                  />
                </div>
              )}

              {loadingSources ? (
                <div className="explore-pane-tip">正在读取书源…</div>
              ) : sourcesError ? (
                <div className="explore-pane-tip error">
                  <span>{sourcesError}</span>
                  <button
                    type="button"
                    className="explore-kinds-retry"
                    onClick={() => {
                      setSourcesLoaded(false);
                      setSourcesError("");
                    }}
                  >
                    重试
                  </button>
                </div>
              ) : exploreGroups.length === 0 ? (
                <div className="explore-pane-tip">
                  {searchingSources ? "没有匹配的书源" : "没有配置分类探索规则的书源"}
                </div>
              ) : (
                <div className="explore-tree">
                  {exploreGroups.map((group) => {
                    const collapsed = searchingSources
                      ? collapsedSearchGroups.has(group.name)
                      : !expandedGroups.has(group.name);
                    return (
                      <div className="explore-group" key={group.name}>
                        <button
                          type="button"
                          className="explore-group-head"
                          onClick={() => handleToggleGroup(group.name)}
                          aria-expanded={!collapsed}
                        >
                          <span className="tree-caret">{collapsed ? "▸" : "▾"}</span>
                          <span className="explore-group-name">{group.name}</span>
                          <span className="explore-group-count">{group.sources.length}</span>
                        </button>

                        {!collapsed &&
                          group.sources.map((source) => {
                            const open = expandedSources.has(source.bookSourceUrl);
                            const sourceKinds = kindsBySource[source.bookSourceUrl];
                            return (
                              <div className="explore-source" key={source.bookSourceUrl}>
                                <button
                                  type="button"
                                  className={`explore-source-head ${
                                    source.bookSourceUrl === selectedSourceUrl ? "active" : ""
                                  }`}
                                  onClick={() => handleToggleSource(source.bookSourceUrl)}
                                  aria-expanded={open}
                                  title={`${source.bookSourceName}\n${source.bookSourceUrl}`}
                                >
                                  <span className="tree-caret">{open ? "▾" : "▸"}</span>
                                  <span className="explore-source-name">{source.bookSourceName}</span>
                                  {sourceKinds ? (
                                    <span className="explore-source-count">{sourceKinds.length}</span>
                                  ) : null}
                                </button>

                                {open && (
                                  <div className="explore-kinds">
                                    {loadingKinds[source.bookSourceUrl] ? (
                                      <span className="explore-kinds-tip">加载分类…</span>
                                    ) : kindsErrors[source.bookSourceUrl] ? (
                                      <span className="explore-kinds-tip error">
                                        {kindsErrors[source.bookSourceUrl]}
                                        <button
                                          type="button"
                                          className="explore-kinds-retry"
                                          onClick={() => fetchKinds(source.bookSourceUrl)}
                                        >
                                          重试
                                        </button>
                                      </span>
                                    ) : !sourceKinds || sourceKinds.length === 0 ? (
                                      <span className="explore-kinds-tip">该源未返回分类</span>
                                    ) : (
                                      sourceKinds.map((kind) => (
                                        <button
                                          type="button"
                                          key={kind.url}
                                          className={`kind-chip ${
                                            source.bookSourceUrl === selectedSourceUrl &&
                                            kind.url === selectedKindUrl
                                              ? "active"
                                              : ""
                                          }`}
                                          onClick={() =>
                                            handleSelectKind(source.bookSourceUrl, kind.url)
                                          }
                                        >
                                          {kind.title}
                                        </button>
                                      ))
                                    )}
                                  </div>
                                )}
                              </div>
                            );
                          })}
                      </div>
                    );
                  })}
                </div>
              )}
            </aside>

            <section className="explore-pane explore-result-pane" ref={exploreResultsRef} tabIndex={0} aria-label="分类书籍">
              {hasSelection ? (
                <>
                  <div className="explore-result-head">
                    <div>
                      <div className="explore-result-title">
                        {selectedSource?.bookSourceName ?? selectedSourceUrl}
                        <span className="explore-result-kind">
                          {" / "}
                          {selectedKind?.title ?? selectedKindUrl}
                        </span>
                      </div>
                      <div className="explore-result-sub">第 {explorePage} 页</div>
                    </div>
                  </div>

                  {loadingExplore ? (
                    <div className="explore-loading">
                      <div className="loader" />
                      <p>正在载入书籍列表…</p>
                    </div>
                  ) : exploreError ? (
                    <div className="empty-state">
                      <div className="empty-icon">⚠️</div>
                      <h3>探索出错了</h3>
                      <p style={{ maxWidth: 480, margin: "0 auto 16px" }}>{exploreError}</p>
                      <button
                        type="button"
                        className="btn primary small"
                        onClick={() =>
                          loadExploreBooks(selectedSourceUrl, selectedKindUrl, explorePage)
                        }
                      >
                        🔄 重试
                      </button>
                    </div>
                  ) : exploreBooks.length === 0 ? (
                    <div className="empty-state">
                      <div className="empty-icon">📖</div>
                      <h3>此分类下暂无书籍</h3>
                      <p>请在左侧换一个分类或书源。</p>
                      {explorePage > 1 && (
                        <button type="button" className="btn secondary small" onClick={handlePrevPage}>
                          ← 返回上一页
                        </button>
                      )}
                    </div>
                  ) : (
                    <>
                      <div className="explore-books-grid">
                        {exploreBooks.map((book) => (
                          <div
                            key={book.bookUrl}
                            className="result-card explore-card"
                            onClick={() =>
                              navigate(`/book/${encodeURIComponent(book.bookUrl)}`, {
                                state: { searchBook: book },
                              })
                            }
                          >
                            <div className="result-cover">
                              {book.coverUrl ? (
                                <img src={book.coverUrl} alt={book.name} loading="lazy" />
                              ) : (
                                <div className="cover-placeholder small">
                                  {(book.name || "?").slice(0, 1)}
                                </div>
                              )}
                            </div>
                            <div className="result-info">
                              <h4 className="result-title">{book.name}</h4>
                              <div className="result-author">{book.author || "佚名"}</div>
                              {book.intro && <div className="result-intro">{book.intro}</div>}
                              <div className="result-footer-row">
                                <span className="source-tag">{book.originName || "网络书源"}</span>
                                {book.latestChapterTitle && (
                                  <span className="result-latest-chapter">
                                    最新: {book.latestChapterTitle}
                                  </span>
                                )}
                              </div>
                            </div>
                          </div>
                        ))}
                      </div>

                      <div className="explore-pagination">
                        <button
                          type="button"
                          className="btn secondary small"
                          disabled={explorePage <= 1 || loadingExplore}
                          onClick={handlePrevPage}
                        >
                          ← 上一页
                        </button>
                        <span className="page-indicator">第 {explorePage} 页</span>
                        <button
                          type="button"
                          className="btn secondary small"
                          disabled={exploreBooks.length === 0 || loadingExplore}
                          onClick={handleNextPage}
                        >
                          下一页 →
                        </button>
                      </div>
                    </>
                  )}
                </>
              ) : (
                <div className="explore-placeholder">
                  <div className="empty-icon">🧭</div>
                  <h3>选择左侧书源分类开始探索</h3>
                  <p>展开书源后选择一个分类，才会在右侧加载书籍。</p>
                </div>
              )}
            </section>
          </div>
        )}

        {selectedBookForSources && (
          <div className="modal-overlay" onClick={() => setSelectedBookForSources(null)}>
            <div className="modal-card source-modal" onClick={(e) => e.stopPropagation()}>
              <div className="modal-header">
                <div>
                  <h3 className="modal-title">《{selectedBookForSources.name}》的所有书源</h3>
                  <p className="modal-subtitle">
                    {selectedBookForSources.author} · 命中 {selectedBookForSources.sources?.length ?? 1} 个书源
                  </p>
                </div>
                <button
                  type="button"
                  className="btn secondary small close-btn"
                  onClick={() => setSelectedBookForSources(null)}
                >
                  ✕
                </button>
              </div>
              <div className="modal-source-list">
                {(selectedBookForSources.sources ?? [selectedBookForSources]).map((s, idx) => (
                  <div key={s.bookUrl || idx} className="modal-source-item">
                    <div className="modal-source-main">
                      <div className="modal-source-header">
                        <span className="modal-source-name">{s.originName || s.origin}</span>
                        {s.origin === selectedBookForSources.origin && (
                          <span className="current-badge">当前首选</span>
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
                        onClick={() => handleOpenSourceDetail(selectedBookForSources, s)}
                      >
                        选择此源
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
