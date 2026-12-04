import { useCallback, useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { Link } from "react-router-dom";
import {
  getShortcuts,
  resetShortcuts,
  resumeShortcuts,
  saveShortcuts,
  suspendShortcuts,
} from "../api/client";
import type { ShortcutConfig } from "../api/types";
import {
  acceleratorFromKey,
  DEFAULT_SHORTCUTS,
  formatAccelerator,
  SHORTCUT_ACTION_LABELS,
  type ShortcutActionKey,
} from "../lib/shortcuts";
import { KEYS, loadCloseAction, saveCloseAction, storage, type CloseAction } from "../lib/storage";
import { loadStealthSettings, saveStealthSettings } from "../lib/stealth";
import {
  loadPurifySettings,
  savePurifySettings,
  type PurifyRule,
} from "../lib/purify";

type Theme = "light" | "dark";

const SHORTCUT_ROWS: { key: ShortcutActionKey; label: string }[] = [
  { key: "boss", label: "老板键（显示 / 隐藏隐蔽页面）" },
  { key: "bossAlt", label: "老板键（备用）" },
  { key: "nextLine", label: "隐蔽模式 · 下一行" },
  { key: "prevLine", label: "隐蔽模式 · 上一行" },
  { key: "opacityUp", label: "隐蔽模式 · 背景更透明" },
  { key: "opacityDown", label: "隐蔽模式 · 背景更实" },
];

const formatShortcutFailures = (failures: { action: string; message: string }[]): string =>
  failures
    .map(
      (failure) =>
        `${SHORTCUT_ACTION_LABELS[failure.action] ?? failure.action}：${failure.message}`
    )
    .join("；");

const clearProgressCache = () => {
  try {
    const keys: string[] = [];
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      if (key?.startsWith("moyu:progress:")) keys.push(key);
    }
    keys.forEach((k) => localStorage.removeItem(k));
    return keys.length;
  } catch {
    return 0;
  }
};

export default function SettingsPage() {
  const [theme, setTheme] = useState<Theme>(() => storage.get(KEYS.theme, "light"));
  const [fontSize, setFontSize] = useState(() => storage.get(KEYS.fontSize, 18));
  const [closeAction, setCloseAction] = useState<CloseAction>(loadCloseAction);
  const [cleared, setCleared] = useState(0);
  const [version, setVersion] = useState("");

  // 正文净化设置
  const [purifySettings, setPurifySettings] = useState(loadPurifySettings);
  const [newPattern, setNewPattern] = useState("");
  const [newReplacement, setNewReplacement] = useState("");
  const [isRegex, setIsRegex] = useState(false);

  // 隐蔽模式
  const [stealthAlpha, setStealthAlpha] = useState(() => loadStealthSettings().alpha);

  // 全局快捷键
  const [shortcuts, setShortcuts] = useState<ShortcutConfig>(DEFAULT_SHORTCUTS);
  const [recordingKey, setRecordingKey] = useState<ShortcutActionKey | null>(null);
  const [shortcutSaving, setShortcutSaving] = useState(false);
  const [shortcutNotice, setShortcutNotice] = useState("");
  const [shortcutError, setShortcutError] = useState("");

  useEffect(() => {
    getShortcuts()
      .then(setShortcuts)
      .catch(() => {
        // 外部浏览器没有 Tauri IPC，保留默认值即可
      });
  }, []);

  const applyShortcuts = useCallback(async (next: ShortcutConfig) => {
    setShortcutSaving(true);
    setShortcutError("");
    setShortcutNotice("");
    try {
      const result = await saveShortcuts(next);
      setShortcuts(result.config);
      if (result.failures.length > 0) {
        setShortcutError(formatShortcutFailures(result.failures));
      } else {
        setShortcutNotice("快捷键已更新并生效");
      }
    } catch (e) {
      setShortcutError(e instanceof Error ? e.message : "保存快捷键失败");
      // 录制前已暂停全局热键，保存失败时按原配置恢复
      await resumeShortcuts();
    } finally {
      setShortcutSaving(false);
    }
  }, []);

  // 录制新组合键：暂停全局热键，Esc/取消/卸载时按原配置恢复
  useEffect(() => {
    if (!recordingKey) return;
    let settled = false;
    const finish = (resume: boolean) => {
      if (settled) return;
      settled = true;
      setRecordingKey(null);
      if (resume) void resumeShortcuts();
    };
    const handleKeyDown = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.key === "Escape") {
        finish(true);
        return;
      }
      if (["Control", "Alt", "Shift", "Meta"].includes(event.key)) return;
      const accelerator = acceleratorFromKey(event);
      if (!accelerator) {
        setShortcutError("该按键暂不支持，请换一个按键");
        return;
      }
      finish(false);
      void applyShortcuts({ ...shortcuts, [recordingKey]: accelerator });
    };
    window.addEventListener("keydown", handleKeyDown, true);
    return () => {
      window.removeEventListener("keydown", handleKeyDown, true);
      if (!settled) {
        settled = true;
        void resumeShortcuts();
      }
    };
  }, [recordingKey, shortcuts, applyShortcuts]);

  const startRecording = async (key: ShortcutActionKey) => {
    setShortcutError("");
    setShortcutNotice("");
    await suspendShortcuts().catch(() => {});
    setRecordingKey(key);
  };

  const handleResetShortcuts = async () => {
    setShortcutSaving(true);
    setShortcutError("");
    setShortcutNotice("");
    try {
      const result = await resetShortcuts();
      setShortcuts(result.config);
      if (result.failures.length > 0) {
        setShortcutError(formatShortcutFailures(result.failures));
      } else {
        setShortcutNotice("已恢复默认快捷键");
      }
    } catch (e) {
      setShortcutError(e instanceof Error ? e.message : "恢复默认快捷键失败");
    } finally {
      setShortcutSaving(false);
    }
  };

  const handleStealthAlphaChange = (transparencyPercent: number) => {
    const percent = Math.min(100, Math.max(0, transparencyPercent));
    const alpha = 1 - percent / 100;
    setStealthAlpha(alpha);
    saveStealthSettings({ alpha });
  };

  useEffect(() => {
    getVersion()
      .then(setVersion)
      .catch((e) => console.error("读取应用版本失败:", e));
  }, []);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
    storage.set(KEYS.theme, theme);
  }, [theme]);

  useEffect(() => {
    storage.set(KEYS.fontSize, fontSize);
  }, [fontSize]);

  const handleClearCache = () => {
    if (
      !window.confirm(
        "确定清除所有本地阅读进度缓存吗？清除后再次打开章节会从开头开始。"
      )
    ) {
      return;
    }
    const count = clearProgressCache();
    setCleared(count);
    setTimeout(() => setCleared(0), 3000);
  };

  const handleTogglePurify = () => {
    const next = { ...purifySettings, enabled: !purifySettings.enabled };
    setPurifySettings(next);
    savePurifySettings(next);
  };

  const handleAddRule = (e: React.FormEvent) => {
    e.preventDefault();
    if (!newPattern.trim()) return;
    const newRule: PurifyRule = {
      id: `custom-${Date.now()}`,
      pattern: newPattern.trim(),
      replacement: newReplacement,
      isRegex,
      enabled: true,
    };
    const next = {
      ...purifySettings,
      rules: [...purifySettings.rules, newRule],
    };
    setPurifySettings(next);
    savePurifySettings(next);
    setNewPattern("");
    setNewReplacement("");
  };

  const handleDeleteRule = (id: string) => {
    const next = {
      ...purifySettings,
      rules: purifySettings.rules.filter((r) => r.id !== id),
    };
    setPurifySettings(next);
    savePurifySettings(next);
  };

  const handleToggleRule = (id: string) => {
    const next = {
      ...purifySettings,
      rules: purifySettings.rules.map((r) =>
        r.id === id ? { ...r, enabled: !r.enabled } : r
      ),
    };
    setPurifySettings(next);
    savePurifySettings(next);
  };

  return (
    <div className="page settings-page">
      <header className="topbar">
        <Link to="/shelf" className="btn secondary small">
          ← 书架
        </Link>
        <div className="brand">设置</div>
        <div className="topbar-actions">
          <Link to="/discover" className="btn secondary small">
            发现
          </Link>
          <Link to="/sources" className="btn secondary small">
            书源
          </Link>
        </div>
      </header>

      <main className="page-content">
        <div className="settings-panel">
          <section className="setting-section">
            <h4>外观</h4>
            <div className="setting-options">
              <div className="setting-row">
                <span>主题</span>
                <div className="theme-switcher">
                  <button
                    className={`btn small ${
                      theme === "light" ? "primary" : "secondary"
                    }`}
                    onClick={() => setTheme("light")}
                  >
                    浅色
                  </button>
                  <button
                    className={`btn small ${
                      theme === "dark" ? "primary" : "secondary"
                    }`}
                    onClick={() => setTheme("dark")}
                  >
                    深色
                  </button>
                </div>
              </div>
              <div className="setting-row">
                <span>正文字号 ({fontSize}px)</span>
                <input
                  type="range"
                  min={12}
                  max={32}
                  value={fontSize}
                  onChange={(e) => setFontSize(Number(e.target.value))}
                />
              </div>
              <div className="setting-row">
                <div>
                  <div className="setting-title">关闭主窗口时</div>
                  <div className="setting-subtext">「最小化到托盘」会保留后台运行和全局快捷键</div>
                </div>
                <div className="theme-switcher">
                  {([
                    ["ask", "每次询问"],
                    ["quit", "直接退出"],
                    ["tray", "最小化到托盘"],
                  ] as const).map(([value, label]) => (
                    <button
                      key={value}
                      className={`btn small ${closeAction === value ? "primary" : "secondary"}`}
                      onClick={() => {
                        setCloseAction(value);
                        saveCloseAction(value);
                      }}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>
            </div>
          </section>

          <section className="setting-section">
            <h4>隐蔽模式</h4>
            <div className="setting-options">
              <div className="setting-row">
                <div>
                  <div className="setting-title">
                    背景透明度 {Math.round((1 - stealthAlpha) * 100)}%
                  </div>
                  <div className="setting-subtext">
                    0% 完全不透明，100% 完全透明（只显示文字）
                  </div>
                </div>
              </div>
              <input
                type="range"
                className="stealth-alpha-range"
                min={0}
                max={100}
                step={1}
                value={Math.round((1 - stealthAlpha) * 100)}
                onChange={(e) => handleStealthAlphaChange(Number(e.target.value))}
                aria-label="隐蔽模式背景透明度"
              />
              <div className="stealth-alpha-preview">
                <div
                  className="stealth-alpha-preview-layer"
                  style={{ background: `rgba(0, 0, 0, ${stealthAlpha})` }}
                >
                  隐蔽模式预览
                </div>
              </div>
              <div className="setting-hint">
                保存后隐蔽窗口下次打开时生效；打开隐蔽模式后也可用全局快捷键微调。
              </div>
            </div>
          </section>

          {/* 正文智能净化与广告过滤 */}
          <section className="setting-section">
            <h4>正文智能净化与去广告</h4>
            <div className="setting-options">
              <div className="setting-row">
                <div>
                  <div className="setting-title">开启正文智能净化</div>
                  <div className="setting-subtext">
                    自动过滤常见网站域名水印、章末求票与引流垃圾话
                  </div>
                </div>
                <label className="toggle">
                  <input
                    type="checkbox"
                    checked={purifySettings.enabled}
                    onChange={handleTogglePurify}
                  />
                  <span />
                </label>
              </div>

              {purifySettings.enabled && (
                <div className="purify-rules-box">
                  <div className="purify-rules-header">
                    自定义替换规则 ({purifySettings.rules.length})
                  </div>
                  <form className="add-rule-form" onSubmit={handleAddRule}>
                    <input
                      type="text"
                      className="rule-input"
                      placeholder="匹配关键词或正则 (如: 笔趣阁)"
                      value={newPattern}
                      onChange={(e) => setNewPattern(e.target.value)}
                    />
                    <input
                      type="text"
                      className="rule-input small"
                      placeholder="替换为 (留空为删除)"
                      value={newReplacement}
                      onChange={(e) => setNewReplacement(e.target.value)}
                    />
                    <label className="regex-checkbox" title="勾选后作为正则表达式处理">
                      <input
                        type="checkbox"
                        checked={isRegex}
                        onChange={(e) => setIsRegex(e.target.checked)}
                      />
                      正则
                    </label>
                    <button
                      type="submit"
                      className="btn primary small"
                      disabled={!newPattern.trim()}
                    >
                      + 添加
                    </button>
                  </form>

                  {purifySettings.rules.length > 0 && (
                    <div className="custom-rules-list">
                      {purifySettings.rules.map((rule) => (
                        <div key={rule.id} className="custom-rule-item">
                          <input
                            type="checkbox"
                            checked={rule.enabled}
                            onChange={() => handleToggleRule(rule.id)}
                          />
                          <span className="rule-pattern">
                            {rule.pattern}{" "}
                            {rule.isRegex && <span className="regex-tag">正则</span>}
                          </span>
                          <span className="rule-arrow">→</span>
                          <span className="rule-replacement">
                            {rule.replacement ? `"${rule.replacement}"` : "(删除)"}
                          </span>
                          <button
                            type="button"
                            className="btn danger small rule-delete-btn"
                            onClick={() => handleDeleteRule(rule.id)}
                          >
                            删除
                          </button>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>
          </section>

          <section className="setting-section">
            <h4>阅读</h4>
            <div className="setting-options">
              <div className="setting-row">
                <span>本地进度缓存</span>
                <button className="btn secondary small" onClick={handleClearCache}>
                  清除缓存
                </button>
              </div>
              {cleared > 0 && (
                <div className="setting-hint">已清除 {cleared} 条进度缓存</div>
              )}
            </div>
          </section>

          {/* 全局快捷键自定义 */}
          <section className="setting-section">
            <h4>快捷键（可自定义）</h4>
            <div className="setting-options">
              <div className="setting-hint">
                点击“修改”后按下组合键或单键，Esc 取消。老板键始终全局生效（设成单键会占用该按键）；翻行与透明度热键仅在隐蔽窗口前台时生效，其单键不会全局占用，不影响其它程序输入。
              </div>
              <div className="shortcut-grid">
                {SHORTCUT_ROWS.map((row) => {
                  const recording = recordingKey === row.key;
                  return (
                    <div
                      key={row.key}
                      className={`shortcut-item${recording ? " recording" : ""}`}
                    >
                      <span className="shortcut-label">{row.label}</span>
                      <div className="shortcut-controls">
                        {recording ? (
                          <span className="shortcut-record-hint">
                            请按下新组合键（Esc 取消）
                          </span>
                        ) : (
                          <kbd
                            className={`shortcut-key${shortcuts[row.key] ? "" : " empty"}`}
                          >
                            {formatAccelerator(shortcuts[row.key])}
                          </kbd>
                        )}
                        <button
                          type="button"
                          className="btn secondary small"
                          disabled={shortcutSaving}
                          onClick={() => {
                            if (recording) {
                              setRecordingKey(null);
                            } else {
                              void startRecording(row.key);
                            }
                          }}
                        >
                          {recording ? "取消" : "修改"}
                        </button>
                        {!recording && shortcuts[row.key] && (
                          <button
                            type="button"
                            className="btn secondary small"
                            disabled={shortcutSaving}
                            onClick={() =>
                              void applyShortcuts({ ...shortcuts, [row.key]: "" })
                            }
                          >
                            清除
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
              <div className="setting-row">
                <div>
                  <div className="setting-title">修改后立即生效</div>
                  <div className="setting-subtext">
                    配置保存在本机；清除某项即可停用对应热键。
                  </div>
                </div>
                <button
                  type="button"
                  className="btn secondary small"
                  disabled={shortcutSaving || recordingKey !== null}
                  onClick={() => void handleResetShortcuts()}
                >
                  恢复默认
                </button>
              </div>
              {shortcutError && <div className="setting-hint error">{shortcutError}</div>}
              {shortcutNotice && <div className="setting-hint success">{shortcutNotice}</div>}
            </div>
          </section>

          <section className="setting-section">
            <h4>关于</h4>
            <div className="setting-options">
              <div className="about-card">
                <div className="about-name">摸鱼阅读 V2</div>
                <div className="about-version">版本 {version || "未知"}</div>
              </div>
            </div>
          </section>
        </div>
      </main>
    </div>
  );
}
