pub mod commands;
pub mod crawler;
pub mod db;
pub mod engine;
pub mod network;
mod script;
#[path = "../legado/mod.rs"]
pub mod legado;
pub mod shortcuts;
pub mod stealth;
pub mod types;
pub mod warehouse;
pub mod window_state;

use std::fs;
use std::path::PathBuf;
use tauri::{Emitter, Manager, WindowEvent};
use commands::AppState;
#[cfg(not(feature = "legado-core"))]
use crawler::Crawler;
#[cfg(feature = "legado-core")]
use legado::{crawler::Crawler, transport::Legado};
use db::Database;
use network::NetworkClient;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            match event {
                WindowEvent::Resized(_) => window_state::capture(window.app_handle()),
                WindowEvent::CloseRequested { api, .. } => {
                    // 交给前端询问「退出」还是「最小化到托盘」，不直接退出。
                    api.prevent_close();
                    window_state::capture(window.app_handle());
                    window_state::persist(window.app_handle());
                    let _ = window.emit("main:close-requested", ());
                }
                _ => {}
            }
        })
        .setup(|app| {
            // 获取用户数据存储目录
            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from("./"));
            let _ = fs::create_dir_all(&app_data_dir);
            let db_path = app_data_dir.join("moyu_reader.db");

            let db = Database::new(db_path).expect("初始化数据库失败");
            let network = NetworkClient::new().expect("初始化网络客户端失败");
            #[cfg(not(feature = "legado-core"))]
            let crawler = Crawler::new(network.clone(), db.clone());
            #[cfg(feature = "legado-core")]
            let crawler = {
                #[cfg(debug_assertions)]
                let runtime = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("legado/runtime");
                #[cfg(not(debug_assertions))]
                let runtime = app.path().resource_dir()?.join("legado");
                let engine = Legado::from_runtime(&runtime).map_err(std::io::Error::other)?;
                eprintln!("Legado源码核心启用；解析缓存版本4；运行时={}", runtime.display());
                Crawler::new(db.clone(), network.clone(), engine).map_err(std::io::Error::other)?
            };

            app.manage(AppState {
                db,
                crawler,
                network,
                active_search_id: std::sync::Arc::new(std::sync::Mutex::new(String::new())),
                active_search_cancel: std::sync::Arc::new(std::sync::Mutex::new(None)),
                active_warehouse_id: std::sync::Arc::new(std::sync::Mutex::new(String::new())),
                active_warehouse_cancel: std::sync::Arc::new(tokio::sync::Notify::new()),
                active_probe_id: std::sync::Arc::new(std::sync::Mutex::new(String::new())),
                active_shelf_update_id: std::sync::Arc::new(std::sync::Mutex::new(String::new())),
            });

            // 初始化系统托盘
            if let Err(e) = stealth::setup_tray(app.handle()) {
                eprintln!("设置托盘失败: {}", e);
            }

            // 按上次尺寸恢复主窗口，再注册可自定义的全局快捷键
            window_state::restore(app.handle());
            shortcuts::setup(app.handle());

            // 确保主窗口显示并聚焦
            if let Some(main_win) = app.get_webview_window("main") {
                let _ = main_win.show();
                let _ = main_win.set_focus();
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::backend_state,
            commands::backend_health,
            // 书架
            commands::get_bookshelf,
            commands::save_book,
            commands::delete_book,
            commands::get_book_info,
            commands::change_book_source,
            commands::save_book_progress,
            commands::check_bookshelf_updates,
            commands::cancel_bookshelf_updates,
            commands::import_local_txt,
            commands::update_book_group,
            // 章节与正文
            commands::get_chapter_list,
            commands::get_book_content,
            // 书源
            commands::get_book_sources,
            commands::save_book_source,
            commands::save_book_sources,
            commands::delete_book_source,
            commands::delete_all_book_sources,
            commands::import_remote_sources,
            commands::probe_book_sources,
            commands::cancel_probe_sources,
            // 仓库自动淘源与校验
            commands::fetch_warehouse_collections,
            commands::start_warehouse_sync,
            commands::cancel_warehouse_sync,
            commands::get_warehouse_blacklist_count,
            commands::clear_warehouse_blacklist,
            // 分类发现
            commands::get_source_explore_kinds,
            commands::explore_source_kind,
            // 搜索
            commands::start_search,
            commands::cancel_search,
            // 摸鱼窗口
            commands::resolve_main_close,
            commands::open_stealth_window,
            commands::hide_stealth_window,
            commands::toggle_stealth_passthrough,
            commands::cycle_stealth_mode,
            commands::get_stealth_state,
            commands::set_stealth_bounds,
            commands::start_stealth_dragging,
            // 全局快捷键
            commands::get_shortcuts,
            commands::save_shortcuts,
            commands::reset_shortcuts,
            commands::suspend_shortcuts,
            commands::resume_shortcuts,
        ])
        .build(tauri::generate_context!())
        .expect("运行 Moyu Reader 失败")
        .run(|app, event| {
            // 托盘退出等非窗口关闭路径也要落盘窗口尺寸
            if matches!(&event, tauri::RunEvent::Exit) {
                window_state::persist(app);
            }
            #[cfg(feature = "legado-core")]
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(state) = app.try_state::<AppState>() {
                    if let Err(error) = tauri::async_runtime::block_on(state.crawler.shutdown()) { eprintln!("核心退出: {error}"); }
                }
            }
            #[cfg(not(feature = "legado-core"))]
            let _ = (app, event);
        });
}
