// 隐蔽（摸鱼）窗口管理：创建、显隐、穿透模式、托盘、全局快捷键
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, Runtime, WebviewUrl, WebviewWindowBuilder,
};

pub const STEALTH_LABEL: &str = "stealth";

/// 穿透模式状态（进程内共享，跨 command/快捷键）
static PASSTHROUGH: AtomicBool = AtomicBool::new(false);

/// 托盘图标持有（防止被 drop 后图标消失）
pub struct TrayHolder<R: Runtime>(pub TrayIcon<R>);

/// 惰性创建 stealth 窗口（首次打开时创建，之后 hide/show 复用）
pub fn ensure_stealth_window<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    if app.get_webview_window(STEALTH_LABEL).is_some() {
        return Ok(());
    }
    let mut builder = WebviewWindowBuilder::new(
        app,
        STEALTH_LABEL,
        WebviewUrl::App("index.html#/stealth".into()),
    )
    .title("摸鱼阅读 - 隐蔽模式")
    .inner_size(800.0, 32.0)
    .min_inner_size(200.0, 28.0)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .transparent(true)
    .shadow(false)
    .resizable(true)
    .visible(false);

    // 复用主窗口的 WebView2 目录与启动参数，避免共享目录多窗口因环境参数不一致触发 0x8007139F。
    if let Some(main_cfg) = app.config().app.windows.first() {
        if let Some(dir) = &main_cfg.data_directory {
            builder = builder.data_directory(dir.clone());
        }
        if let Some(args) = &main_cfg.additional_browser_args {
            builder = builder.additional_browser_args(args);
        }
    }

    builder.build()?;
    Ok(())
}

fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn hide_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

/// 显示 stealth（交互模式：可点击、可拖动，并与主窗口严格互斥）
pub fn show_stealth<R: Runtime>(app: &AppHandle<R>) {
    // 互斥：隐藏主窗口
    hide_main(app);
    let Some(win) = app.get_webview_window(STEALTH_LABEL) else {
        return;
    };
    let _ = win.show();
    let _ = win.set_focus();
    let _ = win.set_ignore_cursor_events(false);
    PASSTHROUGH.store(false, Ordering::SeqCst);
    let _ = app.emit_to(STEALTH_LABEL, "stealth:show", ());
}

/// 只隐藏隐蔽窗口，不恢复主窗口；老板键隐藏时主页面保持不出现
pub fn hide_stealth_only<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(STEALTH_LABEL) {
        let _ = win.set_ignore_cursor_events(false);
        let _ = win.hide();
    }
    PASSTHROUGH.store(false, Ordering::SeqCst);
}

pub fn hide_stealth<R: Runtime>(app: &AppHandle<R>) {
    hide_stealth_only(app);
    // 互斥：退出隐蔽模式时恢复主窗口（Esc/托盘/界面按钮）
    show_main(app);
}

/// 切换穿透模式，返回切换后的状态
pub fn toggle_passthrough<R: Runtime>(app: &AppHandle<R>) -> bool {
    let Some(win) = app.get_webview_window(STEALTH_LABEL) else {
        return false;
    };
    let next = !PASSTHROUGH.load(Ordering::SeqCst);
    let _ = win.set_ignore_cursor_events(next);
    PASSTHROUGH.store(next, Ordering::SeqCst);
    next
}

/// boss 键：只切换隐蔽窗口显示/隐藏，隐藏时不恢复主窗口（主窗由托盘恢复）
pub fn cycle_stealth<R: Runtime>(app: &AppHandle<R>) {
    if let Err(e) = ensure_stealth_window(app) {
        eprintln!("创建隐蔽窗口失败: {}", e);
        return;
    }
    let Some(win) = app.get_webview_window(STEALTH_LABEL) else {
        return;
    };
    if win.is_visible().unwrap_or(false) {
        hide_stealth_only(app);
    } else {
        show_stealth(app);
    }
}

/// stealth 翻行：仅隐蔽窗口可见且处于前台时生效，避免在其他应用中误触
pub fn nav_stealth<R: Runtime>(app: &AppHandle<R>, direction: &str) {
    if let Some(win) = app.get_webview_window(STEALTH_LABEL) {
        if win.is_visible().unwrap_or(false) && win.is_focused().unwrap_or(false) {
            let _ = app.emit_to(STEALTH_LABEL, "stealth:nav", direction);
        }
    }
}

pub fn stealth_state_json<R: Runtime>(app: &AppHandle<R>) -> serde_json::Value {
    let win = app.get_webview_window(STEALTH_LABEL);
    let visible = win.as_ref().and_then(|w| w.is_visible().ok()).unwrap_or(false);
    serde_json::json!({
        "visible": visible,
        "passthrough": PASSTHROUGH.load(Ordering::SeqCst),
    })
}

pub fn set_bounds<R: Runtime>(app: &AppHandle<R>, width: f64, height: f64) -> tauri::Result<()> {
    if let Some(win) = app.get_webview_window(STEALTH_LABEL) {
        let w = width.max(200.0);
        let h = height.max(28.0);
        win.set_size(tauri::LogicalSize::new(w, h))?;
    }
    Ok(())
}

/// 托盘：显示主窗口 / 退出
pub fn setup_tray<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main-tray").menu(&menu);
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let tray = builder
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                hide_stealth(app);
                show_main(app);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                // hide_stealth 已负责恢复主窗口
                hide_stealth(tray.app_handle());
            }
        })
        .build(app)?;
    // 持有 tray，防止 drop 销毁图标
    app.manage(TrayHolder(tray));
    Ok(())
}

/// stealth 透明度调节：仅隐蔽窗口可见且处于前台时生效
pub fn opacity_stealth<R: Runtime>(app: &AppHandle<R>, delta: i32) {
    if let Some(win) = app.get_webview_window(STEALTH_LABEL) {
        if win.is_visible().unwrap_or(false) && win.is_focused().unwrap_or(false) {
            let _ = app.emit_to(STEALTH_LABEL, "stealth:opacity", delta);
        }
    }
}
