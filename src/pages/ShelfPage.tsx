import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import {
  checkBookshelfUpdatesStream,
  deleteBook,
  getBookshelf,
  updateBookGroup,
} from "../api/client";
import type { Book, BookUpdateResult, ReadingCursor } from "../api/types";
import BookCard from "../components/BookCard";
import ConfirmModal from "../components/ConfirmModal";
import ImportTxtModal from "../components/ImportTxtModal";
import {
  KEYS,
  loadCustomGroups,
  loadLastReading,
  saveCustomGroups,
  storage,
  type CustomGroup,
  type ShelfSortMode,
} from "../lib/storage";

export default function ShelfPage() {
  const [books, setBooks] = useState<Book[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [toDelete, setToDelete] = useState<Book | null>(null);
  const [lastReading, setLastReading] = useState<ReadingCursor | null>(null);

  // 分组与排序状态
  const [groups, setGroups] = useState<CustomGroup[]>(() => loadCustomGroups());
  const [activeGroup, setActiveGroup] = useState<string | number>(() =>
    storage.get<string | number>(KEYS.shelfGroup, "all")
  );
  const [sortMode, setSortMode] = useState<ShelfSortMode>(() =>
    storage.get<ShelfSortMode>(KEYS.shelfSort, "recent")
  );
  const [shelfSearch, setShelfSearch] = useState("");
  const [showImportModal, setShowImportModal] = useState(false);
  const [bookToSetGroup, setBookToSetGroup] = useState<Book | null>(null);
  const [showAddGroupModal, setShowAddGroupModal] = useState(false);
  const [newGroupName, setNewGroupName] = useState("");

  // 追更状态
  const [updateResults, setUpdateResults] = useState<Map<string, BookUpdateResult>>(new Map());
  const [isCheckingUpdates, setIsCheckingUpdates] = useState(false);
  const [checkProgress, setCheckProgress] = useState<{ done: number; total: number }>({ done: 0, total: 0 });
  const checkCancelRef = useRef<(() => void) | null>(null);
  const checkRunIdRef = useRef(0);

  const navigate = useNavigate();

  const load = async () => {
    setLoading(true);
    setError("");
    try {
      const list = await getBookshelf();
      setBooks(list);
      const cursor = loadLastReading();
      setLastReading(cursor && list.some((b) => b.bookUrl === cursor.bookUrl) ? cursor : null);
    } catch (e) {
      setError(e instanceof Error ? e.message : "书架加载失败");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    load();
    return () => {
      checkRunIdRef.current++;
      checkCancelRef.current?.();
      checkCancelRef.current = null;
    };
  }, []);

  const handleCheckUpdates = () => {
    if (isCheckingUpdates) {
      checkRunIdRef.current++;
      checkCancelRef.current?.();
      checkCancelRef.current = null;
      setIsCheckingUpdates(false);
      return;
    }
    if (books.length === 0) return;

    const runId = ++checkRunIdRef.current;
    setUpdateResults(new Map());
    setCheckProgress({ done: 0, total: books.length });
    setIsCheckingUpdates(true);

    const { promise, cancel } = checkBookshelfUpdatesStream((item) => {
      if (runId !== checkRunIdRef.current) return;
      setUpdateResults((prev) => new Map(prev).set(item.bookUrl, item));
      setCheckProgress((prev) => ({ ...prev, done: prev.done + 1 }));
    });
    checkCancelRef.current = cancel;

    promise
      .then((results) => {
        if (runId !== checkRunIdRef.current) return;
        const map = new Map<string, BookUpdateResult>();
        results.forEach((r) => {
          map.set(r.bookUrl, r);
        });
        setUpdateResults(map);
        load();
      })
      .catch((e) => {
        if (runId !== checkRunIdRef.current) return;
        console.error("检查更新失败:", e);
      })
      .finally(() => {
        if (runId !== checkRunIdRef.current) return;
        setIsCheckingUpdates(false);
        checkCancelRef.current = null;
      });
  };

  const handleBookClick = (book: Book) => {
    const encoded = encodeURIComponent(book.bookUrl);
    if (book.durChapterIndex > 0) {
      navigate(`/read/${encoded}`, { state: { chapterIndex: book.durChapterIndex } });
    } else {
      navigate(`/book/${encoded}`);
    }
  };

  const confirmDelete = async () => {
    if (!toDelete) return;
    try {
      await deleteBook(toDelete);
      setBooks((prev) => prev.filter((b) => b.bookUrl !== toDelete.bookUrl));
      setLastReading(loadLastReading());
    } catch (e) {
      alert(e instanceof Error ? e.message : "删除失败");
    } finally {
      setToDelete(null);
    }
  };

  const handleSelectGroup = (g: string | number) => {
    setActiveGroup(g);
    storage.set(KEYS.shelfGroup, g);
  };

  const handleSelectSort = (mode: ShelfSortMode) => {
    setSortMode(mode);
    storage.set(KEYS.shelfSort, mode);
  };

  const handleAssignGroup = async (book: Book, groupId: number | null) => {
    try {
      await updateBookGroup(book.bookUrl, groupId);
      setBooks((prev) =>
        prev.map((b) => (b.bookUrl === book.bookUrl ? { ...b, group: groupId ?? undefined } : b))
      );
      setBookToSetGroup(null);
    } catch (e) {
      alert(e instanceof Error ? e.message : "修改分组失败");
    }
  };

  const handleCreateGroup = () => {
    const name = newGroupName.trim();
    if (!name) return;
    const nextId = groups.reduce((max, g) => Math.max(max, g.id), 0) + 1;
    const next = [...groups, { id: nextId, name }];
    setGroups(next);
    saveCustomGroups(next);
    setNewGroupName("");
    setShowAddGroupModal(false);
  };

  // 统计各个分组下的书籍数量
  const hasUpdateBooksCount = useMemo(() => {
    return books.filter((b) => updateResults.get(b.bookUrl)?.hasUpdate).length;
  }, [books, updateResults]);

  const localBooksCount = useMemo(() => {
    return books.filter((b) => b.origin === "local").length;
  }, [books]);

  // 分组与搜索过滤
  const filteredBooks = useMemo(() => {
    return books.filter((book) => {
      if (shelfSearch.trim()) {
        const q = shelfSearch.trim().toLowerCase();
        const matchName = book.name.toLowerCase().includes(q);
        const matchAuthor = (book.author || "").toLowerCase().includes(q);
        if (!matchName && !matchAuthor) return false;
      }
      if (activeGroup === "all") return true;
      if (activeGroup === "local") return book.origin === "local";
      if (activeGroup === "updates") return updateResults.get(book.bookUrl)?.hasUpdate;
      return book.group === activeGroup;
    });
  }, [books, shelfSearch, activeGroup, updateResults]);

  // 排序
  const sortedBooks = useMemo(() => {
    return [...filteredBooks].sort((a, b) => {
      if (sortMode === "updated") {
        const aUp = updateResults.get(a.bookUrl)?.hasUpdate ? 1 : 0;
        const bUp = updateResults.get(b.bookUrl)?.hasUpdate ? 1 : 0;
        if (bUp !== aUp) return bUp - aUp;
        return (b.durChapterTime || 0) - (a.durChapterTime || 0);
      }
      if (sortMode === "name") {
        return a.name.localeCompare(b.name, "zh-Hans-CN");
      }
      if (sortMode === "chapters") {
        return b.totalChapterNum - a.totalChapterNum;
      }
      return (b.durChapterTime || 0) - (a.durChapterTime || 0);
    });
  }, [filteredBooks, sortMode, updateResults]);

  return (
    <div className="page shelf-page">
      <header className="topbar">
        <div className="brand">摸鱼阅读</div>
        <div className="topbar-actions">
          <button
            type="button"
            className="btn secondary small"
            onClick={() => setShowImportModal(true)}
            title="导入本地 TXT 电子书"
          >
            📂 导入 TXT
          </button>
          <button
            type="button"
            className={`btn small ${isCheckingUpdates ? "danger" : "secondary"}`}
            onClick={handleCheckUpdates}
            disabled={books.length === 0}
          >
            {isCheckingUpdates
              ? `追更中 (${checkProgress.done}/${checkProgress.total})`
              : "🔄 检查更新"}
          </button>
          <Link to="/discover" className="btn secondary small">
            发现
          </Link>
          <Link to="/sources" className="btn secondary small">
            书源
          </Link>
          <Link to="/settings" className="btn secondary small">
            设置
          </Link>
        </div>
      </header>

      <main className="page-content">
        {loading && books.length === 0 ? (
          <div className="empty-state">
            <div className="loader" />
            <p>书架加载中…</p>
          </div>
        ) : error ? (
          <div className="empty-state">
            <div className="empty-icon">⚠️</div>
            <h3>加载出错</h3>
            <p>{error}</p>
            <button className="btn primary" onClick={load}>
              再试一次
            </button>
          </div>
        ) : books.length === 0 ? (
          <div className="empty-state">
            <div className="empty-icon">📚</div>
            <h3>书架空空如也</h3>
            <p>去搜几本想看的小说，或者导入本地 TXT 加入书架吧。</p>
            <div className="empty-actions">
              <Link to="/discover" className="btn primary">
                去发现
              </Link>
              <button
                type="button"
                className="btn secondary"
                onClick={() => setShowImportModal(true)}
              >
                导入本地 TXT
              </button>
            </div>
          </div>
        ) : (
          <>
            {lastReading && (
              <div
                className="continue-card"
                onClick={() =>
                  navigate(`/read/${encodeURIComponent(lastReading.bookUrl)}`, {
                    state: { chapterIndex: lastReading.chapterIndex },
                  })
                }
              >
                <div className="continue-meta">
                  <span className="continue-label">继续上次阅读</span>
                  <span className="continue-arrow">→</span>
                </div>
                <div className="continue-title">
                  {books.find((b) => b.bookUrl === lastReading.bookUrl)?.name ||
                    (lastReading.bookUrl.length > 40
                      ? `${lastReading.bookUrl.slice(0, 40)}…`
                      : lastReading.bookUrl)}
                </div>
                <div className="continue-chapter">第 {lastReading.chapterIndex + 1} 章</div>
              </div>
            )}

            {/* 书架分组控制栏 */}
            <div className="shelf-group-tabs">
              <button
                type="button"
                className={`shelf-group-chip ${activeGroup === "all" ? "active" : ""}`}
                onClick={() => handleSelectGroup("all")}
              >
                全部 ({books.length})
              </button>
              {hasUpdateBooksCount > 0 && (
                <button
                  type="button"
                  className={`shelf-group-chip has-update-chip ${activeGroup === "updates" ? "active" : ""}`}
                  onClick={() => handleSelectGroup("updates")}
                >
                  有更新 (+{hasUpdateBooksCount})
                </button>
              )}
              {localBooksCount > 0 && (
                <button
                  type="button"
                  className={`shelf-group-chip ${activeGroup === "local" ? "active" : ""}`}
                  onClick={() => handleSelectGroup("local")}
                >
                  本地书籍 ({localBooksCount})
                </button>
              )}
              {groups.map((g) => {
                const count = books.filter((b) => b.group === g.id).length;
                return (
                  <button
                    key={g.id}
                    type="button"
                    className={`shelf-group-chip ${activeGroup === g.id ? "active" : ""}`}
                    onClick={() => handleSelectGroup(g.id)}
                  >
                    {g.name} ({count})
                  </button>
                );
              })}
              <button
                type="button"
                className="shelf-group-chip add-group-chip"
                onClick={() => setShowAddGroupModal(true)}
                title="创建新分组"
              >
                + 分组
              </button>
            </div>

            {/* 排序与搜索筛选栏 */}
            <div className="shelf-sub-bar">
              <div className="shelf-search-box">
                <input
                  type="text"
                  placeholder="搜索书架内书籍或作者…"
                  value={shelfSearch}
                  onChange={(e) => setShelfSearch(e.target.value)}
                />
                {shelfSearch && (
                  <button
                    type="button"
                    className="clear-search-btn"
                    onClick={() => setShelfSearch("")}
                  >
                    ✕
                  </button>
                )}
              </div>
              <div className="shelf-sort-controls">
                <span className="sort-label">排序：</span>
                <select
                  className="shelf-sort-select"
                  value={sortMode}
                  onChange={(e) => handleSelectSort(e.target.value as ShelfSortMode)}
                >
                  <option value="recent">最近阅读</option>
                  <option value="updated">有更新优先</option>
                  <option value="name">书名拼音</option>
                  <option value="chapters">总章节数</option>
                </select>
              </div>
            </div>

            {sortedBooks.length === 0 ? (
              <div className="empty-state sub-empty">
                <div className="empty-icon">🔍</div>
                <h3>该分组下暂无书籍</h3>
                <p>{shelfSearch ? "换个关键词搜搜看吧" : "可以将书籍移动到此分组"}</p>
              </div>
            ) : (
              <div className="book-grid">
                {sortedBooks.map((book) => {
                  const res = updateResults.get(book.bookUrl);
                  const hasUpdate = res ? res.hasUpdate : false;
                  const updateCount =
                    res && res.newTotal > res.oldTotal ? res.newTotal - res.oldTotal : undefined;
                  const gName = book.group
                    ? groups.find((g) => g.id === book.group)?.name
                    : undefined;

                  return (
                    <BookCard
                      key={book.bookUrl}
                      book={book}
                      hasUpdate={hasUpdate}
                      updateCount={updateCount}
                      groupName={gName}
                      onClick={() => handleBookClick(book)}
                      onDelete={() => setToDelete(book)}
                      onEditGroup={() => setBookToSetGroup(book)}
                    />
                  );
                })}
              </div>
            )}
          </>
        )}
      </main>

      {/* 导入本地 TXT 弹窗 */}
      <ImportTxtModal
        isOpen={showImportModal}
        onClose={() => setShowImportModal(false)}
        onSuccess={(newBook) => {
          setBooks((prev) => [newBook, ...prev]);
          load();
        }}
      />

      {/* 修改书籍分组弹窗 */}
      {bookToSetGroup && (
        <div className="modal-overlay" onClick={() => setBookToSetGroup(null)}>
          <div
            className="modal-content group-modal"
            role="dialog"
            aria-modal={true}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-header">
              <h3>设置《{bookToSetGroup.name}》的分组</h3>
              <button
                type="button"
                className="btn secondary small close-btn"
                onClick={() => setBookToSetGroup(null)}
              >
                ✕
              </button>
            </div>
            <div className="modal-body group-modal-body">
              <div className="group-options-list">
                <button
                  type="button"
                  className={`btn secondary group-choice-btn ${!bookToSetGroup.group ? "active" : ""}`}
                  onClick={() => handleAssignGroup(bookToSetGroup, null)}
                >
                  无分组
                </button>
                {groups.map((g) => (
                  <button
                    key={g.id}
                    type="button"
                    className={`btn secondary group-choice-btn ${bookToSetGroup.group === g.id ? "active" : ""}`}
                    onClick={() => handleAssignGroup(bookToSetGroup, g.id)}
                  >
                    {g.name}
                  </button>
                ))}
              </div>
            </div>
          </div>
        </div>
      )}

      {/* 新建分组弹窗 */}
      {showAddGroupModal && (
        <div className="modal-overlay" onClick={() => setShowAddGroupModal(false)}>
          <div
            className="modal-content add-group-modal"
            role="dialog"
            aria-modal={true}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="modal-header">
              <h3>新建书架分组</h3>
              <button
                type="button"
                className="btn secondary small close-btn"
                onClick={() => setShowAddGroupModal(false)}
              >
                ✕
              </button>
            </div>
            <div className="modal-body">
              <div className="form-item">
                <label htmlFor="new-group-name">分组名称：</label>
                <input
                  id="new-group-name"
                  type="text"
                  placeholder="如：技术文档、玄幻追更、已读完"
                  value={newGroupName}
                  onChange={(e) => setNewGroupName(e.target.value)}
                  autoFocus
                  onKeyDown={(e) => {
                    if (e.key === "Enter") handleCreateGroup();
                  }}
                />
              </div>
            </div>
            <div className="modal-footer">
              <button
                type="button"
                className="btn secondary"
                onClick={() => setShowAddGroupModal(false)}
              >
                取消
              </button>
              <button
                type="button"
                className="btn primary"
                onClick={handleCreateGroup}
                disabled={!newGroupName.trim()}
              >
                创建
              </button>
            </div>
          </div>
        </div>
      )}

      {/* 删除确认弹窗 */}
      {toDelete && (
        <ConfirmModal
          title="删除书籍"
          message={`确定要删除《${toDelete.name}》吗？进度会一起没掉。`}
          onConfirm={confirmDelete}
          onCancel={() => setToDelete(null)}
        />
      )}
    </div>
  );
}
