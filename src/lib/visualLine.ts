/**
 * 视觉行计算模块（照抄 master 分支 stealth-mode.js 的 buildVisualLines / fitLine / findLineByOffset）
 * 先把按行拆开的段落无分隔符直接拼接成连续文本（章节标题作为第一个段落接在正文前），
 * 再根据文本元素实际可用像素宽度、字体、字号，通过隐藏 DOM 标尺与二分逼近切分出刚好填满一行的视觉行
 */

export interface ParagraphMeta {
  text: string;
  offset: number;
}

export interface VisualLine {
  text: string;
  offset: number;
}

export interface VisualLineConfig {
  fontFamily?: string;
  fontSize?: number;
  letterSpacing?: string;
}

// 800 宽默认隐蔽条：去掉左右 12px 内边距与正文右侧 60px 留白
const FALLBACK_MAX_WIDTH = 716;

/**
 * 把章节正文按行拆成段落元数据（非空行，offset 为正文内的绝对偏移）。
 * 对应 master 解析器 getChapterContent 从标题行开始切片的行为：章节标题作为第一个段落（offset 0）
 * 接在正文之前，隐蔽条开头先显示章节名再直接接正文；正文自带缩进时用它作为间隔，否则补两个
 * 全角空格，避免章节名与正文粘连。正文首行本身就是标题时不重复添加。
 * 段落文本保留原始行内容（不 trim），与 master 一致：中文段落开头的全角缩进会成为拼接后的句间空隙。
 */
export function buildParagraphs(text: string, chapterTitle = ""): ParagraphMeta[] {
  const paragraphs: ParagraphMeta[] = [];
  let offset = 0;
  for (const raw of (text ?? "").split("\n")) {
    if (raw.trim()) {
      paragraphs.push({ text: raw, offset });
    }
    offset += raw.length + 1;
  }
  const title = chapterTitle.trim();
  if (title && paragraphs[0]?.text.trim() !== title) {
    // 标题作为第一个段落；正文没有自带缩进时补两个全角空格，避免章节名与正文粘在一起
    const needsGap = !paragraphs[0] || !/^\s/.test(paragraphs[0].text);
    paragraphs.unshift({ text: title, offset: 0 });
    if (needsGap) {
      paragraphs.splice(1, 0, { text: "\u3000\u3000", offset: 0 });
    }
  }
  return paragraphs;
}

/**
 * 二分查找当前最大能塞入 maxWidth 的子字符串
 */
export function fitLine(text: string, ruler: HTMLElement, maxWidth: number): { text: string; end: number } {
  if (text.length === 0) return { text: "", end: 0 };

  ruler.textContent = text;
  if (ruler.getBoundingClientRect().width <= maxWidth) {
    return { text, end: text.length };
  }

  let lo = 1;
  let hi = text.length;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    ruler.textContent = text.slice(0, mid);
    if (ruler.getBoundingClientRect().width <= maxWidth) {
      lo = mid;
    } else {
      hi = mid - 1;
    }
  }

  return { text: text.slice(0, lo), end: lo };
}

/**
 * 按文本元素实际宽度构建视觉行
 */
export function buildVisualLines(
  text: string,
  paragraphs: ParagraphMeta[],
  textEl: HTMLElement | null,
  config: VisualLineConfig = {}
): VisualLine[] {
  if (!text || !paragraphs || paragraphs.length === 0) return [];

  // 防御环境：若无 document 或 body，退回段落行
  if (
    typeof document === "undefined" ||
    typeof document.createElement !== "function" ||
    !document.body
  ) {
    return paragraphs.map((p) => ({ text: p.text, offset: p.offset }));
  }

  const ruler = document.createElement("span");
  ruler.style.position = "fixed";
  ruler.style.visibility = "hidden";
  ruler.style.whiteSpace = "nowrap";
  ruler.style.fontFamily = config.fontFamily || "system-ui, sans-serif";
  ruler.style.fontSize = `${config.fontSize || 13}px`;
  ruler.style.letterSpacing = config.letterSpacing || "0.5px";
  document.body.appendChild(ruler);

  // 检测环境是否具备实际排版引擎（在无真实渲染的 Node/jsdom 测试桩中，width 为 0）
  ruler.textContent = "排版标尺测试文本";
  const testWidth = ruler.getBoundingClientRect().width;
  if (testWidth <= 0) {
    document.body.removeChild(ruler);
    return paragraphs.map((p) => ({ text: p.text, offset: p.offset }));
  }

  let maxWidth = FALLBACK_MAX_WIDTH;
  if (textEl) {
    const cs = getComputedStyle(textEl);
    const pr = parseFloat(cs.paddingRight) || 0;
    maxWidth = Math.max(0, textEl.clientWidth - pr);
  }

  // 对应 master 的 mergeParagraphs：所有段落无分隔符直接拼接成连续文本；
  // sourceOffsets 记录拼接文本每个字符对应的正文偏移，标题字符映射到 0（章节开头）。
  const flowParts: string[] = [];
  const sourceOffsets: number[] = [];
  for (const para of paragraphs) {
    if (!para.text) continue;
    flowParts.push(para.text);
    for (let i = 0; i < para.text.length; i++) {
      sourceOffsets.push(para.offset + i);
    }
  }

  const lines: VisualLine[] = [];
  let remaining = flowParts.join("");
  let flowOffset = 0;
  while (remaining.length > 0) {
    const line = fitLine(remaining, ruler, maxWidth);
    if (line.text.length === 0) {
      break;
    }
    lines.push({ text: line.text, offset: sourceOffsets[flowOffset] ?? 0 });
    flowOffset += line.end;
    remaining = remaining.slice(line.end);
  }

  document.body.removeChild(ruler);
  return lines;
}

/**
 * 在视觉行列表中查找最贴近指定字符偏移量的行索引
 */
export function findLineByOffset(lines: VisualLine[], targetOffset: number): number {
  if (!lines || lines.length === 0) return 0;
  if (targetOffset <= 0) return 0;

  let best = 0;
  let bestDist = Infinity;
  for (let i = 0; i < lines.length; i++) {
    const dist = Math.abs(lines[i].offset - targetOffset);
    if (dist < bestDist) {
      bestDist = dist;
      best = i;
    }
  }
  return best;
}
