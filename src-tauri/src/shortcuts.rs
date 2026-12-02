// 全局快捷键：默认配置持久化、校验与动态注册
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::str::FromStr;

use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::stealth;
use crate::types::{ShortcutConfig, ShortcutFailure, ShortcutSaveResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShortcutAction {
    Boss,
    BossAlt,
    NextLine,
    PrevLine,
    OpacityUp,
    OpacityDown,
}

const ACTIONS: [ShortcutAction; 6] = [
    ShortcutAction::Boss,
    ShortcutAction::BossAlt,
    ShortcutAction::NextLine,
    ShortcutAction::PrevLine,
    ShortcutAction::OpacityUp,
    ShortcutAction::OpacityDown,
];

impl ShortcutAction {
    /// 与前端 ShortcutConfig 字段一致的 camelCase 标识
    fn key(self) -> &'static str {
        match self {
            ShortcutAction::Boss => "boss",
            ShortcutAction::BossAlt => "bossAlt",
            ShortcutAction::NextLine => "nextLine",
            ShortcutAction::PrevLine => "prevLine",
            ShortcutAction::OpacityUp => "opacityUp",
            ShortcutAction::OpacityDown => "opacityDown",
        }
    }

    fn label(self) -> &'static str {
        match self {
            ShortcutAction::Boss => "老板键",
            ShortcutAction::BossAlt => "老板键（备用）",
            ShortcutAction::NextLine => "下一行",
            ShortcutAction::PrevLine => "上一行",
            ShortcutAction::OpacityUp => "背景更透明",
            ShortcutAction::OpacityDown => "背景更实",
        }
    }

    fn accelerator<'a>(self, config: &'a ShortcutConfig) -> &'a str {
        match self {
            ShortcutAction::Boss => &config.boss,
            ShortcutAction::BossAlt => &config.boss_alt,
            ShortcutAction::NextLine => &config.next_line,
            ShortcutAction::PrevLine => &config.prev_line,
            ShortcutAction::OpacityUp => &config.opacity_up,
            ShortcutAction::OpacityDown => &config.opacity_down,
        }
    }
}

pub fn config_path<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("./"))
        .join("shortcuts.json")
}

pub fn load<R: Runtime>(app: &AppHandle<R>) -> ShortcutConfig {
    fs::read_to_string(config_path(app))
        .ok()
        .and_then(|raw| serde_json::from_str::<ShortcutConfig>(&raw).ok())
        .unwrap_or_default()
}

fn save<R: Runtime>(app: &AppHandle<R>, config: &ShortcutConfig) -> Result<(), String> {
    let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    fs::write(config_path(app), json).map_err(|e| format!("保存快捷键设置失败: {e}"))
}

/// 解析全部启用的快捷键，并拒绝无法识别或重复的组合
fn parse_bindings(config: &ShortcutConfig) -> Result<Vec<(ShortcutAction, Shortcut)>, String> {
    let mut parsed = Vec::new();
    let mut seen: HashMap<u32, &'static str> = HashMap::new();
    for action in ACTIONS {
        let raw = action.accelerator(config).trim();
        if raw.is_empty() {
            continue;
        }
        let shortcut = Shortcut::from_str(raw)
            .map_err(|_| format!("“{raw}”不是有效的快捷键（{}）", action.label()))?;
        if seen.insert(shortcut.id(), action.label()).is_some() {
            return Err(format!("{} 的快捷键“{raw}”与其它动作重复", action.label()));
        }
        parsed.push((action, shortcut));
    }
    Ok(parsed)
}

/// 注册（或重新注册）全部快捷键；单个系统级冲突只记录失败，不影响其它组合
pub fn register_all<R: Runtime>(app: &AppHandle<R>, config: &ShortcutConfig) -> Vec<ShortcutFailure> {
    let _ = app.global_shortcut().unregister_all();
    let bindings = match parse_bindings(config) {
        Ok(bindings) => bindings,
        Err(message) => {
            return vec![ShortcutFailure { action: "config".to_string(), message }];
        }
    };
    let mut failures = Vec::new();
    for (action, shortcut) in bindings {
        if !should_register_globally(action, &shortcut) {
            continue;
        }
        if let Err(error) = register_one(app, action, shortcut) {
            failures.push(ShortcutFailure {
                action: action.key().to_string(),
                message: format!("注册失败，可能已被其它程序占用：{error}"),
            });
        }
    }
    failures
}

/// 翻行/透明度使用单键时不注册为系统全局热键，交给隐蔽窗口在前台时本地处理，
/// 避免全局截获普通字母输入；老板键与组合键仍走全局注册。
fn should_register_globally(action: ShortcutAction, shortcut: &Shortcut) -> bool {
    if !shortcut.mods.is_empty() {
        return true;
    }
    !matches!(
        action,
        ShortcutAction::NextLine
            | ShortcutAction::PrevLine
            | ShortcutAction::OpacityUp
            | ShortcutAction::OpacityDown
    )
}

fn register_one<R: Runtime>(
    app: &AppHandle<R>,
    action: ShortcutAction,
    shortcut: Shortcut,
) -> Result<(), tauri_plugin_global_shortcut::Error> {
    match action {
        ShortcutAction::Boss | ShortcutAction::BossAlt => {
            // Windows WebView2 不能在同步事件处理器中建窗。
            app.global_shortcut()
                .on_shortcut(shortcut, |app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        let app = app.clone();
                        tauri::async_runtime::spawn_blocking(move || stealth::cycle_stealth(&app));
                    }
                })
        }
        ShortcutAction::NextLine => {
            app.global_shortcut()
                .on_shortcut(shortcut, |app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        stealth::nav_stealth(app, "next");
                    }
                })
        }
        ShortcutAction::PrevLine => {
            app.global_shortcut()
                .on_shortcut(shortcut, |app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        stealth::nav_stealth(app, "prev");
                    }
                })
        }
        ShortcutAction::OpacityUp => {
            app.global_shortcut()
                .on_shortcut(shortcut, |app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        stealth::opacity_stealth(app, 1);
                    }
                })
        }
        ShortcutAction::OpacityDown => {
            app.global_shortcut()
                .on_shortcut(shortcut, |app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        stealth::opacity_stealth(app, -1);
                    }
                })
        }
    }
}

/// 校验后保存并立即生效
pub fn apply<R: Runtime>(
    app: &AppHandle<R>,
    config: &ShortcutConfig,
) -> Result<ShortcutSaveResult, String> {
    parse_bindings(config)?;
    save(app, config)?;
    Ok(ShortcutSaveResult {
        config: config.clone(),
        failures: register_all(app, config),
    })
}

pub fn reset<R: Runtime>(app: &AppHandle<R>) -> Result<ShortcutSaveResult, String> {
    apply(app, &ShortcutConfig::default())
}

/// 录制新按键时暂停所有全局热键，避免旧热键吞掉按键
pub fn suspend<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    app.global_shortcut().unregister_all().map_err(|e| e.to_string())
}

/// 按持久化配置恢复注册
pub fn resume<R: Runtime>(app: &AppHandle<R>) -> Vec<ShortcutFailure> {
    register_all(app, &load(app))
}

pub fn setup<R: Runtime>(app: &AppHandle<R>) {
    let config = load(app);
    for failure in register_all(app, &config) {
        eprintln!("快捷键 {} 注册失败: {}", failure.action, failure.message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_bindings_skips_empty_and_detects_duplicates() {
        let mut config = ShortcutConfig::default();
        config.boss_alt = String::new();
        assert_eq!(parse_bindings(&config).unwrap().len(), 5);

        config.boss_alt = config.boss.clone();
        assert!(parse_bindings(&config).is_err());

        config.boss_alt = "Control+Alt+NotAKey".to_string();
        assert!(parse_bindings(&config).is_err());
    }

    #[test]
    fn parse_bindings_accepts_single_keys() {
        let mut config = ShortcutConfig::default();
        config.boss = "Q".to_string();
        config.boss_alt = "F8".to_string();
        config.next_line = "Down".to_string();
        let parsed = parse_bindings(&config).unwrap();
        assert_eq!(parsed.len(), 6);
    }

    #[test]
    fn single_key_navigation_stays_local_but_boss_stays_global() {
        let single: Shortcut = "A".parse().unwrap();
        let combo: Shortcut = "Control+Alt+Right".parse().unwrap();
        assert!(!should_register_globally(ShortcutAction::NextLine, &single));
        assert!(!should_register_globally(ShortcutAction::OpacityUp, &single));
        assert!(should_register_globally(ShortcutAction::NextLine, &combo));
        assert!(should_register_globally(ShortcutAction::Boss, &single));
    }
}
