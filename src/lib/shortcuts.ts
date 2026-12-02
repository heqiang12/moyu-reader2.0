// 全局快捷键：默认配置、按键录制与展示格式化
import type { ShortcutConfig } from "../api/types";

export type ShortcutActionKey = keyof ShortcutConfig;

// 必须与 src-tauri/src/types.rs 的 ShortcutConfig 默认值保持一致
export const DEFAULT_SHORTCUTS: ShortcutConfig = {
  boss: "Alt+Q",
  bossAlt: "Control+Alt+M",
  nextLine: "Control+Alt+Right",
  prevLine: "Control+Alt+Left",
  opacityUp: "Control+Alt+Up",
  opacityDown: "Control+Alt+Down",
};

export const SHORTCUT_ACTION_LABELS: Record<string, string> = {
  boss: "老板键",
  bossAlt: "老板键（备用）",
  nextLine: "下一行",
  prevLine: "上一行",
  opacityUp: "背景更透明",
  opacityDown: "背景更实",
  config: "配置",
};

export type KeyLike = {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
};

const MODIFIER_CODES = new Set([
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "ShiftLeft",
  "ShiftRight",
  "MetaLeft",
  "MetaRight",
]);

const NAMED_KEYS: Record<string, string> = {
  Backquote: "Backquote",
  Backslash: "Backslash",
  BracketLeft: "BracketLeft",
  BracketRight: "BracketRight",
  Comma: "Comma",
  Equal: "Equal",
  Minus: "Minus",
  Period: "Period",
  Quote: "Quote",
  Semicolon: "Semicolon",
  Slash: "Slash",
  Space: "Space",
  PageUp: "PageUp",
  PageDown: "PageDown",
  Home: "Home",
  End: "End",
  Insert: "Insert",
  Delete: "Delete",
  Enter: "Enter",
  Tab: "Tab",
  Backspace: "Backspace",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
};

const FUNCTION_KEY = /^F([1-9]|1[0-9]|2[0-4])$/;

const keyNameFromCode = (code: string): string | null => {
  if (NAMED_KEYS[code]) return NAMED_KEYS[code];
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return letter[1];
  const digit = /^Digit([0-9])$/.exec(code);
  if (digit) return digit[1];
  if (FUNCTION_KEY.test(code)) return code;
  return null;
};

/**
 * 把键盘事件转为 Tauri accelerator；不支持的按键返回 null。
 * 支持单键（如 Q、F8），也支持任意修饰键组合；
 * 使用 e.code 保证与键盘布局无关，并直接对应 global-hotkey 的物理键名。
 */
export const acceleratorFromKey = (e: KeyLike): string | null => {
  if (MODIFIER_CODES.has(e.code)) return null;
  if (e.code === "Escape") return null;
  const key = keyNameFromCode(e.code);
  if (!key) return null;
  const parts: string[] = [];
  if (e.ctrlKey) parts.push("Control");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (e.metaKey) parts.push("Super");
  parts.push(key);
  return parts.join("+");
};

const DISPLAY_NAMES: Record<string, string> = {
  Control: "Ctrl",
  Super: "Win",
  Up: "↑",
  Down: "↓",
  Left: "←",
  Right: "→",
  Space: "空格",
  Enter: "回车",
  Escape: "Esc",
  PageUp: "PgUp",
  PageDown: "PgDn",
  Backspace: "退格",
  Insert: "Ins",
  Delete: "Del",
  Backquote: "`",
};

export const formatAccelerator = (accelerator: string): string => {
  const trimmed = accelerator.trim();
  if (!trimmed) return "未设置";
  return trimmed
    .split("+")
    .filter(Boolean)
    .map((part) => DISPLAY_NAMES[part] ?? part)
    .join(" + ");
};
