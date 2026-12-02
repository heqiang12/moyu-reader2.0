// 隐蔽模式设置：透明度与外观，主窗设置页与隐蔽窗共享同一份存储
import { KEYS, storage } from "./storage";

export type StealthSkin = "classic" | "ide" | "terminal" | "excel";

export type StealthSettings = {
  alpha?: number;
  skin?: StealthSkin;
  autoDim?: boolean;
};

export const DEFAULT_STEALTH_ALPHA = 0.55;
export const MIN_STEALTH_ALPHA = 0;
export const MAX_STEALTH_ALPHA = 1;

const SKINS: StealthSkin[] = ["classic", "ide", "terminal", "excel"];

export const loadStealthSettings = (): {
  alpha: number;
  skin: StealthSkin;
  autoDim: boolean;
} => {
  const settings = storage.get<StealthSettings>(KEYS.stealthSettings, {});
  const alpha =
    typeof settings?.alpha === "number" && Number.isFinite(settings.alpha)
      ? settings.alpha
      : DEFAULT_STEALTH_ALPHA;
  const skin =
    settings?.skin && SKINS.includes(settings.skin) ? settings.skin : "classic";
  const autoDim = typeof settings?.autoDim === "boolean" ? settings.autoDim : false;
  return {
    alpha: Math.min(MAX_STEALTH_ALPHA, Math.max(MIN_STEALTH_ALPHA, alpha)),
    skin,
    autoDim,
  };
};

export const saveStealthSettings = (partial: Partial<StealthSettings>): void => {
  const current = storage.get<StealthSettings>(KEYS.stealthSettings, {});
  storage.set(KEYS.stealthSettings, { ...current, ...partial });
};
