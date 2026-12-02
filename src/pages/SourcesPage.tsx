import { useEffect, useMemo, useRef, useState } from "react";
import { Link } from "react-router-dom";
import {
  deleteAllBookSources,
  deleteBookSources,
  getBookSources,
  probeBookSourcesStream,
  readRemoteSourceFile,
  saveBookSources,
  saveBookSource,
} from "../api/client";
import type { BookSource, SourceHealthResult } from "../api/types";
import ConfirmModal from "../components/ConfirmModal";
import WarehouseSyncModal from "../components/WarehouseSyncModal";
import {
  collectSourceGroupNames,
  matchesSourceQuery,
  splitSourceGroupNames,
  UNGROUPED_SOURCE_GROUP,
} from "../lib/sources";

const parseSourcesPayload = (raw: string): unknown[] => {
  try {
    const trimmed = raw.trim().replace(/^\uFEFF/, "");
    let parsed: unknown = JSON.parse(trimmed);
    if (typeof parsed === "string") {
      parsed = JSON.parse(parsed);
    }
    if (parsed && typeof parsed === "object") {
      const container = parsed as Record<string, unknown>;
      parsed = container.bookSource ?? container.bookSources ?? container;
    }
    const list = Array.isArray(parsed) ? parsed : [parsed];
    return list.map((item) => (typeof item === "string" ? JSON.parse(item) : item));
  } catch {
    throw new Error("JSON 解析失败，请检查格式");
  }
};

export default function SourcesPage() {
  const [sources, setSources] = useState<BookSource[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [importUrl, setImportUrl] = useState("");
  const [importText, setImportText] = useState("");
  const [importing, setImporting] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [confirmBatchDelete, setConfirmBatchDelete] = useState(false);
  const [confirmDeleteDead, setConfirmDeleteDead] = useState(false);
  const [showWarehouseModal, setShowWarehouseModal] = useState(false);

  // 测速与健康度状态
  const [probeResults, setProbeResults] = useState<Map<string, SourceHealthResult>>(new Map());
  const [isProbing, setIsProbing] = useState(false);
  const [probeProgress, setProbeProgress] = useState<{ done: number; total: number }>({ done: 0, total: 0 });
  const [filterTab, setFilterTab] = useState<"all" | "enabled" | "dead">("all");
  const [sourceQuery, setSourceQuery] = useState("");
  const [groupFilter, setGroupFilter] = useState<string>("all");
  const [groupEditor, setGroupEditor] = useState<{ sources: BookSource[]; value: string } | null>(
    null
  );
  const [savingGroup, setSavingGroup] = useState(false);
  const probeCancelRef = useRef<(() => void) | null>(null);
  const probeRunIdRef = useRef(0);

  const load = async () => {
    setLoading(true);
    setError("");
    try {
      const list = await getBookSources();
      setSources(list);
      setSelected(new Set());
    } catch (e) {
      setError(e instanceof Error ? e.message : "书源加载失败");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    load();
    return () => {
      probeRunIdRef.current++;
      probeCancelRef.current?.();
      probeCancelRef.current = null;
    };
  }, []);

  const enabledCount = useMemo(
    () => sources.filter((s) => s.enabled !== false).length,
    [sources]
  );

  const aliveCount = useMemo(
    () => Array.from(probeResults.values()).filter((r) => r.isAlive).length,
    [probeResults]
  );

  const deadCount = useMemo(
    () => Array.from(probeResults.values()).filter((r) => !r.isAlive).length,
    [probeResults]
  );

  const toggleSource = async (source: BookSource) => {
    const next = { ...source, enabled: source.enabled === false };
    setSources((prev) =>
      prev.map((s) => (s.bookSourceUrl === source.bookSourceUrl ? next : s))
    );
    try {
      await saveBookSource(next);
    } catch (e) {
      alert(e instanceof Error ? e.message : "更新失败");
      setSources((prev) =>
        prev.map((s) => (s.bookSourceUrl === source.bookSourceUrl ? source : s))
      );
    }
  };

  const deleteSource = async (source: BookSource) => {
    try {
      await deleteBookSources([source]);
      setSources((prev) => prev.filter((s) => s.bookSourceUrl !== source.bookSourceUrl));
      setSelected((prev) => {
        const next = new Set(prev);
        next.delete(source.bookSourceUrl);
        return next;
      });
      setProbeResults((prev) => {
        const next = new Map(prev);
        next.delete(source.bookSourceUrl);
        return next;
      });
    } catch (e) {
      alert(e instanceof Error ? e.message : "删除失败");
    }
  };

  const toggleSelect = (url: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(url)) next.delete(url);
      else next.add(url);
      return next;
    });
  };

  const selectAll = () => {
    setSelected(new Set(filteredSources.map((s) => s.bookSourceUrl)));
  };

  const selectNone = () => setSelected(new Set());

  const handleBatchDelete = async () => {
    if (selected.size === 0) return;
    const targets = sources.filter((s) => selected.has(s.bookSourceUrl));
    try {
      await deleteBookSources(targets);
      setSources((prev) => prev.filter((s) => !selected.has(s.bookSourceUrl)));
      setSelected(new Set());
    } catch (e) {
      alert(e instanceof Error ? e.message : "批量删除失败");
    } finally {
      setConfirmBatchDelete(false);
    }
  };

  const handleClearAll = async () => {
    try {
      await deleteAllBookSources();
      setSources([]);
      setSelected(new Set());
      setProbeResults(new Map());
    } catch (e) {
      alert(e instanceof Error ? e.message : "清空失败");
    } finally {
      setConfirmClear(false);
    }
  };

  // 触发快速测速
  const handleToggleProbe = () => {
    if (isProbing) {
      probeRunIdRef.current++;
      probeCancelRef.current?.();
      probeCancelRef.current = null;
      setIsProbing(false);
      return;
    }
    const targetSources = sources;
    if (targetSources.length === 0) return;

    const runId = ++probeRunIdRef.current;
    setProbeResults(new Map());
    setProbeProgress({ done: 0, total: targetSources.length });
    setIsProbing(true);

    const { promise, cancel } = probeBookSourcesStream({
      urls: targetSources.map((s) => s.bookSourceUrl),
      timeoutMs: 2500,
      onItem: (item) => {
        if (runId !== probeRunIdRef.current) return;
        setProbeResults((prev) => new Map(prev).set(item.bookSourceUrl, item));
        setProbeProgress((prev) => ({ ...prev, done: prev.done + 1 }));
      },
    });
    probeCancelRef.current = cancel;

    promise
      .then((results) => {
        if (runId !== probeRunIdRef.current) return;
        const map = new Map<string, SourceHealthResult>();
        results.forEach((r) => map.set(r.bookSourceUrl, r));
        setProbeResults(map);
        setProbeProgress({ done: results.length, total: targetSources.length });
      })
      .catch((e) => {
        if (runId !== probeRunIdRef.current) return;
        console.error("测速失败:", e);
      })
      .finally(() => {
        if (runId !== probeRunIdRef.current) return;
        setIsProbing(false);
        probeCancelRef.current = null;
      });
  };

  // 一键禁用失效源
  const handleDisableDead = async () => {
    const deadUrls = new Set(
      Array.from(probeResults.values())
        .filter((r) => !r.isAlive)
        .map((r) => r.bookSourceUrl)
    );
    if (deadUrls.size === 0) return;

    const updated = sources.map((s) =>
      deadUrls.has(s.bookSourceUrl) ? { ...s, enabled: false } : s
    );
    setSources(updated);
    try {
      await saveBookSources(updated);
      alert(`已成功禁用 ${deadUrls.size} 个失效书源，搜索速度已大幅提升！`);
    } catch (e) {
      alert(e instanceof Error ? e.message : "更新失败");
      load();
    }
  };

  // 一键删除失效源
  const handleDeleteDead = async () => {
    const deadUrls = new Set(
      Array.from(probeResults.values())
        .filter((r) => !r.isAlive)
        .map((r) => r.bookSourceUrl)
    );
    if (deadUrls.size === 0) return;

    const targets = sources.filter((s) => deadUrls.has(s.bookSourceUrl));
    try {
      await deleteBookSources(targets);
      setSources((prev) => prev.filter((s) => !deadUrls.has(s.bookSourceUrl)));
      setProbeResults((prev) => {
        const next = new Map(prev);
        deadUrls.forEach((url) => next.delete(url));
        return next;
      });
      alert(`已成功删除 ${targets.length} 个失效书源！`);
    } catch (e) {
      alert(e instanceof Error ? e.message : "删除失败");
    } finally {
      setConfirmDeleteDead(false);
    }
  };

  const importSources = async (raw: string, mode: "url" | "text") => {
    setImporting(true);
    try {
      if (mode === "url") {
        const targetUrl = importUrl.trim();
        if (!targetUrl) {
          alert("请输入书源 URL");
          return;
        }
        const msg = await readRemoteSourceFile(targetUrl);
        await load();
        setImportUrl("");
        alert(msg);
      } else {
        const payload = parseSourcesPayload(raw);
        if (payload.length === 0) {
          alert("没有解析到书源");
          return;
        }
        await saveBookSources(payload);
        await load();
        setImportText("");
        alert(`成功导入 ${payload.length} 条书源`);
      }
    } catch (e: unknown) {
      const errText =
        e instanceof Error
          ? e.message
          : typeof e === "string"
          ? e
          : JSON.stringify(e);
      alert(`导入失败: ${errText}`);
    } finally {
      setImporting(false);
    }
  };

  const groupNames = useMemo(() => collectSourceGroupNames(sources), [sources]);

  const groupCounts = useMemo(() => {
    const counts = new Map<string, number>();
    let ungrouped = 0;
    for (const source of sources) {
      const names = splitSourceGroupNames(source.bookSourceGroup);
      if (names.length === 0) ungrouped++;
      for (const name of names) {
        counts.set(name, (counts.get(name) ?? 0) + 1);
      }
    }
    return { counts, ungrouped };
  }, [sources]);

  const filteredSources = useMemo(() => {
    return sources.filter((s) => {
      if (filterTab === "enabled" && s.enabled === false) return false;
      if (filterTab === "dead") {
        const res = probeResults.get(s.bookSourceUrl);
        if (!res || res.isAlive) return false;
      }
      if (groupFilter !== "all") {
        const names = splitSourceGroupNames(s.bookSourceGroup);
        if (groupFilter === UNGROUPED_SOURCE_GROUP) {
          if (names.length > 0) return false;
        } else if (!names.includes(groupFilter)) {
          return false;
        }
      }
      return matchesSourceQuery(s, sourceQuery);
    });
  }, [sources, filterTab, probeResults, groupFilter, sourceQuery]);

  const openGroupEditor = (targets: BookSource[]) => {
    if (targets.length === 0) return;
    const value =
      targets.length === 1 ? splitSourceGroupNames(targets[0].bookSourceGroup).join(", ") : "";
    setGroupEditor({ sources: targets, value });
  };

  const handleSaveGroup = async () => {
    if (!groupEditor) return;
    const value = groupEditor.value.trim();
    const updated = groupEditor.sources.map((source) => ({
      ...source,
      bookSourceGroup: value || null,
    }));
    setSavingGroup(true);
    try {
      await saveBookSources(updated);
      const byUrl = new Map(updated.map((source) => [source.bookSourceUrl, source]));
      setSources((prev) => prev.map((source) => byUrl.get(source.bookSourceUrl) ?? source));
      setGroupEditor(null);
    } catch (e) {
      alert(e instanceof Error ? e.message : "设置分组失败");
    } finally {
      setSavingGroup(false);
    }
  };

  return (
    <div className="page sources-page">
      <header className="topbar">
        <Link to="/shelf" className="btn secondary small">
          ← 书架
        </Link>
        <div className="brand">书源管理</div>
        <div className="topbar-actions">
          <Link to="/discover" className="btn secondary small">
            发现
          </Link>
          <Link to="/settings" className="btn secondary small">
            设置
          </Link>
        </div>
      </header>

      <main className="page-content">
        <div className="sources-toolbar">
          <div className="sources-stats">
            <span className="stats-text">
              共 {sources.length} 个书源 · 启用 {enabledCount} 个
            </span>
            <div className="filter-tabs">
              <button
                className={`tab-btn ${filterTab === "all" ? "active" : ""}`}
                onClick={() => setFilterTab("all")}
              >
                全部 ({sources.length})
              </button>
              <button
                className={`tab-btn ${filterTab === "enabled" ? "active" : ""}`}
                onClick={() => setFilterTab("enabled")}
              >
                已启用 ({enabledCount})
              </button>
              {deadCount > 0 && (
                <button
                  className={`tab-btn danger ${filterTab === "dead" ? "active" : ""}`}
                  onClick={() => setFilterTab("dead")}
                >
                  失效 ({deadCount})
                </button>
              )}
            </div>
          </div>
          <div className="sources-actions">
            <button
              type="button"
              className="btn primary small"
              onClick={() => setShowWarehouseModal(true)}
            >
              🌐 仓库淘源
            </button>
            <button
              className={`btn small ${isProbing ? "danger" : "primary"}`}
              onClick={handleToggleProbe}
              disabled={sources.length === 0}
            >
              {isProbing
                ? `停止测速 (${probeProgress.done}/${probeProgress.total})`
                : "⚡ 快速测速"}
            </button>
            <button className="btn secondary small" onClick={selectAll}>
              全选
            </button>
            <button className="btn secondary small" onClick={selectNone}>
              取消
            </button>
            <button
              className="btn secondary small"
              onClick={() => openGroupEditor(sources.filter((s) => selected.has(s.bookSourceUrl)))}
              disabled={selected.size === 0}
            >
              设置分组
            </button>
            <button
              className="btn danger small"
              onClick={() => setConfirmBatchDelete(true)}
              disabled={selected.size === 0}
            >
              删除选中
            </button>
            <button className="btn danger small" onClick={() => setConfirmClear(true)}>
              清空
            </button>
          </div>
        </div>

        {sources.length > 0 && (
          <div className="search-box source-search">
            <input
              type="search"
              aria-label="搜索书源"
              value={sourceQuery}
              onChange={(e) => setSourceQuery(e.target.value)}
              placeholder="搜索书源名称、分组或地址"
            />
          </div>
        )}

        {sources.length > 0 && (
          <div className="source-group-filter">
            <button
              type="button"
              className={`group-chip ${groupFilter === "all" ? "active" : ""}`}
              onClick={() => setGroupFilter("all")}
            >
              全部分组
            </button>
            {groupNames.map((name) => (
              <button
                type="button"
                key={name}
                className={`group-chip ${groupFilter === name ? "active" : ""}`}
                onClick={() => setGroupFilter(name)}
              >
                {name} ({groupCounts.counts.get(name) ?? 0})
              </button>
            ))}
            <button
              type="button"
              className={`group-chip ${
                groupFilter === UNGROUPED_SOURCE_GROUP ? "active" : ""
              }`}
              onClick={() => setGroupFilter(UNGROUPED_SOURCE_GROUP)}
            >
              {UNGROUPED_SOURCE_GROUP} ({groupCounts.ungrouped})
            </button>
          </div>
        )}

        {/* 测速结果概览栏 */}
        {probeResults.size > 0 && (
          <div className="probe-banner">
            <div className="probe-info">
              ⚡ 测速概览：共探测 {probeResults.size} 个，可用{" "}
              <span className="probe-stat alive">{aliveCount}</span> 个，失效{" "}
              <span className="probe-stat dead">{deadCount}</span> 个
            </div>
            {deadCount > 0 && (
              <div className="probe-actions">
                <button className="btn warning small" onClick={handleDisableDead}>
                  一键禁用失效源 ({deadCount})
                </button>
                <button
                  className="btn danger small"
                  onClick={() => setConfirmDeleteDead(true)}
                >
                  一键删除失效源 ({deadCount})
                </button>
              </div>
            )}
          </div>
        )}

        <div className="sources-import">
          <div className="import-row">
            <input
              type="text"
              className="url-input"
              value={importUrl}
              onChange={(e) => setImportUrl(e.target.value)}
              placeholder="书源 JSON 链接…"
            />
            <button
              className="btn primary small"
              onClick={() => importSources(importUrl, "url")}
              disabled={importing || !importUrl.trim()}
            >
              导入 URL
            </button>
          </div>
          <textarea
            className="input-area"
            rows={4}
            value={importText}
            onChange={(e) => setImportText(e.target.value)}
            placeholder="或者把书源 JSON 粘贴到这儿…"
          />
          <button
            className="btn primary small"
            onClick={() => importSources(importText, "text")}
            disabled={importing || !importText.trim()}
          >
            粘贴导入
          </button>
        </div>

        {loading ? (
          <div className="detail-loading">
            <div className="loader" />
            <p>书源加载中…</p>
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
        ) : sources.length === 0 ? (
          <div className="empty-state">
            <div className="empty-icon">📡</div>
            <h3>还没有书源</h3>
            <p>导入或粘贴 JSON 书源后就可以搜书了。</p>
          </div>
        ) : sourceQuery.trim() && filteredSources.length === 0 ? (
          <div className="empty-state">没有匹配的书源</div>
        ) : (
          <div className="sources-list">
            {filteredSources.map((source) => {
              const health = probeResults.get(source.bookSourceUrl);
              return (
                <div
                  key={source.bookSourceUrl}
                  className={`source-item ${
                    selected.has(source.bookSourceUrl) ? "selected" : ""
                  }`}
                >
                  <input
                    type="checkbox"
                    checked={selected.has(source.bookSourceUrl)}
                    onChange={() => toggleSelect(source.bookSourceUrl)}
                  />
                  <div className="source-main">
                    <div className="source-title-row">
                      <div className="source-name">{source.bookSourceName}</div>
                      {health && (
                        <span
                          className={`health-badge ${
                            health.isAlive
                              ? (health.latencyMs ?? 0) < 600
                                ? "good"
                                : "warn"
                              : "bad"
                          }`}
                          title={
                            health.error ||
                            (health.isAlive ? `延迟: ${health.latencyMs}ms` : "书源失效")
                          }
                        >
                          {health.isAlive
                            ? `${health.latencyMs}ms`
                            : health.error
                            ? health.error.length > 8
                              ? health.error.slice(0, 8) + "…"
                              : health.error
                            : "失效"}
                        </span>
                      )}
                      {Array.from(new Set(splitSourceGroupNames(source.bookSourceGroup))).map(
                        (name) => (
                          <span key={name} className="source-group-tag">
                            {name}
                          </span>
                        )
                      )}
                    </div>
                    <div className="source-url">{source.bookSourceUrl}</div>
                  </div>
                  <label className="toggle">
                    <input
                      type="checkbox"
                      checked={source.enabled !== false}
                      onChange={() => toggleSource(source)}
                    />
                    <span />
                  </label>
                  <button
                    className="btn secondary small"
                    onClick={() => openGroupEditor([source])}
                  >
                    分组
                  </button>
                  <button
                    className="btn danger small"
                    onClick={() => deleteSource(source)}
                  >
                    删除
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </main>

      {groupEditor && (
        <div className="modal-overlay" onClick={() => setGroupEditor(null)}>
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <div>
                <h3 className="modal-title">设置书源分组</h3>
                <p className="modal-subtitle">
                  将 {groupEditor.sources.length} 个书源设为同一分组；多个分组用逗号分隔，留空表示未分组。
                </p>
              </div>
              <button
                type="button"
                className="btn secondary small close-btn"
                onClick={() => setGroupEditor(null)}
              >
                ✕
              </button>
            </div>
            <input
              className="group-editor-input"
              list="source-group-options"
              value={groupEditor.value}
              placeholder="例如：优质源, 备用"
              onChange={(e) => setGroupEditor({ ...groupEditor, value: e.target.value })}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !savingGroup) handleSaveGroup();
              }}
              autoFocus
            />
            <datalist id="source-group-options">
              {groupNames.map((name) => (
                <option key={name} value={name} />
              ))}
            </datalist>
            <div className="modal-actions group-editor-actions">
              <button
                className="btn secondary small"
                onClick={() => setGroupEditor(null)}
                disabled={savingGroup}
              >
                取消
              </button>
              <button
                className="btn primary small"
                onClick={handleSaveGroup}
                disabled={savingGroup}
              >
                {savingGroup ? "保存中…" : "保存"}
              </button>
            </div>
          </div>
        </div>
      )}

      {confirmBatchDelete && (
        <ConfirmModal
          title="删除选中书源"
          message={`确定删除选中的 ${selected.size} 个书源吗？`}
          onConfirm={handleBatchDelete}
          onCancel={() => setConfirmBatchDelete(false)}
        />
      )}

      {confirmDeleteDead && (
        <ConfirmModal
          title="清理失效书源"
          message={`确定删除当前测出的 ${deadCount} 个失效书源吗？此操作不可恢复。`}
          onConfirm={handleDeleteDead}
          onCancel={() => setConfirmDeleteDead(false)}
        />
      )}

      {confirmClear && (
        <ConfirmModal
          title="清空书源"
          message="确定清空所有书源吗？此操作不可恢复。"
          onConfirm={handleClearAll}
          onCancel={() => setConfirmClear(false)}
        />
      )}

      {showWarehouseModal && (
        <WarehouseSyncModal
          onClose={() => setShowWarehouseModal(false)}
          onSavedSources={() => { void load(); }}
        />
      )}
    </div>
  );
}
