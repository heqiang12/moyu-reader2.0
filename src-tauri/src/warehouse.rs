use crate::db::Database;
use crate::network::{
    build_public_client, read_response_bytes_limited, validate_public_url, NetworkError,
    DEFAULT_USER_AGENT,
};
use crate::types::{
    BookSource, WarehouseCollectionItem, WarehouseLogItem, WarehouseSyncOptions,
    WarehouseSyncProgress,
};
use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

const YCK_ORIGIN: &str = "https://www.yckceo.com";
const YCK_SINGLE_LIST_URL: &str = "https://www.yckceo.com/yuedu/shuyuan/index.html";
const YCK_COLLECTION_LIST_URL: &str = "https://www.yckceo.com/yuedu/shuyuans/index.html";
const BLACKLIST_TTL_SECS: i64 = 24 * 60 * 60;
const MAX_JSON_BYTES: usize = 10 * 1024 * 1024;
const MAX_SINGLE_LIST_PAGES: usize = 3;

#[derive(Clone)]
pub(crate) struct NormalizedWarehouseOptions {
    pub request_id: String,
    pub mode: String,
    pub source_url: Option<String>,
    pub keyword: String,
    pub target_count: usize,
    pub max_scan: usize,
    pub timeout_secs: u64,
    pub verify_toc: bool,
    pub use_blacklist: bool,
}

impl NormalizedWarehouseOptions {
    pub fn from_raw(raw: WarehouseSyncOptions) -> Self {
        let keyword = raw
            .keyword
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .unwrap_or_else(|| "诡秘之主".to_string());
        Self {
            request_id: raw.request_id,
            mode: raw.mode,
            source_url: raw.source_url.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            keyword,
            target_count: raw.target_count.unwrap_or(10).clamp(1, 30),
            max_scan: raw.max_scan.unwrap_or(60).clamp(5, 120),
            timeout_secs: raw.timeout_secs.unwrap_or(90).clamp(20, 180),
            verify_toc: raw.verify_toc.unwrap_or(true),
            use_blacklist: raw.use_blacklist.unwrap_or(true),
        }
    }
}

pub(crate) fn parse_sources_json_text(raw: &str) -> Result<Vec<BookSource>, String> {
    let trimmed = raw.trim().trim_start_matches('\u{feff}');
    if trimmed.is_empty() {
        return Err("书源内容为空".into());
    }
    let parsed: Value = serde_json::from_str(trimmed).map_err(|e| format!("解析书源 JSON 失败: {e}"))?;
    let parsed = match parsed {
        Value::String(inner) => serde_json::from_str::<Value>(inner.trim())
            .map_err(|e| format!("解析嵌套书源 JSON 失败: {e}"))?,
        other => other,
    };

    let items: Vec<Value> = match parsed {
        Value::Array(arr) => arr,
        Value::Object(mut obj) => {
            if let Some(arr) = obj
                .remove("bookSources")
                .or_else(|| obj.remove("bookSource"))
                .or_else(|| obj.remove("data"))
            {
                match arr {
                    Value::Array(list) => list,
                    single @ Value::Object(_) => vec![single],
                    _ => return Err("未识别的书源 JSON 容器结构".into()),
                }
            } else {
                vec![Value::Object(obj)]
            }
        }
        _ => return Err("未识别的书源 JSON 数据结构".into()),
    };

    let mut sources = Vec::new();
    let mut first_error = None;
    for (index, item) in items.into_iter().enumerate() {
        let parsed: serde_json::Result<BookSource> = match item {
            Value::String(inner) => serde_json::from_str::<Value>(inner.trim())
                .and_then(serde_json::from_value),
            other => serde_json::from_value(other),
        };
        let reason = match parsed {
            Ok(source)
                if !source.book_source_url.trim().is_empty()
                    && !source.book_source_name.trim().is_empty() =>
            {
                sources.push(source);
                continue;
            }
            Ok(_) => "书源名称或地址为空".into(),
            Err(error) => error.to_string(),
        };
        first_error.get_or_insert_with(|| format!("第 {} 条书源无效：{reason}", index + 1));
    }
    if sources.is_empty() {
        return Err(first_error.unwrap_or_else(|| "没有可导入的书源，列表为空".into()));
    }
    Ok(sources)
}

fn strip_html_entities(text: &str) -> String {
    text.replace("&middot;", "·")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn parse_yckceo_list_entries(html: &str, kind: &str) -> Vec<WarehouseCollectionItem> {
    static ENTRY_RE: OnceLock<Regex> = OnceLock::new();
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    let entry_re = ENTRY_RE.get_or_init(|| {
        Regex::new(r#"(?s)<h2>\s*<a\s+href="/yuedu/(shuyuan|shuyuans)/content/id/(\d+)\.html"[^>]*>(.*?)</a>.*?<p[^>]*class="m-right"[^>]*>(.*?)</p>"#).unwrap()
    });
    let tag_re = TAG_RE.get_or_init(|| Regex::new(r"<[^>]+>").unwrap());

    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for cap in entry_re.captures_iter(html) {
        if &cap[1] != kind {
            continue;
        }
        let id = cap[2].to_string();
        if !seen.insert(id.clone()) {
            continue;
        }
        let title_raw = tag_re.replace_all(&cap[3], "");
        let title = strip_html_entities(&title_raw);
        let time_raw = tag_re.replace_all(&cap[4], "");
        let time_label = strip_html_entities(&time_raw);
        items.push(WarehouseCollectionItem {
            id: id.clone(),
            title,
            json_url: format!("{YCK_ORIGIN}/yuedu/{kind}/json/id/{id}.json"),
            time_label,
        });
    }
    items
}

pub(crate) fn looks_non_novel_title(text: &str) -> bool {
    let lower = text.to_lowercase();
    for marker in [
        "🔞", "18+", "纯18", "漫画", "有声", "听书", "动漫", "影视", "直播", "短剧", "视频源",
        "里番", "写真",
    ] {
        if lower.contains(marker) {
            return true;
        }
    }
    false
}

pub(crate) fn should_skip_candidate(
    source: &BookSource,
    existing_urls: &HashSet<String>,
    verify_toc: bool,
) -> Option<String> {
    let key = source.book_source_url.trim();
    if key.is_empty() {
        return Some("书源地址为空".into());
    }
    if existing_urls.contains(key) {
        return Some("已在本地书源中".into());
    }
    let clean_url = key.split('#').next().unwrap_or(key).trim();
    let probe_url = if clean_url.starts_with("http://") || clean_url.starts_with("https://") {
        clean_url.to_string()
    } else {
        format!("http://{clean_url}")
    };
    let Ok(parsed) = url::Url::parse(&probe_url) else {
        return Some("书源地址格式无效".into());
    };
    if validate_public_url(&parsed).is_err() {
        return Some("安全策略拒绝非公开地址".into());
    }
    if source.book_source_type.unwrap_or(0) != 0 {
        return Some("非文本小说源".into());
    }
    if !source.enabled {
        return Some("书源默认未启用".into());
    }
    if looks_non_novel_title(&source.book_source_name)
        || source.book_source_group.as_deref().is_some_and(looks_non_novel_title)
    {
        return Some("疑似非小说/敏感源，跳过".into());
    }
    let search_url = source.search_url.as_deref().unwrap_or("").trim();
    if search_url.is_empty() {
        return Some("缺少搜索地址".into());
    }
    if search_url.contains("webView") && search_url.contains("true") {
        return Some("依赖 WebView，暂不支持".into());
    }
    let Some(rule_search) = source.get_rule_search() else {
        return Some("缺少搜索规则".into());
    };
    if rule_search.book_list.as_deref().unwrap_or("").trim().is_empty()
        || rule_search.name.as_deref().unwrap_or("").trim().is_empty()
        || rule_search.book_url.as_deref().unwrap_or("").trim().is_empty()
    {
        return Some("搜索字段规则不完整".into());
    }
    if rule_search
        .book_url
        .as_deref()
        .is_some_and(|r| r.contains("webView") && r.contains("true"))
    {
        return Some("依赖 WebView，暂不支持".into());
    }
    if verify_toc {
        let Some(toc) = source.get_rule_toc() else {
            return Some("缺少目录规则".into());
        };
        if toc.chapter_list.as_deref().unwrap_or("").trim().is_empty()
            || toc.chapter_name.as_deref().unwrap_or("").trim().is_empty()
        {
            return Some("目录字段规则不完整".into());
        }
    }
    if let Some(content) = source.get_rule_content() {
        if content.content.as_deref().unwrap_or("").trim().is_empty() {
            return Some("正文规则为空".into());
        }
    } else {
        return Some("缺少正文规则".into());
    }
    if let Some(header) = source.header.as_deref().map(str::trim).filter(|h| !h.is_empty()) {
        if !header.starts_with("@js:") && !header.starts_with("<js>") {
            let valid_json = serde_json::from_str::<Value>(header)
                .or_else(|_| json5::from_str::<Value>(header))
                .is_ok_and(|v| v.is_object());
            if !valid_json {
                return Some("请求头非有效 JSON 对象".into());
            }
        }
    }
    None
}

fn build_warehouse_client() -> Result<reqwest::Client, String> {
    build_public_client(Duration::from_secs(12), true)
        .map_err(|e| format!("初始化仓库客户端失败: {e}"))
}

async fn fetch_warehouse_text(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let parsed = url::Url::parse(url).map_err(|e| format!("地址格式无效: {e}"))?;
    validate_public_url(&parsed)?;
    let mut last_err = String::new();
    for attempt in 0..2 {
        let resp = match client
            .get(parsed.clone())
            .header("User-Agent", DEFAULT_USER_AGENT)
            .header("Referer", format!("{YCK_ORIGIN}/"))
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("请求仓库失败: {e}");
                if attempt == 0 {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    continue;
                }
                return Err(last_err);
            }
        };
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("仓库返回 HTTP {}", status.as_u16()));
        }
        let bytes = read_response_bytes_limited(resp, MAX_JSON_BYTES)
            .await
            .map_err(|e| match e {
                NetworkError::ResponseTooLarge => "仓库返回文件超过 10MB 安全上限".into(),
                other => format!("读取仓库响应失败: {other}"),
            })?;
        return Ok(String::from_utf8_lossy(&bytes).into_owned());
    }
    Err(last_err)
}

pub async fn fetch_warehouse_collections() -> Result<Vec<WarehouseCollectionItem>, String> {
    let client = build_warehouse_client()?;
    let html = fetch_warehouse_text(&client, YCK_COLLECTION_LIST_URL).await?;
    let items: Vec<WarehouseCollectionItem> = parse_yckceo_list_entries(&html, "shuyuans")
        .into_iter()
        .filter(|item| !looks_non_novel_title(&item.title))
        .take(30)
        .collect();
    if items.is_empty() {
        return Err("未在源仓库合集页面解析到可用合集".into());
    }
    Ok(items)
}

struct WarehouseSyncState {
    emitter: Arc<dyn Fn(&str, &WarehouseSyncProgress) + Send + Sync>,
    db: Database,
    probe_client: reqwest::Client,
    opts: NormalizedWarehouseOptions,
    started: Instant,
    existing_urls: HashSet<String>,
    seen_candidate_urls: HashSet<String>,
    scanned: usize,
    saved: usize,
    skipped: usize,
    failed: usize,
}

impl WarehouseSyncState {
    fn emit(&self, stage: &str, latest_item: Option<WarehouseLogItem>, error: Option<String>) -> WarehouseSyncProgress {
        let payload = WarehouseSyncProgress {
            request_id: self.opts.request_id.clone(),
            stage: stage.to_string(),
            scanned: self.scanned,
            max_scan: self.opts.max_scan,
            saved: self.saved,
            target_count: self.opts.target_count,
            skipped: self.skipped,
            failed: self.failed,
            elapsed_ms: self.started.elapsed().as_millis() as u64,
            latest_item,
            error,
        };
        (self.emitter)("warehouse:progress", &payload);
        payload
    }

    fn filter_candidates(&mut self, batch: Vec<BookSource>) -> Vec<BookSource> {
        let mut out = Vec::new();
        for src in batch {
            if !self.seen_candidate_urls.insert(src.book_source_url.clone()) {
                continue;
            }
            if let Some(reason) = should_skip_candidate(&src, &self.existing_urls, self.opts.verify_toc) {
                self.skipped += 1;
                self.emit(
                    "probing",
                    Some(WarehouseLogItem {
                        name: src.book_source_name,
                        url: src.book_source_url,
                        status: "skipped".into(),
                        detail: reason,
                    }),
                    None,
                );
                continue;
            }
            if self.opts.use_blacklist {
                if let Ok(Some(reason)) = self.db.is_source_blacklisted(&src.book_source_url) {
                    self.skipped += 1;
                    self.emit(
                        "probing",
                        Some(WarehouseLogItem {
                            name: src.book_source_name,
                            url: src.book_source_url,
                            status: "skipped".into(),
                            detail: format!("24h 黑名单跳过: {reason}"),
                        }),
                        None,
                    );
                    continue;
                }
            }
            out.push(src);
        }
        out
    }

    async fn validate_batch(
        &mut self,
        batch: Vec<BookSource>,
        #[cfg(feature = "legado-core")] session: &crate::legado::crawler::ValidationSession,
        #[cfg(not(feature = "legado-core"))] session: &crate::crawler::ValidationSession,
        deadline: Instant,
        is_cancelled: &(impl Fn() -> bool + Send + Sync),
        cancel_notify: &Arc<Notify>,
    ) {
        let tasks = batch
            .into_iter()
            .map(|src_clone| {
                let probe = self.probe_client.clone();
                let kw = self.opts.keyword.clone();
                let verify_toc = self.opts.verify_toc;
                let sess = session.clone();
                let src_for_fut = src_clone.clone();
                let fut = async move {
                    let health = crate::commands::probe_single_source(&probe, &src_for_fut).await;
                    if !health.is_alive {
                        return Err(health.error.unwrap_or_else(|| "站点探测失败".into()));
                    }
                    sess.validate_source(&src_for_fut, &kw, verify_toc).await
                };
                (src_clone, fut)
            })
            .collect();

        self.run_validation_futures(tasks, deadline, is_cancelled, cancel_notify)
            .await;
    }

    async fn run_validation_futures<Fut>(
        &mut self,
        items: Vec<(BookSource, Fut)>,
        deadline: Instant,
        is_cancelled: &(impl Fn() -> bool + Send + Sync),
        cancel_notify: &Arc<Notify>,
    ) where
        Fut: std::future::Future<Output = Result<(usize, Option<usize>), String>> + Send + 'static,
    {
        let mut handles: Vec<tokio::task::JoinHandle<(BookSource, Result<(usize, Option<usize>), String>)>> = items
            .into_iter()
            .map(|(src, fut)| tokio::spawn(async move { (src, fut.await) }))
            .collect();

        enum WaitStep<T> {
            Completed(T),
            Interrupted,
        }

        let mut idx = 0;
        while idx < handles.len() {
            let notified = cancel_notify.notified();
            tokio::pin!(notified);
            let sleep = tokio::time::sleep_until(tokio::time::Instant::from_std(deadline));
            tokio::pin!(sleep);
            if is_cancelled() || Instant::now() >= deadline {
                for h in &handles[idx..] {
                    h.abort();
                }
                break;
            }

            let step = tokio::select! {
                joined = &mut handles[idx] => WaitStep::Completed(joined.ok()),
                _ = &mut notified => WaitStep::Interrupted,
                _ = &mut sleep => WaitStep::Interrupted,
            };

            // 停止或超时发生时：包含当前正在等待的 handles[idx] 在内全部中止，确保不残留后台占用与延迟提交。
            match step {
                WaitStep::Interrupted => {
                    for h in &handles[idx..] {
                        h.abort();
                    }
                    break;
                }
                WaitStep::Completed(outcome_opt) => {
                    idx += 1;
                    if is_cancelled() || Instant::now() >= deadline {
                        for h in &handles[idx..] {
                            h.abort();
                        }
                        break;
                    }
                    if let Some((src, outcome)) = outcome_opt {
                        self.apply_validation_outcome(src, outcome, is_cancelled, deadline);
                    }
                }
            }
        }
    }

    fn apply_validation_outcome(
        &mut self,
        src: BookSource,
        outcome: Result<(usize, Option<usize>), String>,
        is_cancelled: &(impl Fn() -> bool + Send + Sync),
        deadline: Instant,
    ) {
        if is_cancelled() || Instant::now() >= deadline {
            return;
        }
        self.scanned += 1;
        match outcome {
            Ok((hits, chapters)) => {
                if self.saved >= self.opts.target_count {
                    self.skipped += 1;
                    return;
                }
                if self.existing_urls.insert(src.book_source_url.clone()) {
                    if let Err(e) = self.db.save_book_source(&src) {
                        self.failed += 1;
                        self.emit(
                            "probing",
                            Some(WarehouseLogItem {
                                name: src.book_source_name,
                                url: src.book_source_url,
                                status: "failed".into(),
                                detail: format!("入库失败: {e}"),
                            }),
                            None,
                        );
                        return;
                    }
                    self.saved += 1;
                    let detail = match chapters {
                        Some(ch) => format!("搜到 {hits} 条 · 目录 {ch} 章"),
                        None => format!("搜到 {hits} 条"),
                    };
                    self.emit(
                        "probing",
                        Some(WarehouseLogItem {
                            name: src.book_source_name,
                            url: src.book_source_url,
                            status: "saved".into(),
                            detail,
                        }),
                        None,
                    );
                }
            }
            Err(err) => {
                self.failed += 1;
                if self.opts.use_blacklist {
                    let _ = self.db.mark_source_blacklisted(
                        &src.book_source_url,
                        &err,
                        BLACKLIST_TTL_SECS,
                    );
                }
                self.emit(
                    "probing",
                    Some(WarehouseLogItem {
                        name: src.book_source_name,
                        url: src.book_source_url,
                        status: "failed".into(),
                        detail: err,
                    }),
                    None,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub async fn run_warehouse_sync(
    app: AppHandle,
    db: Database,
    #[cfg(feature = "legado-core")] crawler: crate::legado::crawler::Crawler,
    #[cfg(not(feature = "legado-core"))] crawler: crate::crawler::Crawler,
    active_warehouse_id: Arc<Mutex<String>>,
    cancel_notify: Arc<Notify>,
    raw_options: WarehouseSyncOptions,
) -> Result<WarehouseSyncProgress, String> {
    let opts = NormalizedWarehouseOptions::from_raw(raw_options);
    let started = Instant::now();
    let deadline = started + Duration::from_secs(opts.timeout_secs);
    let is_cancelled = || *active_warehouse_id.lock().unwrap() != opts.request_id;

    let warehouse_client = build_warehouse_client()?;
    let probe_client = build_public_client(Duration::from_millis(3500), false)
        .map_err(|e| format!("初始化探活客户端失败: {e}"))?;

    let existing_urls: HashSet<String> = db
        .get_book_sources()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|s| s.book_source_url)
        .collect();

    let session = crawler.new_validation_session()?;
    let app_for_emit = app.clone();
    let mut state = WarehouseSyncState {
        emitter: Arc::new(move |event, payload| {
            let _ = app_for_emit.emit(event, payload);
        }),
        db,
        probe_client,
        opts: opts.clone(),
        started,
        existing_urls,
        seen_candidate_urls: HashSet::new(),
        scanned: 0,
        saved: 0,
        skipped: 0,
        failed: 0,
    };

    state.emit("fetching_list", None, None);

    if opts.mode == "single" {
        let mut fetched_entries = 0usize;
        'single_loop: for page in 1..=MAX_SINGLE_LIST_PAGES {
            if is_cancelled()
                || Instant::now() >= deadline
                || state.saved >= opts.target_count
                || state.scanned >= opts.max_scan
                || fetched_entries >= opts.max_scan * 2
            {
                break;
            }
            let page_url = if page == 1 {
                YCK_SINGLE_LIST_URL.to_string()
            } else {
                format!("{YCK_SINGLE_LIST_URL}?page={page}")
            };
            let Some(page_res) = run_cancellable_until(
                fetch_warehouse_text(&warehouse_client, &page_url),
                deadline,
                &is_cancelled,
                &cancel_notify,
            )
            .await
            else {
                break;
            };
            let html = match page_res {
                Ok(h) => h,
                Err(e) => {
                    if page == 1 {
                        session.shutdown().await;
                        return Err(e);
                    }
                    break;
                }
            };
            let entries = parse_yckceo_list_entries(&html, "shuyuan");
            if entries.is_empty() {
                break;
            }
            let mut page_entries = Vec::new();
            for entry in entries {
                if !looks_non_novel_title(&entry.title) {
                    page_entries.push(entry);
                } else {
                    state.skipped += 1;
                    state.emit(
                        "fetching_list",
                        Some(WarehouseLogItem {
                            name: entry.title,
                            url: entry.json_url,
                            status: "skipped".into(),
                            detail: "非小说/敏感条目，跳过拉取".into(),
                        }),
                        None,
                    );
                }
            }

            // 按 4 条并发拉取 JSON 并立即校验，无需等全部单源下载完才开始入库。
            for entry_chunk in page_entries.chunks(4) {
                if is_cancelled()
                    || Instant::now() >= deadline
                    || state.saved >= opts.target_count
                    || state.scanned >= opts.max_scan
                {
                    break 'single_loop;
                }
                fetched_entries += entry_chunk.len();
                let fetch_futs: Vec<_> = entry_chunk
                    .iter()
                    .map(|entry| {
                        let client = warehouse_client.clone();
                        let entry = entry.clone();
                        async move {
                            let res = fetch_warehouse_text(&client, &entry.json_url)
                                .await
                                .and_then(|text| parse_sources_json_text(&text));
                            (entry, res)
                        }
                    })
                    .collect();
                let Some(fetched) = run_cancellable_until(
                    futures_batch(fetch_futs),
                    deadline,
                    &is_cancelled,
                    &cancel_notify,
                )
                .await
                else {
                    break 'single_loop;
                };
                let mut batch_sources = Vec::new();
                for (entry, res) in fetched {
                    match res {
                        Ok(list) => batch_sources.extend(list),
                        Err(e) => {
                            state.failed += 1;
                            state.emit(
                                "fetching_list",
                                Some(WarehouseLogItem {
                                    name: entry.title,
                                    url: entry.json_url,
                                    status: "failed".into(),
                                    detail: e,
                                }),
                                None,
                            );
                        }
                    }
                }
                let ready = state.filter_candidates(batch_sources);
                let take_n = ready.len().min(opts.max_scan.saturating_sub(state.scanned));
                if take_n > 0 {
                    state
                        .validate_batch(
                            ready.into_iter().take(take_n).collect(),
                            &session,
                            deadline,
                            &is_cancelled,
                            &cancel_notify,
                        )
                        .await;
                }
            }
        }
    } else {
        let target_json = opts
            .source_url
            .clone()
            .ok_or_else(|| "请选择或输入源合集 JSON 地址".to_string())?;
        if let Some(fetch_res) = run_cancellable_until(
            fetch_warehouse_text(&warehouse_client, &target_json),
            deadline,
            &is_cancelled,
            &cancel_notify,
        )
        .await
        {
            let text = match fetch_res {
                Ok(text) => text,
                Err(e) => {
                    session.shutdown().await;
                    return Err(e);
                }
            };
            let list = match parse_sources_json_text(&text) {
                Ok(list) => list,
                Err(e) => {
                    session.shutdown().await;
                    return Err(e);
                }
            };
            let filtered: Vec<BookSource> = state
                .filter_candidates(list)
                .into_iter()
                .take(opts.max_scan)
                .collect();

            for chunk in filtered.chunks(4) {
                if is_cancelled() || Instant::now() >= deadline || state.saved >= opts.target_count {
                    break;
                }
                state
                    .validate_batch(chunk.to_vec(), &session, deadline, &is_cancelled, &cancel_notify)
                    .await;
            }
        }
    }

    session.shutdown().await;

    let final_stage = if is_cancelled() { "cancelled" } else { "done" };
    let notice = if Instant::now() >= deadline && state.saved < opts.target_count {
        Some(format!(
            "达到 {} 秒时间上限，已保留 {} 个有效书源",
            opts.timeout_secs, state.saved
        ))
    } else {
        None
    };
    let summary = state.emit(final_stage, None, notice);
    let _ = app.emit("warehouse:end", &summary);
    Ok(summary)
}

async fn run_cancellable_until<Fut, T>(
    fut: Fut,
    deadline: Instant,
    is_cancelled: &(impl Fn() -> bool + Send + Sync),
    cancel_notify: &Arc<Notify>,
) -> Option<T>
where
    Fut: std::future::Future<Output = T>,
{
    tokio::pin!(fut);
    loop {
        if is_cancelled() || Instant::now() >= deadline {
            return None;
        }
        let notified = cancel_notify.notified();
        tokio::pin!(notified);
        let sleep = tokio::time::sleep_until(tokio::time::Instant::from_std(deadline));
        tokio::pin!(sleep);
        tokio::select! {
            biased;
            _ = &mut notified => continue,
            _ = &mut sleep => return None,
            res = &mut fut => {
                return if is_cancelled() || Instant::now() >= deadline {
                    None
                } else {
                    Some(res)
                };
            }
        }
    }
}

async fn futures_batch<F, T>(futs: Vec<F>) -> Vec<T>
where
    F: std::future::Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    struct AbortOnDrop(Vec<tokio::task::AbortHandle>);
    impl Drop for AbortOnDrop {
        fn drop(&mut self) {
            for handle in &self.0 {
                handle.abort();
            }
        }
    }

    let handles: Vec<_> = futs.into_iter().map(tokio::spawn).collect();
    let _abort_guard = AbortOnDrop(handles.iter().map(|h| h.abort_handle()).collect());
    let mut out = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(v) = h.await {
            out.push(v);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_yckceo_single_and_collection_lists() {
        let single_html = r#"
        <div class="layui-card-body">
          <h2><a href="/yuedu/shuyuan/content/id/8168.html">📖蔓延书城 &middot; 测试</a></h2>
          <p class="m-right" style="top: 3px;">8小时前</p>
          <h2><a href="/yuedu/shuyuan/content/id/8168.html">重复项应忽略</a></h2>
          <p class="m-right" style="top: 3px;">8小时前</p>
        </div>"#;
        let single = parse_yckceo_list_entries(single_html, "shuyuan");
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].id, "8168");
        assert_eq!(single[0].title, "📖蔓延书城 · 测试");
        assert_eq!(single[0].json_url, "https://www.yckceo.com/yuedu/shuyuan/json/id/8168.json");
        assert_eq!(single[0].time_label, "8小时前");

        let col_html = r#"<h2><a href="/yuedu/shuyuans/content/id/1340.html">自用合集</a></h2><p class="m-right">1天前</p>"#;
        let cols = parse_yckceo_list_entries(col_html, "shuyuans");
        assert_eq!(cols.len(), 1);
        assert_eq!(cols[0].json_url, "https://www.yckceo.com/yuedu/shuyuans/json/id/1340.json");
    }

    #[test]
    fn candidate_pre_filter_blocks_invalid_existing_and_non_novel_sources() {
        let existing = HashSet::from(["https://existing.test".to_string()]);
        let valid: BookSource = serde_json::from_value(serde_json::json!({
            "bookSourceName": "正常小说",
            "bookSourceUrl": "https://good.test",
            "bookSourceType": 0,
            "enabled": true,
            "searchUrl": "/search?q={{key}}",
            "ruleSearch": { "bookList": ".item", "name": "a@text", "bookUrl": "a@href" },
            "ruleToc": { "chapterList": ".ch a", "chapterName": "text" },
            "ruleContent": { "content": "#content@html" }
        })).unwrap();
        assert_eq!(should_skip_candidate(&valid, &existing, true), None);

        let mut dup = valid.clone();
        dup.book_source_url = "https://existing.test".into();
        assert_eq!(should_skip_candidate(&dup, &existing, true).as_deref(), Some("已在本地书源中"));

        let mut bad_header = valid.clone();
        bad_header.header = Some("Mozilla/5.0 bare string".into());
        assert_eq!(should_skip_candidate(&bad_header, &existing, true).as_deref(), Some("请求头非有效 JSON 对象"));

        let mut adult = valid.clone();
        adult.book_source_name = "测试🔞源".into();
        assert_eq!(should_skip_candidate(&adult, &existing, true).as_deref(), Some("疑似非小说/敏感源，跳过"));

        let mut no_toc = valid.clone();
        no_toc.rule_toc = None;
        assert_eq!(should_skip_candidate(&no_toc, &existing, true).as_deref(), Some("缺少目录规则"));
        assert_eq!(should_skip_candidate(&no_toc, &existing, false), None);
    }

    #[test]
    fn parses_various_book_source_json_containers() {
        let arr = parse_sources_json_text(r#"[{"bookSourceName":"A","bookSourceUrl":"https://a.test"}]"#).unwrap();
        assert_eq!(arr.len(), 1);
        let wrapped = parse_sources_json_text(r#"{"bookSources":[{"bookSourceName":"B","bookSourceUrl":"https://b.test"}]}"#).unwrap();
        assert_eq!(wrapped[0].book_source_name, "B");
    }

    #[test]
    fn imports_numeric_string_update_time_and_reports_all_invalid_sources() {
        let sources = parse_sources_json_text(r#"[
            {"bookSourceName":"坏书源","bookSourceUrl":"https://bad.test","lastUpdateTime":"oops"},
            {"bookSourceName":"®️爱丽丝书屋","bookSourceUrl":"https://www.alicesw.com","lastUpdateTime":"1796012216638"},
            {"bookSourceName":"数字时间","bookSourceUrl":"https://example.test","lastUpdateTime":1796012216638}
        ]"#).unwrap();
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].book_source_name, "®️爱丽丝书屋");
        assert_eq!(sources[0].last_update_time, Some(1796012216638));
        assert_eq!(sources[1].last_update_time, sources[0].last_update_time);

        let error = parse_sources_json_text(r#"[
            {"bookSourceName":"坏书源","bookSourceUrl":"https://bad.test","lastUpdateTime":"oops"}
        ]"#).unwrap_err();
        assert!(error.contains("lastUpdateTime"), "{error}");
        assert!(parse_sources_json_text("[]").is_err());
    }

    #[tokio::test]
    async fn delayed_batch_does_not_save_or_blacklist_after_cancel_or_deadline() {
        let db = Database::new_in_memory().unwrap();
        let events = Arc::new(Mutex::new(Vec::<WarehouseSyncProgress>::new()));
        let events_sink = events.clone();
        let opts = NormalizedWarehouseOptions::from_raw(WarehouseSyncOptions {
            request_id: "wh-cancel-test".into(),
            mode: "collection".into(),
            source_url: Some("https://collection.test/list.json".into()),
            keyword: Some("诡秘之主".into()),
            target_count: Some(5),
            max_scan: Some(10),
            timeout_secs: Some(30),
            verify_toc: Some(true),
            use_blacklist: Some(true),
        });
        let mut state = WarehouseSyncState {
            emitter: Arc::new(move |_, payload| {
                events_sink.lock().unwrap().push(payload.clone());
            }),
            db: db.clone(),
            probe_client: build_public_client(Duration::from_secs(2), false).unwrap(),
            opts,
            started: Instant::now(),
            existing_urls: HashSet::new(),
            seen_candidate_urls: HashSet::new(),
            scanned: 0,
            saved: 0,
            skipped: 0,
            failed: 0,
        };

        let good_src = BookSource {
            book_source_url: "https://slow-good.test".into(),
            book_source_name: "慢速成功源".into(),
            ..Default::default()
        };
        let bad_src = BookSource {
            book_source_url: "https://slow-bad.test".into(),
            book_source_name: "慢速失败源".into(),
            ..Default::default()
        };

        let active_tasks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        struct ActiveGuard(Arc<std::sync::atomic::AtomicUsize>);
        impl Drop for ActiveGuard {
            fn drop(&mut self) {
                self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            }
        }

        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancelled_flag = cancelled.clone();
        let notify = Arc::new(Notify::new());
        let notify_trigger = notify.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            cancelled_flag.store(true, std::sync::atomic::Ordering::SeqCst);
            notify_trigger.notify_waiters();
        });

        let a1 = active_tasks.clone();
        let a2 = active_tasks.clone();
        let tasks = vec![
            (good_src, Box::pin(async move {
                a1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _g = ActiveGuard(a1);
                tokio::time::sleep(Duration::from_millis(250)).await;
                Ok((3usize, Some(10usize)))
            }) as std::pin::Pin<Box<dyn std::future::Future<Output = Result<(usize, Option<usize>), String>> + Send>>),
            (bad_src, Box::pin(async move {
                a2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _g = ActiveGuard(a2);
                tokio::time::sleep(Duration::from_millis(250)).await;
                Err("失败应被忽略".into())
            })),
        ];

        state
            .run_validation_futures(
                tasks,
                Instant::now() + Duration::from_secs(5),
                &|| cancelled.load(std::sync::atomic::Ordering::SeqCst),
                &notify,
            )
            .await;

        tokio::task::yield_now().await;
        assert_eq!(active_tasks.load(std::sync::atomic::Ordering::SeqCst), 0, "正在等待的任务与后续在途任务都必须被取消并释放");
        assert!(db.get_book_sources().unwrap().is_empty(), "取消后的在途批量任务不得写入有效书源");
        assert_eq!(db.get_blacklist_count().unwrap(), 0, "取消后的在途批量任务不得写入 24h 黑名单");
        assert!(events.lock().unwrap().is_empty());

        // 同理验证到达超时 deadline 后直接忽略延迟完成的成功/失败条目
        let late_tasks = vec![
            (
                BookSource {
                    book_source_url: "https://deadline-late.test".into(),
                    book_source_name: "超时源".into(),
                    ..Default::default()
                },
                Box::pin(async {
                    tokio::time::sleep(Duration::from_millis(120)).await;
                    Ok((1usize, None))
                }) as std::pin::Pin<Box<dyn std::future::Future<Output = Result<(usize, Option<usize>), String>> + Send>>,
            ),
        ];
        state
            .run_validation_futures(
                late_tasks,
                Instant::now() + Duration::from_millis(15),
                &|| false,
                &Arc::new(Notify::new()),
            )
            .await;
        assert!(db.get_book_sources().unwrap().is_empty());
        assert_eq!(db.get_blacklist_count().unwrap(), 0);
    }

    #[tokio::test]
    async fn run_cancellable_until_and_futures_batch_abort_promptly_on_cancel() {
        let active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        struct DropCounter(Arc<std::sync::atomic::AtomicUsize>);
        impl Drop for DropCounter {
            fn drop(&mut self) {
                self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            }
        }

        let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let notify = Arc::new(Notify::new());
        let deadline = Instant::now() + Duration::from_secs(5);

        let futs: Vec<_> = (0..3)
            .map(|_| {
                let active_c = active.clone();
                async move {
                    active_c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let _guard = DropCounter(active_c);
                    std::future::pending::<Result<String, String>>().await
                }
            })
            .collect();

        let cancelled_c = cancelled.clone();
        let notify_c = notify.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(25)).await;
            cancelled_c.store(true, std::sync::atomic::Ordering::SeqCst);
            notify_c.notify_waiters();
        });

        let result = tokio::time::timeout(
            Duration::from_millis(300),
            run_cancellable_until(
                futures_batch(futs),
                deadline,
                &|| cancelled.load(std::sync::atomic::Ordering::SeqCst),
                &notify,
            ),
        )
        .await
        .expect("列表或批量 JSON 下载取消后应立即退出，不得等到超时");
        assert!(result.is_none());
        tokio::task::yield_now().await;
        assert_eq!(active.load(std::sync::atomic::Ordering::SeqCst), 0, "取消后所有在途批量下载任务必须被立即中止释放");
    }
}
