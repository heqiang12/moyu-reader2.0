// 主窗口尺寸记忆：Resized 时缓存逻辑尺寸，关闭/退出时写入 app_data_dir/window_state.json
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, LogicalSize, Manager, Runtime};

const MIN_WIDTH: f64 = 900.0;
const MIN_HEIGHT: f64 = 600.0;
const MAX_WIDTH: f64 = 10000.0;
const MAX_HEIGHT: f64 = 10000.0;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct MainWindowState {
    width: f64,
    height: f64,
    #[serde(default)]
    maximized: bool,
}

static LAST_STATE: Mutex<Option<MainWindowState>> = Mutex::new(None);

fn state_path<R: Runtime>(app: &AppHandle<R>) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("./"))
        .join("window_state.json")
}

fn valid_size(width: f64, height: f64) -> bool {
    width.is_finite()
        && height.is_finite()
        && width >= MIN_WIDTH
        && height >= MIN_HEIGHT
        && width <= MAX_WIDTH
        && height <= MAX_HEIGHT
}

/// 记录当前主窗口逻辑尺寸（只进内存，退出时统一落盘，避免拖动时频繁写文件）
pub fn capture<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Ok(scale) = window.scale_factor() else {
        return;
    };
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let Ok(size) = window.inner_size() else {
        return;
    };
    let width = size.width as f64 / scale;
    let height = size.height as f64 / scale;
    if !valid_size(width, height) {
        return;
    }
    let maximized = window.is_maximized().unwrap_or(false);
    if let Ok(mut state) = LAST_STATE.lock() {
        *state = Some(MainWindowState { width, height, maximized });
    }
}

/// 把缓存的尺寸写入磁盘；主窗关闭与托盘退出都会调用
pub fn persist<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = LAST_STATE.lock().ok().and_then(|guard| *guard) else {
        return;
    };
    if !valid_size(state.width, state.height) {
        return;
    }
    if let Ok(json) = serde_json::to_string_pretty(&state) {
        let _ = fs::write(state_path(app), json);
    }
}

/// 启动时恢复上次的主窗口尺寸，并限制在当前屏幕可用区域内
pub fn restore<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let saved = fs::read_to_string(state_path(app))
        .ok()
        .and_then(|raw| serde_json::from_str::<MainWindowState>(&raw).ok());
    let Some(saved) = saved else {
        return;
    };
    if !saved.width.is_finite() || !saved.height.is_finite() {
        return;
    }
    let mut width = saved.width;
    let mut height = saved.height;
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| app.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let scale = monitor.scale_factor();
        if scale.is_finite() && scale > 0.0 {
            width = width.min(monitor.work_area().size.width as f64 / scale);
            height = height.min(monitor.work_area().size.height as f64 / scale);
        }
    }
    width = width.clamp(MIN_WIDTH, MAX_WIDTH);
    height = height.clamp(MIN_HEIGHT, MAX_HEIGHT);
    let _ = window.set_size(LogicalSize::new(width, height));
    // 只记尺寸不记坐标，恢复后居中可避免大窗口超出屏幕
    let _ = window.center();
    if saved.maximized {
        let _ = window.maximize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_sizes() {
        assert!(!valid_size(0.0, 600.0));
        assert!(!valid_size(900.0, 0.0));
        assert!(!valid_size(f64::NAN, 600.0));
        assert!(!valid_size(f64::INFINITY, 600.0));
        assert!(!valid_size(20000.0, 600.0));
        assert!(valid_size(900.0, 600.0));
        assert!(valid_size(1440.0, 900.0));
    }
}
