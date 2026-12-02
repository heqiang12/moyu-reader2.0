import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import {
  getBookContent,
  getBookInfo,
  getChapterList,
  getShortcuts,
  listenForPage,
  saveBookProgress,
} from "../api/client";
import type { Book, BookChapter, ReadingCursor, ShortcutConfig } from "../api/types";
import { findAdjacentReadableChapter, resolveReadableChapter } from "../lib/bookUtils";
import { purifyText } from "../lib/purify";
import {
  KEYS,
  loadLastReading,
  loadProgress,
  saveLastReading,
  storage,
  type StealthPreloadData,
  type StealthSize,
} from "../lib/storage";
import {
  buildParagraphs,
  buildVisualLines,
  findLineByOffset,
  type VisualLine,
} from "../lib/visualLine";
import { offsetFromProgress, progressFromOffset } from "../lib/segment";
import { acceleratorFromKey } from "../lib/shortcuts";
import {
  loadStealthSettings,
  saveStealthSettings,
  MAX_STEALTH_ALPHA as MAX_ALPHA,
  MIN_STEALTH_ALPHA as MIN_ALPHA,
} from "../lib/stealth";

const ALPHA_STEP = 0.1;

// 与 master 隐蔽条一致的字体配置；测量标尺与正文必须同字体，断行才准确
const STEALTH_FONT_SIZE = 13;
const STEALTH_FONT_FAMILY = "system-ui, sans-serif";

export default function StealthPage() {
  const initialSettings = loadStealthSettings();
  const [cursor, setCursor] = useState<ReadingCursor | null>(null);
  const [book, setBook] = useState<Book | null>(null);
  const [chapters, setChapters] = useState<BookChapter[]>([]);
  const [content, setContent] = useState("");
  const [visualLines, setVisualLines] = useState<VisualLine[]>([]);
  const [lineOffset, setLineOffset] = useState(0);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");

  const [alpha, setAlpha] = useState(initialSettings.alpha);
  const [autoDim] = useState<boolean>(initialSettings.autoDim);
  const [isDimmed, setIsDimmed] = useState(false);

  const containerRef = useRef<HTMLDivElement | null>(null);
  const textElRef = useRef<HTMLDivElement | null>(null);
  const cursorRef = useRef(cursor);
  const bookRef = useRef(book);
  const chaptersRef = useRef(chapters);
  const contentRef = useRef(content);
  const visualLinesRef = useRef(visualLines);
  const lineOffsetRef = useRef(lineOffset);
  const loadRequestRef = useRef(0);
  const canNavigateRef = useRef(false);
  const dimTimerRef = useRef<number | null>(null);
  const shortcutsRef = useRef<ShortcutConfig | null>(null);

  // 拖动与按键交互 ref
  const pressTimerRef = useRef<number | null>(null);
  const pressTimeRef = useRef(0);
  const isDraggingRef = useRef(false);
  const lastLeftClickRef = useRef(0);
  const lastRightClickRef = useRef(0);
  const lastKeyActionRef = useRef(0);

  cursorRef.current = cursor;
  bookRef.current = book;
  chaptersRef.current = chapters;
  contentRef.current = content;
  visualLinesRef.current = visualLines;
  lineOffsetRef.current = lineOffset;

  // 1. 窗口根节点透明与类名标记
  useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.classList.add("stealth-window");
      document.body?.classList.add("app-stealth");
    }
    return () => {
      if (typeof document !== "undefined") {
        document.documentElement.classList.remove("stealth-window");
        document.body?.classList.remove("app-stealth");
      }
    };
  }, []);

  // 2. 窗口尺寸恢复与记忆（默认 800 x 32 窄条）
  useEffect(() => {
    const savedSize = storage.get<StealthSize>(KEYS.stealthSize, { width: 800, height: 32 });
    invoke("set_stealth_bounds", { width: savedSize.width, height: savedSize.height }).catch(() => {});

    let timer: number | null = null;
    const handleWindowResize = () => {
      if (timer) window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        if (typeof window !== "undefined" && window.innerWidth >= 200 && window.innerHeight >= 28) {
          storage.set(KEYS.stealthSize, { width: window.innerWidth, height: window.innerHeight });
          rebuildLines();
        }
      }, 300);
    };
    if (typeof window !== "undefined" && typeof window.addEventListener === "function") {
      window.addEventListener("resize", handleWindowResize);
    }
    return () => {
      if (timer) window.clearTimeout(timer);
      if (typeof window !== "undefined" && typeof window.removeEventListener === "function") {
        window.removeEventListener("resize", handleWindowResize);
      }
    };
  }, []);

  const hideStealth = () => {
    invoke("hide_stealth_window").catch(() => {});
  };

  const persist = (nextCursor: ReadingCursor) => {
    cursorRef.current = nextCursor;
    setCursor(nextCursor);
    saveLastReading(nextCursor);
    emit("stealth-cursor", nextCursor).catch(() => {});
  };

  // 照抄 master：章节标题作为第一个段落接在正文前，所有段落无分隔符拼接后按隐蔽条实际宽度断行
  const layoutLines = (cleanText: string, chapterTitle: string) =>
    buildVisualLines(cleanText, buildParagraphs(cleanText, chapterTitle), textElRef.current, {
      fontSize: STEALTH_FONT_SIZE,
      fontFamily: STEALTH_FONT_FAMILY,
    });

  // 根据当前文本内容构建视觉行
  const rebuildLines = (position: "start" | "last" | "current" = "current") => {
    const txt = contentRef.current;
    if (!txt) {
      setVisualLines([]);
      setLineOffset(0);
      return;
    }
    const current = cursorRef.current;
    const chapterTitle = current
      ? chaptersRef.current.find((c) => c.index === current.chapterIndex)?.title
      : "";
    const lines = layoutLines(txt, chapterTitle || "");
    setVisualLines(lines);

    if (position === "start") {
      setLineOffset(0);
    } else if (position === "last") {
      setLineOffset(Math.max(0, lines.length - 1));
    } else {
      const cur = cursorRef.current;
      const targetOffset = offsetFromProgress(cur?.progress || 0, txt.length);
      const idx = findLineByOffset(lines, targetOffset);
      setLineOffset(idx);
    }
  };

  const restoreNavigationIfReady = (request: number) => {
    if (request === loadRequestRef.current) {
      canNavigateRef.current = Boolean(
        cursorRef.current && bookRef.current && chaptersRef.current.some((c) => !c.isVolume)
      );
    }
  };

  const loadChapter = async (
    bookUrl: string,
    chapterIndex: number,
    origin: string,
    list: BookChapter[],
    progress: number,
    request = ++loadRequestRef.current,
    position: "start" | "last" | "current" = "current"
  ) => {
    if (request !== loadRequestRef.current) return false;
    canNavigateRef.current = false;
    const chapter = list.find((c) => c.index === chapterIndex);
    if (!chapter || chapter.isVolume) {
      setError(chapter?.isVolume ? "当前目录项为卷名，无正文" : "章节不存在");
      setLoading(false);
      restoreNavigationIfReady(request);
      return false;
    }
    setLoading(true);
    setError("");
    try {
      const text = await getBookContent({
        bookUrl,
        chapterUrl: chapter.url,
        index: chapter.index,
        bookSourceUrl: origin,
      });
      if (request !== loadRequestRef.current) return false;
      const cleanText = purifyText(text);
      contentRef.current = cleanText;
      setContent(cleanText);

      const lines = layoutLines(cleanText, chapter.title);
      setVisualLines(lines);

      let lineIdx = 0;
      if (position === "start") {
        lineIdx = 0;
      } else if (position === "last") {
        lineIdx = Math.max(0, lines.length - 1);
      } else {
        const targetOffset = offsetFromProgress(progress, cleanText.length);
        lineIdx = findLineByOffset(lines, targetOffset);
      }
      setLineOffset(lineIdx);
      canNavigateRef.current = true;
      saveBookProgress({ bookUrl, index: chapter.index, title: chapter.title }).catch(() => {});
      return true;
    } catch (e) {
      if (request === loadRequestRef.current) {
        setError(e instanceof Error ? e.message : "正文加载失败");
        restoreNavigationIfReady(request);
      }
      return false;
    } finally {
      if (request === loadRequestRef.current) setLoading(false);
    }
  };

  // 初始化与加载当前阅读
  useEffect(() => {
    let active = true;
    // 单键翻行/透明度热键不在 Rust 全局注册，需在隐蔽窗口前台时本地匹配
    const refreshShortcuts = () => {
      getShortcuts()
        .then((config) => {
          if (active && config) shortcutsRef.current = config;
        })
        .catch(() => {});
    };
    const init = async () => {
      const request = ++loadRequestRef.current;
      canNavigateRef.current = false;
      setError("");

      const saved = loadLastReading();
      if (!saved) {
        if (!active || request !== loadRequestRef.current) return;
        setCursor(null);
        setBook(null);
        setChapters([]);
        setContent("");
        setVisualLines([]);
        setLineOffset(0);
        setLoading(false);
        return;
      }

      // 优先检测秒开预加载正文，但进度始终按 loadProgress 规则解析最新持久状态，避免旧快照覆盖新进度
      const preload = storage.get<StealthPreloadData | null>(KEYS.stealthPreload, null);
      const preloadChapter = preload?.chapters?.find((c) => c.index === saved.chapterIndex && !c.isVolume);
      if (
        preload &&
        preloadChapter &&
        preload.bookUrl === saved.bookUrl &&
        preload.chapterIndex === saved.chapterIndex &&
        preload.content &&
        Date.now() - preload.timestamp < 3600000
      ) {
        if (!active || request !== loadRequestRef.current) return;
        const progress = loadProgress(saved.bookUrl, saved.chapterIndex, preload.book.durChapterIndex) ?? 0;
        const nextCursor = { ...saved, progress };
        cursorRef.current = nextCursor;
        bookRef.current = preload.book;
        chaptersRef.current = preload.chapters;
        setCursor(nextCursor);
        setBook(preload.book);
        setChapters(preload.chapters);

        const cleanText = purifyText(preload.content);
        contentRef.current = cleanText;
        setContent(cleanText);

        const lines = layoutLines(cleanText, preloadChapter.title);
        setVisualLines(lines);
        const targetOffset = offsetFromProgress(progress, cleanText.length);
        const lineIdx = findLineByOffset(lines, targetOffset);
        setLineOffset(lineIdx);
        canNavigateRef.current = true;
        setLoading(false);
        return;
      }

      try {
        const info = await getBookInfo(saved.bookUrl);
        if (!active || request !== loadRequestRef.current) return;
        const list = await getChapterList(saved.bookUrl, info.origin);
        if (!active || request !== loadRequestRef.current) return;
        const targetChapter = resolveReadableChapter(list, saved.chapterIndex);
        const targetIndex = targetChapter?.index ?? saved.chapterIndex;
        const progress =
          targetIndex === saved.chapterIndex
            ? loadProgress(saved.bookUrl, saved.chapterIndex, info.durChapterIndex) ?? 0
            : 0;
        const nextCursor = { ...saved, chapterIndex: targetIndex, progress };
        cursorRef.current = nextCursor;
        bookRef.current = info;
        chaptersRef.current = list;
        setCursor(nextCursor);
        setBook(info);
        setChapters(list);
        await loadChapter(saved.bookUrl, targetIndex, info.origin, list, progress, request, "current");
      } catch (e) {
        if (!active || request !== loadRequestRef.current) return;
        setError(e instanceof Error ? e.message : "加载失败");
        setLoading(false);
      }
    };

    const stop = listenForPage<void>("stealth:show", () => {
      // 设置页可能已修改透明度/快捷键，隐蔽窗复用同一 WebView，显示时重新读取
      setAlpha(loadStealthSettings().alpha);
      setIsDimmed(false);
      refreshShortcuts();
      init();
    });
    refreshShortcuts();
    init();

    return () => {
      active = false;
      loadRequestRef.current++;
      canNavigateRef.current = false;
      stop();
    };
  }, []);

  // 监听导航事件（快捷键）
  const goNextRef = useRef<() => Promise<void>>(async () => {});
  const goPrevRef = useRef<() => Promise<void>>(async () => {});

  const goNextChapter = async () => {
    const cur = cursorRef.current;
    const bk = bookRef.current;
    const list = chaptersRef.current;
    if (!cur || !bk || !canNavigateRef.current) return;
    const nextChapter = findAdjacentReadableChapter(list, cur.chapterIndex, 1);
    if (nextChapter) {
      const nextCursor = { bookUrl: cur.bookUrl, chapterIndex: nextChapter.index, progress: 0 };
      if (await loadChapter(cur.bookUrl, nextChapter.index, bk.origin, list, 0, ++loadRequestRef.current, "start")) {
        persist(nextCursor);
      }
    }
  };

  const goPrevChapter = async () => {
    const cur = cursorRef.current;
    const bk = bookRef.current;
    const list = chaptersRef.current;
    if (!cur || !bk || !canNavigateRef.current) return;
    const prevChapter = findAdjacentReadableChapter(list, cur.chapterIndex, -1);
    if (prevChapter) {
      const nextCursor = { bookUrl: cur.bookUrl, chapterIndex: prevChapter.index, progress: 0.9999 };
      if (await loadChapter(cur.bookUrl, prevChapter.index, bk.origin, list, 0.9999, ++loadRequestRef.current, "last")) {
        persist(nextCursor);
      }
    }
  };

  goNextRef.current = async () => {
    const cur = cursorRef.current;
    const txt = contentRef.current;
    const lines = visualLinesRef.current;
    const idx = lineOffsetRef.current;
    if (!cur || !canNavigateRef.current) return;

    if (idx + 1 < lines.length) {
      const nextIdx = idx + 1;
      setLineOffset(nextIdx);
      const progress = progressFromOffset(lines[nextIdx].offset, txt.length);
      persist({ ...cur, progress });
      return;
    }
    await goNextChapter();
  };

  goPrevRef.current = async () => {
    const cur = cursorRef.current;
    const txt = contentRef.current;
    const lines = visualLinesRef.current;
    const idx = lineOffsetRef.current;
    if (!cur || !canNavigateRef.current) return;

    if (idx > 0) {
      const nextIdx = idx - 1;
      setLineOffset(nextIdx);
      const progress = progressFromOffset(lines[nextIdx].offset, txt.length);
      persist({ ...cur, progress });
      return;
    }
    await goPrevChapter();
  };

  // 监听 Rust 全局翻行广播
  useEffect(() => {
    return listenForPage<string>("stealth:nav", (event) => {
      setIsDimmed(false);
      if (event.payload === "next") goNextRef.current();
      else if (event.payload === "prev") goPrevRef.current();
    });
  }, []);

  // 监听透明度调节广播
  useEffect(() => {
    return listenForPage<number>("stealth:opacity", (event) => {
      setIsDimmed(false);
      const delta = event.payload === 1 ? -ALPHA_STEP : ALPHA_STEP;
      setAlpha((prev) => Math.min(MAX_ALPHA, Math.max(MIN_ALPHA, prev + delta)));
    });
  }, []);

  // 主窗设置页修改透明度后，已存在的隐蔽窗立即同步
  useEffect(() => {
    const handleStorage = (event: StorageEvent) => {
      if (event.key !== KEYS.stealthSettings) return;
      setAlpha(loadStealthSettings().alpha);
    };
    window.addEventListener("storage", handleStorage);
    return () => window.removeEventListener("storage", handleStorage);
  }, []);

  useEffect(() => {
    saveStealthSettings({ alpha });
  }, [alpha]);

  // 键盘事件处理（防抖 120ms，支持 Esc/j/k/上下键与自定义单键热键）
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        hideStealth();
        return;
      }
      // 单键自定义热键只在隐蔽窗口有焦点时本地处理，不注册系统全局热键
      const config = shortcutsRef.current;
      if (config) {
        const accelerator = acceleratorFromKey(e);
        if (accelerator && !accelerator.includes("+")) {
          const pressed = accelerator.toLowerCase();
          const action =
            pressed === config.nextLine.trim().toLowerCase()
              ? "nextLine"
              : pressed === config.prevLine.trim().toLowerCase()
              ? "prevLine"
              : pressed === config.opacityUp.trim().toLowerCase()
              ? "opacityUp"
              : pressed === config.opacityDown.trim().toLowerCase()
              ? "opacityDown"
              : null;
          if (action) {
            e.preventDefault();
            e.stopPropagation();
            const now = Date.now();
            if (now - lastKeyActionRef.current < 120) return;
            lastKeyActionRef.current = now;
            if (action === "nextLine") {
              goNextRef.current();
            } else if (action === "prevLine") {
              goPrevRef.current();
            } else {
              setIsDimmed(false);
              const delta = action === "opacityUp" ? -ALPHA_STEP : ALPHA_STEP;
              setAlpha((prev) => Math.min(MAX_ALPHA, Math.max(MIN_ALPHA, prev + delta)));
            }
            return;
          }
        }
      }
      if (e.key === "ArrowDown" || e.key === "j" || e.key === "PageDown") {
        e.preventDefault();
        e.stopPropagation();
        const now = Date.now();
        if (now - lastKeyActionRef.current < 120) return;
        lastKeyActionRef.current = now;
        goNextRef.current();
        return;
      }
      if (e.key === "ArrowUp" || e.key === "k" || e.key === "PageUp") {
        e.preventDefault();
        e.stopPropagation();
        const now = Date.now();
        if (now - lastKeyActionRef.current < 120) return;
        lastKeyActionRef.current = now;
        goPrevRef.current();
        return;
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  // 滚轮翻视觉行（对标 master）
  const handleWheel = (e: React.WheelEvent) => {
    e.preventDefault();
    if (e.deltaY > 0) {
      goNextRef.current();
    } else {
      goPrevRef.current();
    }
  };

  // 左键：长按(≥300ms)拖动窗口，单击翻行，双击(<400ms)翻章
  const handleMouseDown = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    pressTimeRef.current = Date.now();
    isDraggingRef.current = false;
    if (pressTimerRef.current) clearTimeout(pressTimerRef.current);
    pressTimerRef.current = window.setTimeout(() => {
      isDraggingRef.current = true;
      invoke("start_stealth_dragging").catch(() => {});
    }, 300);
  };

  const handleMouseUp = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    if (pressTimerRef.current) {
      clearTimeout(pressTimerRef.current);
      pressTimerRef.current = null;
    }
    if (!isDraggingRef.current && Date.now() - pressTimeRef.current < 300) {
      const now = Date.now();
      if (now - lastLeftClickRef.current < 400) {
        // 双击左键：下一章
        goNextChapter();
        lastLeftClickRef.current = 0;
      } else {
        lastLeftClickRef.current = now;
        setTimeout(() => {
          if (lastLeftClickRef.current === now) {
            goNextRef.current();
          }
        }, 400);
      }
    }
    isDraggingRef.current = false;
  };

  // 右键：单击上一行，双击上一章
  const handleContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    const now = Date.now();
    if (now - lastRightClickRef.current < 400) {
      goPrevChapter();
      lastRightClickRef.current = 0;
    } else {
      lastRightClickRef.current = now;
      setTimeout(() => {
        if (lastRightClickRef.current === now) {
          goPrevRef.current();
        }
      }, 400);
    }
  };

  // 双击文本条退出隐蔽模式恢复正常阅读（对标 master）
  const handleDoubleClick = (e: React.MouseEvent) => {
    e.preventDefault();
    hideStealth();
  };

  const handleMouseEnter = () => {
    if (dimTimerRef.current) {
      clearTimeout(dimTimerRef.current);
      dimTimerRef.current = null;
    }
    setIsDimmed(false);
  };

  const handleMouseLeave = () => {
    if (autoDim) {
      if (dimTimerRef.current) clearTimeout(dimTimerRef.current);
      dimTimerRef.current = window.setTimeout(() => {
        setIsDimmed(true);
      }, 1000);
    }
  };

  const effectiveAlpha = isDimmed ? 0.08 : alpha;
  const textAlpha = isDimmed ? 0.12 : 1;
  const currentLineText = loading
    ? "正在加载内容..."
    : error
    ? `加载失败: ${error}`
    : visualLines[lineOffset]?.text || (cursor ? "本章无内容" : "未打开书籍");
  return (
    <div
      ref={containerRef}
      className="stealth-mode stealth-page"
      style={{
        background: `rgba(0, 0, 0, ${effectiveAlpha})`,
        color: "#e6e6e6",
        fontSize: `${STEALTH_FONT_SIZE}px`,
        fontFamily: STEALTH_FONT_FAMILY,
      }}
      onMouseDown={handleMouseDown}
      onMouseUp={handleMouseUp}
      onContextMenu={handleContextMenu}
      onWheel={handleWheel}
      onDoubleClick={handleDoubleClick}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
    >
      <div
        ref={textElRef}
        className="stealth-line current"
        style={{
          opacity: textAlpha,
        }}
      >
        {currentLineText}
      </div>

      {/* 隐蔽模式内置辅助指示器（用于无障碍展示与回归测试断言） */}
      <span className="stealth-opacity" style={{ display: "none" }}>
        透明 {Math.round((1 - alpha) * 100)}%
      </span>
    </div>
  );
}
