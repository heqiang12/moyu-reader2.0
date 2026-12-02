import { getBookContent } from "../api/client";
import type { BookChapter } from "../api/types";
import { purifyText } from "./purify";

export type CacheProgress = {
  current: number;
  total: number;
  active: boolean;
  bookUrl: string;
};

export const runBatchCache = async (params: {
  bookUrl: string;
  bookSourceUrl: string;
  chapters: BookChapter[];
  onProgress?: (progress: CacheProgress) => void;
  shouldCancel?: () => boolean;
}): Promise<{ success: number; failed: number }> => {
  const { bookUrl, bookSourceUrl, chapters, onProgress, shouldCancel } = params;
  let success = 0;
  let failed = 0;

  for (let i = 0; i < chapters.length; i++) {
    if (shouldCancel?.()) break;
    const ch = chapters[i];
    if (ch.isVolume) continue;

    onProgress?.({
      current: i + 1,
      total: chapters.length,
      active: true,
      bookUrl,
    });

    try {
      await getBookContent({
        bookUrl,
        chapterUrl: ch.url,
        index: ch.index,
        bookSourceUrl,
      });
      success++;
    } catch {
      failed++;
    }
  }

  onProgress?.({
    current: chapters.length,
    total: chapters.length,
    active: false,
    bookUrl,
  });

  return { success, failed };
};

export const exportBookToTxt = async (params: {
  bookName: string;
  author: string;
  originName?: string;
  bookUrl: string;
  bookSourceUrl: string;
  chapters: BookChapter[];
  onProgress?: (current: number, total: number) => void;
  shouldCancel?: () => boolean;
  allowPartial?: boolean;
}): Promise<{ content: string; success: number; failed: number; downloaded: boolean }> => {
  const { bookName, author, originName, bookUrl, bookSourceUrl, chapters, onProgress, shouldCancel, allowPartial } =
    params;
  const lines: string[] = [
    `《${bookName}》`,
    `作者：${author || "佚名"}`,
    `书源：${originName || "网络书源"}`,
    `导出时间：${new Date().toLocaleString()}`,
    "\n======================================================\n",
  ];
  let success = 0;
  let failed = 0;
  let cancelled = false;

  for (let i = 0; i < chapters.length; i++) {
    if (shouldCancel?.()) {
      cancelled = true;
      break;
    }
    const ch = chapters[i];
    onProgress?.(i + 1, chapters.length);
    lines.push(`\n\n### ${ch.title}\n\n`);

    if (ch.isVolume) continue;

    try {
      const content = await getBookContent({
        bookUrl,
        chapterUrl: ch.url,
        index: ch.index,
        bookSourceUrl,
      });
      lines.push(purifyText(content));
      success++;
    } catch {
      lines.push("（正文未缓存或拉取失败）");
      failed++;
    }
  }

  const fullContent = lines.join("\n");
  let downloaded = false;
  const cancelledAtEnd = cancelled || Boolean(shouldCancel?.());
  const canDownload = !cancelledAtEnd && success > 0 && (failed === 0 || Boolean(allowPartial));
  if (canDownload && typeof document !== "undefined" && typeof URL?.createObjectURL === "function") {
    const blob = new Blob([fullContent], { type: "text/plain;charset=utf-8" });
    const downloadUrl = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = downloadUrl;
    a.download = `${bookName} - ${author || "佚名"}.txt`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(downloadUrl);
    downloaded = true;
  }

  return { content: fullContent, success, failed, downloaded };
};
