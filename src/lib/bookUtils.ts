import type { BookChapter } from "../api/types";

/**
 * 从 HashRouter 路由 pathname 中单次解码 bookUrl 参数，避免 useParams 二次解码破坏 `%25`/`%2F` 或中文百分号编码。
 */
export const decodeRouteBookUrl = (
  pathname: string | undefined,
  prefix: string,
  paramFallback?: string
): string => {
  const normalizedPrefix = prefix.endsWith("/") ? prefix : `${prefix}/`;
  if (typeof pathname === "string" && pathname.startsWith(normalizedPrefix)) {
    const rawSegment = pathname.slice(normalizedPrefix.length).replace(/\/+$/, "");
    try {
      return decodeURIComponent(rawSegment);
    } catch {
      return rawSegment;
    }
  }
  const fallback = paramFallback ?? "";
  try {
    return decodeURIComponent(fallback);
  } catch {
    return fallback;
  }
};

export const isReadableChapter = (chapter: Pick<BookChapter, "isVolume">): boolean =>
  !chapter.isVolume;

export const findFirstReadableChapter = (chapters: BookChapter[]): BookChapter | undefined =>
  chapters.find(isReadableChapter);

/**
 * 按目标章索引解析实际可读正文章节：若目标本身是卷名，优先向后顺延到首章正文，其次向前或回退全书首章。
 */
export const resolveReadableChapter = (
  chapters: BookChapter[],
  targetIndex: number
): BookChapter | undefined => {
  const pos = chapters.findIndex((c) => c.index === targetIndex);
  if (pos >= 0) {
    if (!chapters[pos].isVolume) return chapters[pos];
    for (let i = pos + 1; i < chapters.length; i++) {
      if (!chapters[i].isVolume) return chapters[i];
    }
    for (let i = pos - 1; i >= 0; i--) {
      if (!chapters[i].isVolume) return chapters[i];
    }
  }
  return findFirstReadableChapter(chapters);
};

export const findAdjacentReadableChapter = (
  chapters: BookChapter[],
  currentIndex: number,
  direction: -1 | 1
): BookChapter | undefined => {
  const pos = chapters.findIndex((c) => c.index === currentIndex);
  if (pos < 0) return undefined;
  for (let i = pos + direction; i >= 0 && i < chapters.length; i += direction) {
    if (!chapters[i].isVolume) return chapters[i];
  }
  return undefined;
};
