import { storage } from "./storage";

export type PurifyRule = {
  id: string;
  pattern: string;
  replacement: string;
  isRegex: boolean;
  enabled: boolean;
};

export const DEFAULT_PURIFY_RULES: PurifyRule[] = [
  {
    id: "builtin-urls",
    pattern: "https?:\\/\\/[a-zA-Z0-9_.-]+(?:\\/[a-zA-Z0-9_./?%&=-]*)?",
    replacement: "",
    isRegex: true,
    enabled: true,
  },
  {
    id: "builtin-sites-watermark",
    pattern: "(?:笔趣阁|顶点小说|飘天文学|八零小说|万相书城|小说网|新笔趣阁).*?(?:\\.(?:com|net|org|cn|cc|me|top|la|info)|最新网址|永久地址|免费阅读|无弹窗)[^\\n]*",
    replacement: "",
    isRegex: true,
    enabled: true,
  },
  {
    id: "builtin-chapter-ends",
    pattern: "(?:\\(|（)?(?:本章完|本章未完|未完待续|请点击下一页继续阅读|首发于|手机用户请浏览)(?:\\)|）)?[^\\n]*",
    replacement: "",
    isRegex: true,
    enabled: true,
  },
  {
    id: "builtin-ticket-begging",
    pattern: "(?:求推荐票|求月票|求打赏|求收藏|求订阅|投推荐票|投月票|感谢各位书友)[^\\n]*",
    replacement: "",
    isRegex: true,
    enabled: true,
  },
  {
    id: "builtin-wechat-notice",
    pattern: "(?:关注微信公众号|微信搜索公众号|关注公众号)[^\\n]*",
    replacement: "",
    isRegex: true,
    enabled: true,
  },
];

const PURIFY_SETTINGS_KEY = "moyu:purifySettings";

export type PurifySettings = {
  enabled: boolean;
  rules: PurifyRule[];
};

export const loadPurifySettings = (): PurifySettings => {
  const saved = storage.get<Partial<PurifySettings>>(PURIFY_SETTINGS_KEY, {});
  const enabled = saved.enabled ?? true;
  const customRules = Array.isArray(saved.rules) ? saved.rules : [];
  return {
    enabled,
    rules: customRules,
  };
};

export const savePurifySettings = (settings: PurifySettings): void => {
  storage.set(PURIFY_SETTINGS_KEY, settings);
};

export const purifyText = (
  text: string,
  settings?: PurifySettings
): string => {
  if (!text) return "";
  const currentSettings = settings ?? loadPurifySettings();
  if (!currentSettings.enabled) return text;

  let result = text;

  // 1. 内置通用去广告规则
  for (const rule of DEFAULT_PURIFY_RULES) {
    if (!rule.enabled) continue;
    try {
      const reg = new RegExp(rule.pattern, "gi");
      result = result.replace(reg, rule.replacement);
    } catch {
      /* ignore invalid regex */
    }
  }

  // 2. 用户自定义规则
  for (const rule of currentSettings.rules) {
    if (!rule.enabled || !rule.pattern) continue;
    try {
      if (rule.isRegex) {
        const reg = new RegExp(rule.pattern, "g");
        result = result.replace(reg, rule.replacement);
      } else {
        result = result.split(rule.pattern).join(rule.replacement);
      }
    } catch {
      /* ignore invalid regex */
    }
  }

  // 3. 规范化空白行与首尾空白：连续 3 个以上换行压缩为 2 个换行
  result = result
    .replace(/[ \t\r]+\n/g, "\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();

  return result;
};
