// localStorage 封装：阅读进度、外观设置。key 统一 moyu: 前缀
import type { Book, BookChapter, ReadingCursor, SearchBook } from "../api/types";

const PREFIX = "moyu:";

export const KEYS = {
  theme: `${PREFIX}theme`,
  fontSize: `${PREFIX}fontSize`,
  stealthSettings: `${PREFIX}stealthSettings`,
  stealthPreload: `${PREFIX}stealthPreload`,
  stealthSize: `${PREFIX}stealthSize`,
  lastReading: `${PREFIX}lastReading`,
  shelfSort: `${PREFIX}shelfSort`,
  shelfGroup: `${PREFIX}shelfGroup`,
  customGroups: `${PREFIX}customGroups`,
  searchState: `${PREFIX}searchState`,
  closeAction: `${PREFIX}closeAction`,
} as const;

/// 关闭主窗口时：每次询问 / 最小化到托盘 / 直接退出
export type CloseAction = "ask" | "tray" | "quit";

export const loadCloseAction = (): CloseAction => storage.get<CloseAction>(KEYS.closeAction, "ask");

export const saveCloseAction = (action: CloseAction): void => {
  storage.set(KEYS.closeAction, action);
};

export type StealthPreloadData = {
  bookUrl: string;
  book: Book;
  chapters: BookChapter[];
  content: string;
  chapterIndex: number;
  progress: number;
  timestamp: number;
};

export type StealthSize = {
  width: number;
  height: number;
};

export type ShelfSortMode = "recent" | "updated" | "name" | "chapters";

export type CustomGroup = {
  id: number;
  name: string;
};

export const DEFAULT_BOOK_GROUPS: CustomGroup[] = [
  { id: 1, name: "追更中" },
  { id: 2, name: "已完结" },
  { id: 3, name: "摸鱼精选" },
];

export const loadCustomGroups = (): CustomGroup[] => {
  return storage.get<CustomGroup[]>(KEYS.customGroups, DEFAULT_BOOK_GROUPS);
};

export const saveCustomGroups = (groups: CustomGroup[]): void => {
  storage.set(KEYS.customGroups, groups);
};

export const storage = {
  get<T>(key: string, fallback: T): T {
    try {
      const raw = localStorage.getItem(key);
      if (raw === null) return fallback;
      return JSON.parse(raw) as T;
    } catch {
      return fallback;
    }
  },
  set(key: string, value: unknown): void {
    try {
      localStorage.setItem(key, JSON.stringify(value));
    } catch {
      /* ignore */
    }
  },
  remove(key: string): void {
    try {
      localStorage.removeItem(key);
    } catch {
      /* ignore */
    }
  },
};

/** 章内进度持久化（旧版只存主进程内存导致重启丢失，新版必须落盘） */
export const progressKey = (bookUrl: string) => `${PREFIX}progress:${bookUrl}`;

export const loadProgress = (
  bookUrl: string,
  chapterIndex: number,
  legacyChapterIndex?: number
): number | null => {
  const saved = storage.get<number | Pick<ReadingCursor, "chapterIndex" | "progress"> | null>(progressKey(bookUrl), null);
  const progress = typeof saved === "number"
    ? (chapterIndex === legacyChapterIndex ? saved : null)
    : (saved?.chapterIndex === chapterIndex ? saved.progress : null);
  return typeof progress === "number" && Number.isFinite(progress)
    ? Math.min(1, Math.max(0, progress))
    : null;
};

export const saveProgress = (bookUrl: string, chapterIndex: number, progress: number): void => {
  storage.set(progressKey(bookUrl), { chapterIndex, progress });
};

export const saveLastReading = (cursor: ReadingCursor): void => {
  saveProgress(cursor.bookUrl, cursor.chapterIndex, cursor.progress);
  storage.set(KEYS.lastReading, cursor);
};

export const loadLastReading = (): ReadingCursor | null =>
  storage.get<ReadingCursor | null>(KEYS.lastReading, null);

export type SavedSearchState = {
  keyword: string;
  submittedKeyword: string;
  results: (SearchBook & { sources?: SearchBook[] })[];
  warning: string;
  finished: boolean;
  activeTab: "search" | "explore";
  selectedSourceUrl?: string;
  selectedKindUrl?: string;
  exploreBooks?: SearchBook[];
  explorePage?: number;
  exploreKinds?: Record<string, { title: string; url: string }[]>;
  exploreExpanded?: string[];
};

// 会话级存储：只保留到当前窗口关闭，重启应用后自动清空
const session = {
  get<T>(key: string, fallback: T): T {
    try {
      const raw = sessionStorage.getItem(key);
      if (raw === null) return fallback;
      return JSON.parse(raw) as T;
    } catch {
      return fallback;
    }
  },
  set(key: string, value: unknown): void {
    try {
      sessionStorage.setItem(key, JSON.stringify(value));
    } catch {
      /* ignore */
    }
  },
  remove(key: string): void {
    try {
      sessionStorage.removeItem(key);
    } catch {
      /* ignore */
    }
  },
};

/** 搜索结果只在当前窗口会话内保留：切页返回可恢复，重启应用后不残留 */
export const loadSearchState = (): SavedSearchState | null => {
  // 旧版本写在 localStorage 里会跨启动残留，这里顺手清掉
  storage.remove(KEYS.searchState);
  return session.get<SavedSearchState | null>(KEYS.searchState, null);
};

export const saveSearchState = (state: SavedSearchState): void => {
  session.set(KEYS.searchState, state);
};

export const clearSearchState = (): void => {
  session.remove(KEYS.searchState);
};
