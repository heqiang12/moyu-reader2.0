use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(not(feature = "legado-core"))]
use crate::crawler::Crawler;
#[cfg(feature = "legado-core")]
use crate::legado::crawler::Crawler;
use crate::db::Database;
use crate::network::NetworkClient;
use crate::shortcuts;
use crate::stealth;
use crate::types::{Book, BookChapter, BookSource, BookUpdateResult, SearchBatch, SearchBook, SearchEnd, SearchProgress, ShortcutConfig, ShortcutFailure, ShortcutSaveResult, SourceHealthResult, WarehouseCollectionItem, WarehouseSyncOptions};

pub struct AppState {
    pub db: Database,
    pub crawler: Crawler,
    pub network: NetworkClient,
    pub active_search_id: std::sync::Arc<std::sync::Mutex<String>>,
    pub active_search_cancel: std::sync::Arc<std::sync::Mutex<Option<(String, tokio::sync::watch::Sender<bool>)>>>,
    pub active_warehouse_id: std::sync::Arc<std::sync::Mutex<String>>,
    pub active_warehouse_cancel: std::sync::Arc<tokio::sync::Notify>,
    pub active_probe_id: std::sync::Arc<std::sync::Mutex<String>>,
    pub active_shelf_update_id: std::sync::Arc<std::sync::Mutex<String>>,
}

#[tauri::command]
pub fn backend_state() -> String {
    "ready".to_string()
}

#[tauri::command]
pub fn backend_health() -> bool {
    true
}

// ---- 书架管理 ----

#[tauri::command]
pub fn get_bookshelf(state: State<'_, AppState>) -> Result<Vec<Book>, String> {
    state.db.get_bookshelf().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_book(book: SearchBook, state: State<'_, AppState>) -> Result<Book, String> {
    state.db.save_book(&book).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_book(book_url: String, state: State<'_, AppState>) -> Result<(), String> {
    state.db.delete_book(&book_url).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_book_info(url: String, state: State<'_, AppState>) -> Result<Option<Book>, String> {
    state.db.get_book(&url).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn change_book_source(
    book_url: String,
    new_book_url: String,
    new_origin: String,
    new_origin_name: String,
    state: State<'_, AppState>,
) -> Result<Option<Book>, String> {
    let chapters = state.crawler.get_chapter_list(&new_book_url, Some(&new_origin)).await?;
    if chapters.is_empty() {
        return Err("目标书源没有可用目录，未切换书源".to_string());
    }
    state.db.change_book_source(&book_url, &new_book_url, &new_origin, &new_origin_name).map_err(|e| {
        if matches!(e, rusqlite::Error::QueryReturnedNoRows) {
            "目标目录无法唯一匹配当前章节或未能缓存，未切换书源".to_string()
        } else {
            e.to_string()
        }
    })
}

#[tauri::command]
pub fn import_local_txt(
    name: String,
    author: Option<String>,
    content: String,
    state: State<'_, AppState>,
) -> Result<Book, String> {
    state.db.import_local_txt(&name, author.as_deref(), &content).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_book_group(
    book_url: String,
    group_id: Option<i32>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.db.update_book_group(&book_url, group_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_bookshelf_updates(request_id: Option<String>, state: State<'_, AppState>) {
    let mut active = state.active_shelf_update_id.lock().unwrap();
    match request_id {
        Some(id) if *active == id => active.clear(),
        None => active.clear(),
        _ => {}
    }
}

#[tauri::command]
pub async fn check_bookshelf_updates(
    request_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<BookUpdateResult>, String> {
    if let Some(req_id) = request_id.as_ref() {
        *state.active_shelf_update_id.lock().unwrap() = req_id.clone();
    }

    let is_cancelled = || {
        request_id
            .as_ref()
            .is_some_and(|id| *state.active_shelf_update_id.lock().unwrap() != *id)
    };

    let books = state.db.get_bookshelf().map_err(|e| e.to_string())?;
    if books.is_empty() {
        return Ok(Vec::new());
    }

    let mut results = Vec::new();
    for book in books {
        if is_cancelled() {
            break;
        }
        let old_total = book.total_chapter_num;

        if book.origin == "local" || book.book_url.starts_with("local://") {
            let item = BookUpdateResult {
                request_id: request_id.clone(),
                book_url: book.book_url.clone(),
                name: book.name.clone(),
                has_update: false,
                old_total,
                new_total: old_total,
                latest_chapter_title: book.latest_chapter_title.clone(),
                error: None,
            };
            if !is_cancelled() {
                let _ = app.emit("shelf:update_item", &item);
                results.push(item);
            }
            continue;
        }

        let fetch_res = state.crawler.refresh_chapter_list(&book.book_url, Some(&book.origin)).await;
        if is_cancelled() {
            break;
        }
        match fetch_res {
            Ok(chapters) => {
                let new_total = chapters.len() as i32;
                let latest_title = chapters.last().map(|c| c.title.clone());
                let has_update = new_total > old_total && old_total > 0;
                if new_total > old_total || book.latest_chapter_title.is_none() {
                    let _ = state.db.update_book_latest(
                        &book.book_url,
                        new_total,
                        latest_title.as_deref(),
                    );
                }
                let item = BookUpdateResult {
                    request_id: request_id.clone(),
                    book_url: book.book_url.clone(),
                    name: book.name.clone(),
                    has_update,
                    old_total,
                    new_total,
                    latest_chapter_title: latest_title,
                    error: None,
                };
                let _ = app.emit("shelf:update_item", &item);
                results.push(item);
            }
            Err(e) => {
                let item = BookUpdateResult {
                    request_id: request_id.clone(),
                    book_url: book.book_url.clone(),
                    name: book.name.clone(),
                    has_update: false,
                    old_total,
                    new_total: old_total,
                    latest_chapter_title: book.latest_chapter_title.clone(),
                    error: Some(e),
                };
                let _ = app.emit("shelf:update_item", &item);
                results.push(item);
            }
        }
    }

    Ok(results)
}

// ---- 章节与正文 ----

#[tauri::command]
pub async fn get_chapter_list(
    book_url: String,
    book_source_url: Option<String>,
    refresh: Option<bool>,
    state: State<'_, AppState>,
) -> Result<Vec<BookChapter>, String> {
    if refresh.unwrap_or(false) {
        state.crawler.refresh_chapter_list(&book_url, book_source_url.as_deref()).await
    } else {
        state.crawler.get_chapter_list(&book_url, book_source_url.as_deref()).await
    }
}

#[tauri::command]
pub async fn get_book_content(
    book_url: String,
    chapter_url: String,
    index: i32,
    book_source_url: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    state.crawler.get_chapter_content(&book_url, &chapter_url, index, book_source_url.as_deref()).await
}

#[tauri::command]
pub fn save_book_progress(
    url: String,
    index: i32,
    title: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.db.save_book_progress(&url, index, title.as_deref()).map_err(|e| e.to_string())
}

// ---- 书源管理 ----

#[tauri::command]
pub fn get_book_sources(state: State<'_, AppState>) -> Result<Vec<BookSource>, String> {
    state.db.get_book_sources().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_book_source(source: BookSource, state: State<'_, AppState>) -> Result<(), String> {
    state.db.save_book_source(&source).map_err(|e| e.to_string())?;
    #[cfg(not(feature = "legado-core"))]
    state.crawler.forget_source_variables(Some(&source.book_source_url));
    Ok(())
}

#[tauri::command]
pub fn save_book_sources(sources: Vec<BookSource>, state: State<'_, AppState>) -> Result<(), String> {
    state.db.save_book_sources(&sources).map_err(|e| e.to_string())?;
    #[cfg(not(feature = "legado-core"))]
    for source in sources { state.crawler.forget_source_variables(Some(&source.book_source_url)); }
    Ok(())
}

#[tauri::command]
pub fn delete_book_source(book_source_url: String, state: State<'_, AppState>) -> Result<(), String> {
    state.db.delete_book_source(&book_source_url).map_err(|e| e.to_string())?;
    #[cfg(not(feature = "legado-core"))]
    state.crawler.forget_source_variables(Some(&book_source_url));
    Ok(())
}

#[tauri::command]
pub fn delete_all_book_sources(state: State<'_, AppState>) -> Result<(), String> {
    state.db.delete_all_book_sources().map_err(|e| e.to_string())?;
    #[cfg(not(feature = "legado-core"))]
    state.crawler.forget_source_variables(None);
    Ok(())
}

#[tauri::command]
pub async fn import_remote_sources(url: String, state: State<'_, AppState>) -> Result<usize, String> {
    const MAX_REMOTE_SOURCE_JSON_BYTES: usize = 10 * 1024 * 1024;
    let client = crate::network::build_public_client(std::time::Duration::from_secs(15), false)
        .map_err(|e| format!("初始化导入客户端失败: {e}"))?;
    let json_text = crate::network::fetch_public_text_limited(&client, &url, MAX_REMOTE_SOURCE_JSON_BYTES, None).await?;
    let sources = crate::warehouse::parse_sources_json_text(&json_text)?;

    let count = sources.len();
    state.db.save_book_sources(&sources).map_err(|e| e.to_string())?;
    Ok(count)
}

fn clean_target_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let url_part = trimmed.split('#').next().unwrap_or(trimmed).trim();
    if url_part.is_empty() {
        return None;
    }
    if url_part.starts_with("http://") || url_part.starts_with("https://") {
        Some(url_part.to_string())
    } else {
        Some(format!("http://{}", url_part))
    }
}

async fn send_probe_request(
    client: &reqwest::Client,
    url_str: &str,
    custom_headers: &std::collections::HashMap<String, String>,
) -> Result<reqwest::Response, reqwest::Error> {
    let mut req = client
        .get(url_str)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8")
        .header("Accept-Language", "zh-CN,zh;q=0.9,en;q=0.8")
        .header("sec-ch-ua", "\"Chromium\";v=\"130\", \"Microsoft Edge\";v=\"130\", \"Not?A_Brand\";v=\"99\"")
        .header("sec-ch-ua-mobile", "?0")
        .header("sec-ch-ua-platform", "\"Windows\"");

    let mut has_ua = false;
    for (k, v) in custom_headers {
        if k == "user-agent" {
            has_ua = true;
        }
        req = req.header(k.as_str(), v.as_str());
    }
    if !has_ua {
        req = req.header("User-Agent", crate::network::DEFAULT_USER_AGENT);
    }
    req.send().await
}

pub(crate) async fn probe_single_source(client: &reqwest::Client, source: &BookSource) -> SourceHealthResult {
    let raw_url = &source.book_source_url;
    let Some(target) = clean_target_url(raw_url) else {
        return SourceHealthResult {
            request_id: None,
            book_source_url: raw_url.to_string(),
            is_alive: false,
            latency_ms: None,
            status_code: None,
            error: Some("书源地址为空或格式无效".to_string()),
        };
    };

    let parsed_url = match url::Url::parse(&target) {
        Ok(u) => u,
        Err(e) => {
            return SourceHealthResult {
                request_id: None,
                book_source_url: raw_url.to_string(),
                is_alive: false,
                latency_ms: None,
                status_code: None,
                error: Some(format!("URL解析失败: {e}")),
            };
        }
    };

    if let Err(reason) = crate::network::validate_public_url(&parsed_url) {
        return SourceHealthResult {
            request_id: None,
            book_source_url: raw_url.to_string(),
            is_alive: false,
            latency_ms: None,
            status_code: None,
            error: Some(reason),
        };
    }

    // 解析书源自定义 header（若有），支持 JSON、JSON5 和 @js: 脚本格式
    let mut custom_headers = std::collections::HashMap::new();
    if let Some(h_str) = &source.header {
        let trimmed = h_str.trim();
        if !trimmed.is_empty() {
            // 尝试标准JSON -> JSON5 -> @js:脚本 解析链
            let header_json = if trimmed.starts_with('{') {
                serde_json::from_str::<serde_json::Value>(trimmed).ok()
                    .or_else(|| json5::from_str::<serde_json::Value>(trimmed).ok())
            } else {
                // @js: 和 <js> 格式的书源请求头在健康检查中跳过（需要完整脚本引擎），
                // 仍可依赖默认 UA/Accept 等通用头部完成基本连通性探测。
                None
            };
            if let Some(serde_json::Value::Object(map)) = header_json {
                for (k, v) in map {
                    if let Some(vs) = v.as_str() {
                        custom_headers.insert(k.to_lowercase(), vs.to_string());
                    }
                }
            }
        }
    }

    let start = std::time::Instant::now();
    let mut res = send_probe_request(client, &target, &custom_headers).await;

    // 仅允许显式 HTTP 源尝试升级到 HTTPS；禁止从 HTTPS 降级为明文 HTTP，防止凭据与请求头明文泄露。
    if res.is_err() && target.starts_with("http://") {
        let https_target = format!("https://{}", &target[7..]);
        if let Ok(fallback_res) = send_probe_request(client, &https_target, &custom_headers).await {
            res = Ok(fallback_res);
        }
    }

    match res {
        Ok(resp) => {
            let latency_ms = start.elapsed().as_millis() as u64;
            let status = resp.status().as_u16();
            // 只要服务端响应且非 5xx 故障，即判定为存活（含 200, 301, 302, 403, 404 等有响应主机）
            let is_alive = status < 500;
            let error = if is_alive {
                None
            } else {
                Some(format!("HTTP 状态异常 ({status})"))
            };
            SourceHealthResult {
                request_id: None,
                book_source_url: raw_url.to_string(),
                is_alive,
                latency_ms: Some(latency_ms),
                status_code: Some(status),
                error,
            }
        }
        Err(e) => {
            let latency_ms = start.elapsed().as_millis() as u64;
            let error_desc = if e.is_timeout() {
                "连接超时".to_string()
            } else if e.is_connect() {
                "网络或DNS连接失败".to_string()
            } else {
                format!("请求失败: {e}")
            };
            SourceHealthResult {
                request_id: None,
                book_source_url: raw_url.to_string(),
                is_alive: false,
                latency_ms: Some(latency_ms),
                status_code: None,
                error: Some(error_desc),
            }
        }
    }
}

#[tauri::command]
pub fn cancel_probe_sources(request_id: Option<String>, state: State<'_, AppState>) {
    let mut active = state.active_probe_id.lock().unwrap();
    match request_id {
        Some(id) if *active == id => active.clear(),
        None => active.clear(),
        _ => {}
    }
}

#[tauri::command]
pub async fn probe_book_sources(
    urls: Option<Vec<String>>,
    timeout_ms: Option<u64>,
    request_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<SourceHealthResult>, String> {
    if let Some(req_id) = request_id.as_ref() {
        *state.active_probe_id.lock().unwrap() = req_id.clone();
    }

    let timeout = std::time::Duration::from_millis(timeout_ms.unwrap_or(10000).max(3000));
    let sources: Vec<BookSource> = match urls {
        Some(targets) => {
            let target_set: std::collections::HashSet<_> = targets.into_iter().collect();
            let all = state.db.get_book_sources().map_err(|e| e.to_string())?;
            let mut matched = Vec::new();
            let mut found_urls = std::collections::HashSet::new();
            for s in all {
                if target_set.contains(&s.book_source_url) {
                    found_urls.insert(s.book_source_url.clone());
                    matched.push(s);
                }
            }
            for u in target_set {
                if !found_urls.contains(&u) {
                    let mut dummy = BookSource::default();
                    dummy.book_source_url = u;
                    dummy.book_source_name = "未命名书源".into();
                    matched.push(dummy);
                }
            }
            matched
        }
        None => state.db.get_enabled_book_sources().map_err(|e| e.to_string())?,
    };

    if sources.is_empty() {
        return Ok(Vec::new());
    }

    let client = crate::network::build_public_client(timeout, false)
        .map_err(|e| format!("初始化测速客户端失败: {e}"))?;

    let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(20));
    let mut tasks = Vec::new();
    let active_probe_id = state.active_probe_id.clone();

    for source in sources {
        let sem = semaphore.clone();
        let client = client.clone();
        let app_handle = app.clone();
        let req_id = request_id.clone();
        let active_id = active_probe_id.clone();

        tasks.push(tokio::spawn(async move {
            let _permit = sem.acquire_owned().await;
            if let Some(id) = req_id.as_ref() {
                if *active_id.lock().unwrap() != *id {
                    return None;
                }
            }
            let mut result = probe_single_source(&client, &source).await;
            result.request_id = req_id.clone();
            if let Some(id) = req_id.as_ref() {
                if *active_id.lock().unwrap() != *id {
                    return None;
                }
            }
            let _ = app_handle.emit("source:probe_item", &result);
            Some(result)
        }));
    }

    let mut results = Vec::with_capacity(tasks.len());
    for task in tasks {
        match task.await {
            Ok(Some(res)) => results.push(res),
            Ok(None) => {}
            Err(e) => {
                results.push(SourceHealthResult {
                    request_id: request_id.clone(),
                    book_source_url: String::new(),
                    is_alive: false,
                    latency_ms: None,
                    status_code: None,
                    error: Some(format!("探测任务异常: {e}")),
                });
            }
        }
    }

    Ok(results)
}

// ---- 源仓库自动下载与双级校验 ----

#[tauri::command]
pub async fn fetch_warehouse_collections() -> Result<Vec<WarehouseCollectionItem>, String> {
    crate::warehouse::fetch_warehouse_collections().await
}

#[tauri::command]
pub fn get_warehouse_blacklist_count(state: State<'_, AppState>) -> Result<usize, String> {
    state.db.get_blacklist_count().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_warehouse_blacklist(state: State<'_, AppState>) -> Result<usize, String> {
    state.db.clear_source_blacklist().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn cancel_warehouse_sync(request_id: Option<String>, state: State<'_, AppState>) {
    let mut active = state.active_warehouse_id.lock().unwrap();
    let should_cancel = match request_id {
        Some(id) if *active == id => true,
        None => !active.is_empty(),
        _ => false,
    };
    if should_cancel {
        active.clear();
        state.active_warehouse_cancel.notify_waiters();
    }
}

#[tauri::command]
pub async fn start_warehouse_sync(
    options: WarehouseSyncOptions,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let req_id = options.request_id.clone();
    {
        let mut active = state.active_warehouse_id.lock().unwrap();
        *active = req_id.clone();
    }
    state.active_warehouse_cancel.notify_waiters();
    let db = state.db.clone();
    let crawler = state.crawler.clone();
    let active_warehouse_id = state.active_warehouse_id.clone();
    let active_warehouse_cancel = state.active_warehouse_cancel.clone();
    tokio::spawn(async move {
        if let Err(err) = crate::warehouse::run_warehouse_sync(
            app.clone(),
            db,
            crawler,
            active_warehouse_id.clone(),
            active_warehouse_cancel,
            options.clone(),
        )
        .await
        {
            if *active_warehouse_id.lock().unwrap() == req_id {
                let payload = crate::types::WarehouseSyncProgress {
                    request_id: req_id,
                    stage: "done".into(),
                    scanned: 0,
                    max_scan: options.max_scan.unwrap_or(60).clamp(5, 120),
                    saved: 0,
                    target_count: options.target_count.unwrap_or(10).clamp(1, 30),
                    skipped: 0,
                    failed: 0,
                    elapsed_ms: 0,
                    latest_item: None,
                    error: Some(err),
                };
                let _ = app.emit("warehouse:end", &payload);
            }
        }
    });
    Ok(())
}

// ---- 书源分类/发现探索 ----

#[tauri::command]
pub async fn get_source_explore_kinds(
    source_url: String,
    state: State<'_, AppState>,
) -> Result<Vec<crate::types::ExploreKind>, String> {
    #[cfg(not(feature = "legado-core"))]
    {
        // 同步解析会执行书源脚本，必须离开 async worker 线程，否则脚本内 java.ajax 的 block_on 会 panic。
        let crawler = state.crawler.clone();
        tokio::task::spawn_blocking(move || crawler.get_source_explore_kinds(&source_url))
            .await
            .map_err(|e| e.to_string())?
    }
    #[cfg(feature = "legado-core")]
    { state.crawler.get_source_explore_kinds(&source_url).await }
}

#[tauri::command]
pub async fn explore_source_kind(
    source_url: String,
    kind_url: String,
    page: i32,
    state: State<'_, AppState>,
) -> Result<Vec<SearchBook>, String> {
    state.crawler.explore_source_kind(&source_url, &kind_url, page).await
}

// ---- 并发流式搜索 ----

#[tauri::command]
pub fn cancel_search(request_id: Option<String>, state: State<'_, AppState>) {
    let mut active_cancel = state.active_search_cancel.lock().unwrap();
    let should_cancel = match request_id.as_deref() {
        Some(id) => active_cancel.as_ref().is_some_and(|(cur, _)| cur == id),
        None => active_cancel.is_some(),
    };
    if should_cancel {
        if let Some((_, tx)) = active_cancel.take() {
            let _ = tx.send(true);
        }
        state.active_search_id.lock().unwrap().clear();
    }
}

#[tauri::command]
pub async fn start_search(keyword: String, request_id: String, app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let mut sources = state.db.get_enabled_book_sources().map_err(|e| e.to_string())?;
    if sources.is_empty() { return Err("请先导入并启用书源".to_string()); }

    // 连续失败 5 次的源本次跳过，避免把时间耗在已知死源上；全部被跳过时退回全量。
    let health = state.db.get_source_health().unwrap_or_default();
    let now = chrono::Utc::now().timestamp();
    let tier_of = |url: &str| health.get(url).map_or(1, |h| h.tier(now));
    let avg_of = |url: &str| health.get(url).map_or(0, |h| h.avg_ms);
    let usable: Vec<BookSource> = sources.iter().filter(|s| tier_of(&s.book_source_url) < 3).cloned().collect();
    if !usable.is_empty() { sources = usable; }

    // 优先文本小说源与有搜索地址的书源，再按权重、健康档位、平均耗时、自定义排序检索。
    sources.sort_by(|a, b| {
        let a_novel = a.book_source_type.unwrap_or(0) == 0 && a.search_url.as_deref().is_some_and(|s| !s.trim().is_empty());
        let b_novel = b.book_source_type.unwrap_or(0) == 0 && b.search_url.as_deref().is_some_and(|s| !s.trim().is_empty());
        b_novel.cmp(&a_novel)
            .then_with(|| b.weight.unwrap_or(0).cmp(&a.weight.unwrap_or(0)))
            .then_with(|| tier_of(&a.book_source_url).cmp(&tier_of(&b.book_source_url)))
            .then_with(|| avg_of(&a.book_source_url).cmp(&avg_of(&b.book_source_url)))
            .then_with(|| a.custom_order.unwrap_or(i32::MAX).cmp(&b.custom_order.unwrap_or(i32::MAX)))
    });

    let (cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
    {
        let mut active_cancel = state.active_search_cancel.lock().unwrap();
        if let Some((_, old_tx)) = active_cancel.replace((request_id.clone(), cancel_tx)) {
            let _ = old_tx.send(true);
        }
        *state.active_search_id.lock().unwrap() = request_id.clone();
    }

    let crawler = state.crawler.clone();
    let db = state.db.clone();
    let active_search_id = state.active_search_id.clone();

    tokio::spawn(async move {
        // 20 路并发，配合健康度分层超时，死源不再拖尾几分钟。
        let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(20));
        let completed = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let total_sources = sources.len();
        let mut tasks = Vec::with_capacity(total_sources);
        let mut summary = SearchEnd { request_id: request_id.clone(), total_sources, failed_sources: 0, error: None };

        let _ = app.emit("search:progress", SearchProgress {
            request_id: request_id.clone(),
            completed_sources: 0,
            total_sources,
        });

        for source in sources {
            let sem = semaphore.clone();
            let kw = keyword.clone();
            let c = crawler.clone();
            let app_h = app.clone();
            let req_id = request_id.clone();
            let active_id = active_search_id.clone();
            let done_counter = completed.clone();
            let db = db.clone();
            let mut task_cancel_rx = cancel_rx.clone();
            // A 档给足重试时间，C 档收紧超时，尽快让出并发槽位。
            let tier = health.get(&source.book_source_url).map_or(1, |h| h.tier(now));
            let budget = std::time::Duration::from_secs(match tier { 0 => 20, 2 => 8, _ => 15 });

            tasks.push(tokio::spawn(async move {
                if *task_cancel_rx.borrow() {
                    return Ok(());
                }
                let _permit = tokio::select! {
                    permit = sem.acquire_owned() => match permit {
                        Ok(p) => p,
                        Err(_) => return Ok(()),
                    },
                    _ = task_cancel_rx.wait_for(|&cancelled| cancelled) => return Ok(()),
                };
                if *task_cancel_rx.borrow() || *active_id.lock().unwrap() != req_id {
                    return Ok(());
                }
                let started = std::time::Instant::now();
                let search_res = match tokio::time::timeout(
                    budget,
                    c.search_single_source_cancellable(&source, &kw, &mut task_cancel_rx),
                ).await {
                    Ok(res) => res,
                    Err(_) => Err(format!("搜索超时（{}秒）", budget.as_secs())),
                };
                if *task_cancel_rx.borrow() || *active_id.lock().unwrap() != req_id {
                    return Ok(());
                }
                let _ = db.record_source_result(&source.book_source_url, search_res.is_ok(), started.elapsed().as_millis() as i64);
                let done = done_counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                let _ = app_h.emit("search:progress", SearchProgress {
                    request_id: req_id.clone(),
                    completed_sources: done,
                    total_sources,
                });
                match search_res {
                    Ok(results) => {
                        if !results.is_empty() {
                            let _ = app_h.emit("search:item", SearchBatch { request_id: req_id, books: results });
                        }
                        Ok(())
                    }
                    Err(error) => Err(format!("{}：{}", source.book_source_name, error)),
                }
            }));
        }

        for task in tasks {
            let error = match task.await {
                Ok(Ok(())) => None,
                Ok(Err(error)) => Some(error),
                Err(error) => Some(format!("书源搜索任务失败：{error}")),
            };
            if let Some(error) = error {
                summary.failed_sources += 1;
                if summary.error.is_none() { summary.error = Some(error); }
            }
        }

        if !*cancel_rx.borrow() && *active_search_id.lock().unwrap() == request_id {
            let _ = app.emit("search:end", summary);
        }
    });

    Ok(())
}

// ---- 摸鱼窗口管理 ----

/// 主窗口关闭时前端的选择：留在托盘或退出整个程序。
#[tauri::command]
pub fn resolve_main_close(action: String, app: AppHandle) {
    if action == "tray" {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
        }
        return;
    }
    crate::window_state::capture(&app);
    crate::window_state::persist(&app);
    app.exit(0);
}

#[tauri::command]
pub async fn open_stealth_window(app: AppHandle) -> Result<(), String> {
    stealth::ensure_stealth_window(&app).map_err(|e| e.to_string())?;
    stealth::show_stealth(&app);
    Ok(())
}

#[tauri::command]
pub fn hide_stealth_window(app: AppHandle) -> Result<(), String> {
    stealth::hide_stealth(&app);
    Ok(())
}

#[tauri::command]
pub fn toggle_stealth_passthrough(app: AppHandle) -> bool {
    stealth::toggle_passthrough(&app)
}

#[tauri::command]
pub async fn cycle_stealth_mode(app: AppHandle) {
    stealth::cycle_stealth(&app);
}

#[tauri::command]
pub fn get_stealth_state(app: AppHandle) -> serde_json::Value {
    stealth::stealth_state_json(&app)
}

#[tauri::command]
pub fn set_stealth_bounds(app: AppHandle, width: f64, height: f64) -> Result<(), String> {
    stealth::set_bounds(&app, width, height).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn start_stealth_dragging(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(stealth::STEALTH_LABEL) {
        win.start_dragging().map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---- 全局快捷键 ----

#[tauri::command]
pub fn get_shortcuts(app: AppHandle) -> ShortcutConfig {
    shortcuts::load(&app)
}

#[tauri::command]
pub fn save_shortcuts(app: AppHandle, config: ShortcutConfig) -> Result<ShortcutSaveResult, String> {
    shortcuts::apply(&app, &config)
}

#[tauri::command]
pub fn reset_shortcuts(app: AppHandle) -> Result<ShortcutSaveResult, String> {
    shortcuts::reset(&app)
}

#[tauri::command]
pub fn suspend_shortcuts(app: AppHandle) -> Result<(), String> {
    shortcuts::suspend(&app)
}

#[tauri::command]
pub fn resume_shortcuts(app: AppHandle) -> Vec<ShortcutFailure> {
    shortcuts::resume(&app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct FixedResolver(std::net::SocketAddr);
    impl reqwest::dns::Resolve for FixedResolver {
        fn resolve(&self, _: reqwest::dns::Name) -> reqwest::dns::Resolving {
            let addr = self.0;
            Box::pin(async move {
                let iter: reqwest::dns::Addrs = Box::new(std::iter::once(addr));
                Ok(iter)
            })
        }
    }

    #[tokio::test]
    async fn probe_single_source_does_not_downgrade_https_to_http_on_failure() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let received = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
        let received_clone = received.clone();

        let server = tokio::spawn(async move {
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(600);
            while std::time::Instant::now() < deadline {
                if let Ok(Ok((mut socket, _))) = tokio::time::timeout(std::time::Duration::from_millis(120), listener.accept()).await {
                    let mut buf = [0u8; 256];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    received_clone.lock().unwrap().push(buf[..n].to_vec());
                    let _ = socket.shutdown().await;
                }
            }
        });

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_millis(300))
            .dns_resolver(Arc::new(FixedResolver(addr)))
            .build()
            .unwrap();
        let source = BookSource {
            book_source_url: format!("https://tls-only.example.test:{}", addr.port()),
            book_source_name: "HTTPS降级回归测试".into(),
            header: Some(r#"{"Authorization":"Bearer secret-token"}"#.into()),
            ..Default::default()
        };

        let result = probe_single_source(&client, &source).await;
        assert!(!result.is_alive);
        server.await.unwrap();

        let logs = received.lock().unwrap();
        assert_eq!(logs.len(), 1, "只应发起一次 TLS 探测请求，绝不回落为 HTTP");
        assert!(
            !logs.iter().any(|bytes| bytes.starts_with(b"GET ") || String::from_utf8_lossy(bytes).contains("secret-token")),
            "不得以明文 HTTP 重试或泄露敏感请求头"
        );
    }

    #[tokio::test]
    async fn probe_single_source_blocks_private_targets_and_embedded_credentials() {
        let client = crate::network::build_public_client(std::time::Duration::from_secs(2), false).unwrap();
        for url in [
            "http://127.0.0.1:8080",
            "https://localhost/api",
            "https://user:pass@example.com",
        ] {
            let src = BookSource {
                book_source_url: url.into(),
                ..Default::default()
            };
            let res = probe_single_source(&client, &src).await;
            assert!(!res.is_alive);
            assert!(res.error.is_some());
        }
    }
}
