import { useEffect, useRef, useState } from "react";
import {
  clearWarehouseBlacklist,
  fetchWarehouseCollections,
  getWarehouseBlacklistCount,
  startWarehouseSyncStream,
  type WarehouseSyncControl,
} from "../api/client";
import type {
  WarehouseCollectionItem,
  WarehouseLogItem,
  WarehouseSyncProgress,
} from "../api/types";

type Props = {
  onClose: () => void;
  onSavedSources: () => void;
};

export default function WarehouseSyncModal({ onClose, onSavedSources }: Props) {
  const [mode, setMode] = useState<"single" | "collection" | "customUrl">("single");
  const [collections, setCollections] = useState<WarehouseCollectionItem[]>([]);
  const [loadingCollections, setLoadingCollections] = useState(false);
  const [collectionError, setCollectionError] = useState("");
  const [selectedCollectionUrl, setSelectedCollectionUrl] = useState("");
  const [customUrl, setCustomUrl] = useState("");

  const [keyword, setKeyword] = useState("诡秘之主");
  const [targetCount, setTargetCount] = useState(10);
  const [maxScan, setMaxScan] = useState(60);
  const [timeoutSecs, setTimeoutSecs] = useState(90);
  const [verifyToc, setVerifyToc] = useState(true);
  const [useBlacklist, setUseBlacklist] = useState(true);
  const [blacklistCount, setBlacklistCount] = useState(0);

  const [running, setRunning] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [stopTimedOut, setStopTimedOut] = useState(false);
  const [progress, setProgress] = useState<WarehouseSyncProgress | null>(null);
  const [logs, setLogs] = useState<WarehouseLogItem[]>([]);
  const [error, setError] = useState("");

  const closeStreamRef = useRef<WarehouseSyncControl | null>(null);
  const stopFallbackTimerRef = useRef<number | null>(null);

  const clearStopFallbackTimer = () => {
    if (stopFallbackTimerRef.current !== null && typeof window !== "undefined") {
      window.clearTimeout(stopFallbackTimerRef.current);
      stopFallbackTimerRef.current = null;
    }
  };

  const refreshBlacklistCount = () => {
    getWarehouseBlacklistCount()
      .then((count) => setBlacklistCount(count))
      .catch(() => {});
  };

  useEffect(() => {
    refreshBlacklistCount();
    return () => {
      clearStopFallbackTimer();
      closeStreamRef.current?.();
      closeStreamRef.current = null;
    };
  }, []);

  const loadCollections = async () => {
    setLoadingCollections(true);
    setCollectionError("");
    try {
      const list = await fetchWarehouseCollections();
      setCollections(list);
      if (list.length > 0 && !selectedCollectionUrl) {
        setSelectedCollectionUrl(list[0].jsonUrl);
      }
    } catch (e) {
      setCollectionError(e instanceof Error ? e.message : "加载合集列表失败");
    } finally {
      setLoadingCollections(false);
    }
  };

  useEffect(() => {
    if (mode === "collection" && collections.length === 0 && !loadingCollections) {
      void loadCollections();
    }
  }, [mode]);

  const handleClearBlacklist = async () => {
    try {
      await clearWarehouseBlacklist();
      setBlacklistCount(0);
    } catch (e) {
      setError(e instanceof Error ? e.message : "清空黑名单失败");
    }
  };

  const handleStart = () => {
    const sourceUrl =
      mode === "collection"
        ? selectedCollectionUrl
        : mode === "customUrl"
        ? customUrl.trim()
        : undefined;
    if (mode !== "single" && !sourceUrl) {
      setError("请选择或输入有效的书源 JSON 链接");
      return;
    }

    clearStopFallbackTimer();
    closeStreamRef.current?.();
    const requestId = crypto.randomUUID();
    setError("");
    setLogs([]);
    setProgress(null);
    setStopping(false);
    setStopTimedOut(false);
    setRunning(true);

    closeStreamRef.current = startWarehouseSyncStream(
      {
        requestId,
        mode,
        sourceUrl,
        keyword: keyword.trim() || "诡秘之主",
        targetCount,
        maxScan,
        timeoutSecs,
        verifyToc,
        useBlacklist,
      },
      (p) => {
        setProgress(p);
        if (p.latestItem) {
          setLogs((prev) => [p.latestItem!, ...prev].slice(0, 120));
        }
      },
      (summary) => {
        clearStopFallbackTimer();
        closeStreamRef.current = null;
        setRunning(false);
        setStopping(false);
        setProgress(summary);
        if (summary.error) setError(summary.error);
        refreshBlacklistCount();
        if (summary.saved > 0) {
          onSavedSources();
        }
      },
      (msg) => {
        clearStopFallbackTimer();
        closeStreamRef.current = null;
        setRunning(false);
        setStopping(false);
        setError(msg);
      }
    );
  };

  const handleStop = () => {
    if (!running || stopping) return;
    const ctrl = closeStreamRef.current;
    if (!ctrl?.cancelGracefully) {
      ctrl?.();
      closeStreamRef.current = null;
      setRunning(false);
      setStopping(false);
      return;
    }

    const waitingForEnd = ctrl.cancelGracefully(() => {
      closeStreamRef.current = null;
      setRunning(false);
      setStopping(false);
    });
    if (!waitingForEnd) return;

    setStopping(true);
    setStopTimedOut(false);
    // 已提交给后端时等待 warehouse:end 返回终态摘要；超时仅关闭前端等待，不把旧阶段当作最终结果。
    if (typeof window !== "undefined") {
      clearStopFallbackTimer();
      stopFallbackTimerRef.current = window.setTimeout(() => {
        closeStreamRef.current?.();
        closeStreamRef.current = null;
        setRunning(false);
        setStopping(false);
        setStopTimedOut(true);
        setProgress((prev) =>
          prev
            ? {
                ...prev,
                stage: "cancelled",
              }
            : prev
        );
        refreshBlacklistCount();
        if ((progress?.saved ?? 0) > 0) {
          onSavedSources();
        }
      }, 2500);
    }
  };

  const handleClose = () => {
    clearStopFallbackTimer();
    if (running) {
      closeStreamRef.current?.();
      closeStreamRef.current = null;
      setRunning(false);
      setStopping(false);
      refreshBlacklistCount();
      if ((progress?.saved ?? 0) > 0) {
        onSavedSources();
      }
    }
    onClose();
  };

  return (
    <div className="modal-overlay" onClick={handleClose}>
      <div className="modal-card warehouse-modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <div>
            <h3 className="modal-title">🌐 源仓库自动淘源与校验</h3>
            <p className="modal-subtitle">
              仅在临时隔离内存中校验，通过{verifyToc ? "搜书命中 + 目录可解析" : "搜书命中"}后才写入本地书源库
            </p>
          </div>
          <button type="button" className="btn secondary small" onClick={handleClose}>
            关闭
          </button>
        </div>

        <div className="warehouse-tabs">
          <button
            type="button"
            className={`tab-btn ${mode === "single" ? "active" : ""}`}
            onClick={() => setMode("single")}
            disabled={running}
          >
            仓库最新单源
          </button>
          <button
            type="button"
            className={`tab-btn ${mode === "collection" ? "active" : ""}`}
            onClick={() => setMode("collection")}
            disabled={running}
          >
            仓库合集筛选
          </button>
          <button
            type="button"
            className={`tab-btn ${mode === "customUrl" ? "active" : ""}`}
            onClick={() => setMode("customUrl")}
            disabled={running}
          >
            自定义合集 URL
          </button>
        </div>

        {mode === "collection" && (
          <div className="warehouse-source-row">
            <select
              className="explore-source-select"
              value={selectedCollectionUrl}
              onChange={(e) => setSelectedCollectionUrl(e.target.value)}
              disabled={running || loadingCollections}
            >
              {collections.length === 0 ? (
                <option value="">{loadingCollections ? "正在读取仓库合集…" : "暂无合集"}</option>
              ) : (
                collections.map((c) => (
                  <option key={c.id} value={c.jsonUrl}>
                    {c.title} ({c.timeLabel})
                  </option>
                ))
              )}
            </select>
            <button
              type="button"
              className="btn secondary small"
              onClick={loadCollections}
              disabled={running || loadingCollections}
            >
              刷新
            </button>
          </div>
        )}
        {collectionError && <p className="warehouse-error">{collectionError}</p>}

        {mode === "customUrl" && (
          <div className="warehouse-source-row">
            <input
              type="text"
              className="url-input"
              value={customUrl}
              onChange={(e) => setCustomUrl(e.target.value)}
              placeholder="输入任意 Legado 书源 JSON / 合集链接…"
              disabled={running}
            />
          </div>
        )}

        <div className="warehouse-config-grid">
          <label className="warehouse-field">
            <span>目标入库上限</span>
            <select value={targetCount} onChange={(e) => setTargetCount(Number(e.target.value))} disabled={running}>
              <option value={5}>5 条（达标即停）</option>
              <option value={10}>10 条（默认）</option>
              <option value={20}>20 条</option>
              <option value={30}>30 条（封顶）</option>
            </select>
          </label>

          <label className="warehouse-field">
            <span>最大扫描候选</span>
            <select value={maxScan} onChange={(e) => setMaxScan(Number(e.target.value))} disabled={running}>
              <option value={30}>30 条</option>
              <option value={60}>60 条（默认）</option>
              <option value={90}>90 条</option>
              <option value={120}>120 条（封顶）</option>
            </select>
          </label>

          <label className="warehouse-field">
            <span>总时长上限</span>
            <select value={timeoutSecs} onChange={(e) => setTimeoutSecs(Number(e.target.value))} disabled={running}>
              <option value={45}>45 秒</option>
              <option value={90}>90 秒（默认）</option>
              <option value={120}>120 秒</option>
              <option value={180}>180 秒</option>
            </select>
          </label>

          <label className="warehouse-field">
            <span>校验测试书名</span>
            <input
              type="text"
              value={keyword}
              onChange={(e) => setKeyword(e.target.value)}
              disabled={running}
              placeholder="诡秘之主"
            />
          </label>
        </div>

        <div className="warehouse-toggles">
          <label className="warehouse-checkbox">
            <input
              type="checkbox"
              checked={verifyToc}
              onChange={(e) => setVerifyToc(e.target.checked)}
              disabled={running}
            />
            <span>严格模式：搜书命中 + 目录可解析（默认，更可靠）</span>
          </label>
          <div className="warehouse-blacklist-row">
            <label className="warehouse-checkbox">
              <input
                type="checkbox"
                checked={useBlacklist}
                onChange={(e) => setUseBlacklist(e.target.checked)}
                disabled={running}
              />
              <span>24h 失败黑名单跳过（已缓存 {blacklistCount} 条）</span>
            </label>
            {blacklistCount > 0 && !running && (
              <button type="button" className="btn secondary small" onClick={handleClearBlacklist}>
                清空黑名单
              </button>
            )}
          </div>
        </div>

        {progress && (
          <div className="warehouse-progress-bar">
            <span>
              {!running
                ? stopTimedOut
                  ? "已停止（等待超时，未收到后端最终汇总）"
                  : progress.stage === "cancelled"
                  ? "已手动停止"
                  : progress.stage === "fetching_list"
                  ? "已停止"
                  : "校验完成"
                : progress.stage === "fetching_list"
                ? "正在从仓库获取候选列表…"
                : "校验进行中"}
            </span>
            <span>
              已入库 <b>{progress.saved}/{progress.targetCount}</b> · 已测{" "}
              <b>{progress.scanned}/{progress.maxScan}</b> · 跳过 {progress.skipped} · 失败 {progress.failed}
            </span>
          </div>
        )}

        {error && <p className="warehouse-error">{error}</p>}

        {logs.length > 0 && (
          <div className="warehouse-logs">
            {logs.map((item, idx) => (
              <div key={`${item.url}-${idx}`} className={`warehouse-log-item status-${item.status}`}>
                <span className="warehouse-log-badge">
                  {item.status === "saved" ? "✅ 入库" : item.status === "skipped" ? "⏭️ 跳过" : "❌ 失败"}
                </span>
                <span className="warehouse-log-name" title={item.url}>
                  {item.name}
                </span>
                <span className="warehouse-log-detail">{item.detail}</span>
              </div>
            ))}
          </div>
        )}

        <div className="modal-actions">
          {running ? (
            <button type="button" className="btn danger small" onClick={handleStop} disabled={stopping}>
              {stopping ? "正在停止并等待最终汇总…" : `停止并保留已入库 (${progress?.saved ?? 0})`}
            </button>
          ) : (
            <button type="button" className="btn primary small" onClick={handleStart}>
              开始淘源与校验
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
