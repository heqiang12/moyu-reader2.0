use super::{host::Host, transport::Legado};
use crate::{db::Database, network::NetworkClient, types::{BookChapter, BookSource, ExploreKind, RuleContext, SearchBook}};
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::Arc};
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct Crawler {
    db: Database,
    engine_template: Legado,
    host: Host,
    interactive_engine: Arc<Mutex<Legado>>,
    search_engines: Arc<Vec<Mutex<Legado>>>,
    search_slots: Arc<tokio::sync::mpsc::Sender<usize>>,
    search_receiver: Arc<Mutex<tokio::sync::mpsc::Receiver<usize>>>,
    last_source_completed: Arc<std::sync::Mutex<std::collections::HashMap<String, tokio::time::Instant>>>,
}

fn variables(value: &Value) -> Result<BTreeMap<String, String>, String> {
    match value.get("variable").and_then(Value::as_str) {
        Some(raw) => serde_json::from_str(raw).map_err(|e| format!("核心变量无效: {e}")),
        None => Ok(BTreeMap::new()),
    }
}

fn source_json(source: &BookSource) -> Result<Value, String> {
    let mut raw = serde_json::to_value(source).map_err(|e| e.to_string())?;
    for (alias, field, rule) in [
        ("searchRule", "ruleSearch", serde_json::to_value(source.get_rule_search())),
        ("exploreRule", "ruleExplore", serde_json::to_value(source.get_rule_explore())),
        ("bookInfoRule", "ruleBookInfo", serde_json::to_value(source.get_rule_book_info())),
        ("tocRule", "ruleToc", serde_json::to_value(source.get_rule_toc())),
        ("contentRule", "ruleContent", serde_json::to_value(source.get_rule_content())),
    ] {
        raw.as_object_mut().unwrap().remove(alias);
        raw[field] = rule.map_err(|e| e.to_string())?;
    }
    Ok(raw)
}

fn clean_legado_error(err: &str) -> String {
    let err_str = err.trim();
    if err_str.contains("error sending request for url")
        || err_str.contains("dns error")
        || err_str.contains("Connection refused")
        || err_str.contains("timed out")
        || err_str.contains("operation timed out")
        || err_str.contains("connection closed")
        || err_str.contains("reset by peer")
        || err_str.contains("unexpected end of")
        || err_str.contains("请求响应超时")
    {
        return "书源站点网络连接超时或无法访问，该书源可能已失效".to_string();
    }
    if err_str.contains("遭遇网站反爬拦截") {
        return "该书源遇到网站安全拦截（Cloudflare/反爬盾），无法直接访问".to_string();
    }
    if let Some(pos) = err_str.find("Legado宿主调用失败: ") {
        let msg = &err_str[pos + "Legado宿主调用失败: ".len()..];
        return clean_legado_error(msg);
    }
    if err_str.contains("java.lang.") || err_str.contains("org.mozilla.javascript.") {
        if let Some(pos) = err_str.rfind(": ") {
            return clean_legado_error(&err_str[pos + 2..]);
        }
    }
    if err_str.starts_with("canceled due to ") {
        let msg = &err_str["canceled due to ".len()..];
        return clean_legado_error(msg);
    }
    if let Some((_, rest)) = err_str.split_once("ConcurrentException: ") {
        return clean_legado_error(rest);
    }
    err_str.to_string()
}

fn parse_concurrent_wait_ms(err: &str) -> Option<u64> {
    let (_, after) = err.split_once("根据并发率还需等待")?;
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u64>().ok()
}

fn source_rate_interval_ms(source: &BookSource) -> Option<u64> {
    let raw = source.extra.get("concurrentRate").and_then(Value::as_str)?.trim();
    if raw.is_empty() {
        return None;
    }
    let ms_part = raw.rsplit_once('/').map_or(raw, |(_, ms)| ms).trim();
    ms_part.parse::<u64>().ok().filter(|&ms| ms > 0)
}

const LEGADO_RATE_WAIT_BUDGET: std::time::Duration = std::time::Duration::from_secs(14);

impl Crawler {
    pub fn new(db: Database, client: NetworkClient, engine: Legado) -> Result<Self, String> {
        Self::new_with_concurrency(db, client, engine, 12)
    }

    fn new_with_concurrency(db: Database, client: NetworkClient, engine: Legado, concurrency: usize) -> Result<Self, String> {
        let interactive_engine = Arc::new(Mutex::new(engine.clone()));
        let concurrency = concurrency.max(1);
        let (tx, rx) = tokio::sync::mpsc::channel(concurrency);
        let mut search_engines = Vec::with_capacity(concurrency);
        for i in 0..concurrency {
            search_engines.push(Mutex::new(engine.clone()));
            let _ = tx.try_send(i);
        }
        Ok(Self {
            host: Host::new(db.clone(), client)?,
            db,
            engine_template: engine,
            interactive_engine,
            search_engines: Arc::new(search_engines),
            search_slots: Arc::new(tx),
            search_receiver: Arc::new(Mutex::new(rx)),
            last_source_completed: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        })
    }

    /// 创建运行在临时内存数据库、独立 Cookie 与严格公网网络策略上的书源验证会话。
    pub fn new_validation_session(&self) -> Result<ValidationSession, String> {
        let mem_db = Database::new_in_memory().map_err(|e| format!("初始化验证内存库失败: {e}"))?;
        let isolated_network = NetworkClient::new_public_only().map_err(|e| format!("初始化验证网络失败: {e}"))?;
        let crawler = Self::new_with_concurrency(mem_db, isolated_network, self.engine_template.clone(), 4)?;
        Ok(ValidationSession { crawler })
    }

    async fn call(&self, engine: &mut Legado, source: &BookSource, mut request: Value) -> Result<Value, String> {
        let cache_key = format!("sourceVariable_{}", source.book_source_url);
        if self.db.get_host_cache(&source.book_source_url, &cache_key, "text").map_err(|e| e.to_string())?.is_none() {
            let legacy = self.db.get_rule_context(&source.book_source_url, "", "").map_err(|e| e.to_string())?;
            let initial = if !legacy.variables.is_empty() { Some(serde_json::to_string(&legacy.variables).map_err(|e| e.to_string())?) } else { source.variable.clone() };
            if let Some(value) = initial { self.db.put_host_cache(&source.book_source_url, &cache_key, "text", &value, 0)?; }
        }
        request["source"] = source_json(source)?;
        engine.request_with_host(request, |callback| self.host.call(&source.book_source_url, callback)).await
    }

    async fn call_honoring_rate_limit(
        &self,
        engine: &mut Legado,
        source: &BookSource,
        request: Value,
        deadline: tokio::time::Instant,
        mut cancel_rx: Option<&mut tokio::sync::watch::Receiver<bool>>,
    ) -> Result<Value, String> {
        for attempt in 0..8 {
            if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
                return Err("搜索已取消".into());
            }
            match self.call(engine, source, request.clone()).await {
                Ok(val) => {
                    self.last_source_completed
                        .lock()
                        .unwrap()
                        .insert(source.book_source_url.clone(), tokio::time::Instant::now());
                    return Ok(val);
                }
                Err(err) => {
                    let Some(wait_ms) = parse_concurrent_wait_ms(&err) else {
                        return Err(err);
                    };
                    if attempt == 7 {
                        return Err(err);
                    }
                    // 同时兼顾 JVM 启动计时与上次真实响应完成时间，避免冷启动开销导致服务端实际请求间隔不足。
                    let mut wait = std::time::Duration::from_millis(wait_ms.saturating_add(30));
                    if let Some(interval_ms) = source_rate_interval_ms(source) {
                        if let Some(prev_done) = self
                            .last_source_completed
                            .lock()
                            .unwrap()
                            .get(&source.book_source_url)
                            .copied()
                        {
                            let full_interval = std::time::Duration::from_millis(interval_ms.saturating_add(30));
                            let elapsed = tokio::time::Instant::now().saturating_duration_since(prev_done);
                            if full_interval > elapsed {
                                wait = wait.max(full_interval - elapsed);
                            }
                        }
                    }
                    let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                    if wait > remaining {
                        return Err(err);
                    }
                    if let Some(rx) = cancel_rx.as_deref_mut() {
                        tokio::select! {
                            _ = tokio::time::sleep(wait) => {},
                            _ = rx.wait_for(|&c| c) => return Err("搜索已取消".into()),
                        }
                    } else {
                        tokio::time::sleep(wait).await;
                    }
                }
            }
        }
        unreachable!()
    }

    fn source(&self, book_url: &str, source_url: Option<&str>) -> Result<BookSource, String> {
        let source = match source_url {
            Some(url) => url.to_string(),
            None => self.db.get_book(book_url).map_err(|e| e.to_string())?.ok_or("未找到书籍且未指定书源")?.origin,
        };
        self.db.get_book_source(&source).map_err(|e| e.to_string())?.ok_or("未找到对应书源".into())
    }

    fn book(&self, source: &BookSource, url: &str) -> Result<Value, String> {
        let context = self.db.get_rule_context(&source.book_source_url, url, "").map_err(|e| e.to_string())?;
        let shelf = self.db.get_book(url).map_err(|e| e.to_string())?;
        let book = context.book.unwrap_or_else(|| SearchBook {
            book_url: url.into(), name: shelf.as_ref().map(|b| b.name.clone()).unwrap_or_default(),
            author: shelf.as_ref().map(|b| b.author.clone()).unwrap_or_default(),
            origin: source.book_source_url.clone(), origin_name: Some(source.book_source_name.clone()), ..Default::default()
        });
        let mut raw = serde_json::to_value(book).map_err(|e| e.to_string())?;
        raw["variable"] = json!(serde_json::to_string(&context.variables).map_err(|e| e.to_string())?);
        // Gson bypasses Kotlin non-null defaults when a JSON member explicitly contains null.
        if !raw.get("tocUrl").is_some_and(Value::is_string) { raw["tocUrl"] = json!(""); }
        Ok(raw)
    }

    fn book_context(source: &BookSource, raw: &Value) -> Result<(String, String, RuleContext), String> {
        let book: SearchBook = serde_json::from_value(raw.clone()).map_err(|e| format!("核心书籍无效: {e}"))?;
        if book.origin != source.book_source_url || book.book_url.trim().is_empty() || book.name.trim().is_empty() { return Err("核心书籍归属或名称无效".into()); }
        Ok((book.book_url.clone(), String::new(), RuleContext { variables: variables(raw)?, book: Some(book) }))
    }

    fn save_books(&self, source: &BookSource, raw: &Value) -> Result<Vec<SearchBook>, String> {
        let contexts: Vec<_> = raw.as_array().ok_or("核心搜索/发现结果无效")?.iter()
            .map(|raw| Self::book_context(source, raw)).collect::<Result<_, _>>()?;
        self.db.save_core_result(source, &contexts, None, None).map_err(|e| format!("书源已变更或核心结果保存失败，未保存本页: {e}"))?;
        Ok(contexts.into_iter().map(|(_, _, context)| context.book.unwrap()).collect())
    }

    pub async fn search_single_source(&self, source: &BookSource, keyword: &str) -> Result<Vec<SearchBook>, String> {
        let (_tx, mut cancel_rx) = tokio::sync::watch::channel(false);
        self.search_single_source_cancellable(source, keyword, &mut cancel_rx).await
    }

    pub async fn search_single_source_cancellable(
        &self,
        source: &BookSource,
        keyword: &str,
        cancel_rx: &mut tokio::sync::watch::Receiver<bool>,
    ) -> Result<Vec<SearchBook>, String> {
        if *cancel_rx.borrow() {
            return Err("搜索已取消".into());
        }
        // 等待获取空闲搜索引擎实例；取消到达时立即退出释放等待。
        let slot = {
            let mut rx = self.search_receiver.lock().await;
            tokio::select! {
                recv = rx.recv() => recv.ok_or("搜索引擎池已关闭")?,
                _ = cancel_rx.wait_for(|&c| c) => return Err("搜索已取消".into()),
            }
        };

        struct SlotGuard<'a> {
            slot: usize,
            sender: &'a tokio::sync::mpsc::Sender<usize>,
            active: bool,
        }
        impl<'a> Drop for SlotGuard<'a> {
            fn drop(&mut self) {
                if self.active {
                    let _ = self.sender.try_send(self.slot);
                }
            }
        }
        let guard = SlotGuard {
            slot,
            sender: &self.search_slots,
            active: true,
        };

        let result = {
            let mut engine = self.search_engines[guard.slot].lock().await;
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(16);
            let mut cancel_for_rate = cancel_rx.clone();
            let call_fut = self.call_honoring_rate_limit(
                &mut engine,
                source,
                json!({"op":"search","key":keyword,"page":1}),
                deadline,
                Some(&mut cancel_for_rate),
            );
            tokio::select! {
                outcome = tokio::time::timeout(std::time::Duration::from_secs(16), call_fut) => {
                    outcome
                        .map_err(|_| "书源搜索响应超时".to_string())?
                        .map_err(|e| clean_legado_error(&e))?
                }
                _ = cancel_rx.wait_for(|&c| c) => {
                    // drop(call_fut) 会连带触发 kill_on_drop 终止卡死子进程，guard 离开作用域立即归还槽位。
                    return Err("搜索已取消".into());
                }
            }
        };

        if *cancel_rx.borrow() {
            return Err("搜索已取消".into());
        }
        self.save_books(source, &result["result"])
    }

    pub async fn explore_source_kind(&self, source_url: &str, kind_url: &str, page: i32) -> Result<Vec<SearchBook>, String> {
        let source = self.source("", Some(source_url))?;
        let mut engine = self.interactive_engine.lock().await;
        let deadline = tokio::time::Instant::now() + LEGADO_RATE_WAIT_BUDGET;
        let response = self
            .call_honoring_rate_limit(&mut engine, &source, json!({"op":"explore","input":kind_url,"page":page}), deadline, None)
            .await
            .map_err(|e| clean_legado_error(&e))?;
        self.save_books(&source, &response["result"])
    }

    pub async fn get_source_explore_kinds(&self, source_url: &str) -> Result<Vec<ExploreKind>, String> {
        let source = self.source("", Some(source_url))?;
        let mut engine = self.interactive_engine.lock().await;
        let deadline = tokio::time::Instant::now() + LEGADO_RATE_WAIT_BUDGET;
        let result = self
            .call_honoring_rate_limit(&mut engine, &source, json!({"op":"kinds"}), deadline, None)
            .await
            .map_err(|e| clean_legado_error(&e))?;
        serde_json::from_value(result["result"].clone()).map_err(|e| format!("核心发现分类无效: {e}"))
    }

    pub async fn get_chapter_list(&self, book_url: &str, source_url: Option<&str>) -> Result<Vec<BookChapter>, String> {
        self.fetch_chapter_list(book_url, source_url, false).await
    }

    pub async fn refresh_chapter_list(&self, book_url: &str, source_url: Option<&str>) -> Result<Vec<BookChapter>, String> {
        self.fetch_chapter_list(book_url, source_url, true).await
    }

    async fn fetch_chapter_list(&self, book_url: &str, source_url: Option<&str>, force_refresh: bool) -> Result<Vec<BookChapter>, String> {
        if book_url.starts_with("local://") || source_url == Some("local") {
            if !book_url.starts_with("local://") || source_url.is_some_and(|s| s != "local") {
                return Err("本地书籍与书源归属不匹配".into());
            }
            return self.db.get_cached_chapter_list(book_url)
                .map_err(|e| e.to_string())?
                .filter(|list| !list.is_empty())
                .ok_or_else(|| "未找到本地书籍目录".to_string());
        }
        let source = self.source(book_url, source_url)?;
        if !force_refresh && self.db.has_current_chapter_list(book_url, &source.book_source_url).map_err(|e| e.to_string())? {
            if let Some(list) = self
                .db
                .get_cached_chapter_list(book_url)
                .map_err(|e| e.to_string())?
                .filter(|list| list.iter().any(|c| c.is_volume != Some(true)))
            {
                return Ok(list);
            }
        }
        let mut engine = self.interactive_engine.lock().await;
        let deadline = tokio::time::Instant::now() + LEGADO_RATE_WAIT_BUDGET;
        let mut book = self.book(&source, book_url)?;
        if book["tocUrl"].as_str().unwrap_or("").is_empty() {
            book = self
                .call_honoring_rate_limit(&mut engine, &source, json!({"op":"info","book":book}), deadline, None)
                .await
                .map_err(|e| clean_legado_error(&e))?["book"]
                .clone();
        }
        let response = self
            .call_honoring_rate_limit(&mut engine, &source, json!({"op":"toc","book":book}), deadline, None)
            .await
            .map_err(|e| clean_legado_error(&e))?;
        let mut chapters: Vec<BookChapter> = Vec::new();
        for raw in response["result"].as_array().ok_or("核心目录结果无效")? {
            let mut chapter: BookChapter = serde_json::from_value(raw.clone()).map_err(|e| format!("核心章节无效: {e}"))?;
            if chapter.book_url != book_url || chapter.index != chapters.len() as i32 || chapter.title.trim().is_empty() { return Err("核心目录归属、索引或标题无效".into()); }
            chapter.variables = variables(raw)?;
            // Canonical absolute chapter URLs must agree with the existing IPC/cache identity.
            chapter.url = crate::engine::resolve_url(chapter.base_url.as_deref(), &chapter.url);
            chapters.push(chapter);
        }
        if chapters.is_empty() || !chapters.iter().any(|c| c.is_volume != Some(true)) {
            return Err("核心目录不含可读正文章节，未覆盖原缓存".into());
        }
        let context = Self::book_context(&source, &response["book"])?;
        if context.0 != book_url { return Err("核心目录返回的书籍地址已变化，未保存".into()); }
        self.db.save_core_result(&source, &[context], Some((book_url, &chapters)), None).map_err(|e| format!("完整目录保存失败或书源已变更: {e}"))?;
        Ok(chapters)
    }

    pub async fn get_chapter_content(&self, book_url: &str, chapter_url: &str, index: i32, source_url: Option<&str>) -> Result<String, String> {
        if index < 0 { return Err("章节索引不能为负数".into()); }
        if book_url.starts_with("local://") || source_url == Some("local") {
            if !book_url.starts_with("local://") || source_url.is_some_and(|s| s != "local") {
                return Err("本地书籍与书源归属不匹配".into());
            }
            let list = self.get_chapter_list(book_url, Some("local")).await?;
            let chapter = list.iter().find(|c| c.index == index).ok_or("当前完整目录没有该章节")?;
            if chapter.url != chapter_url || chapter.is_volume == Some(true) {
                return Err("请求地址与当前目录章节不一致或为卷名".into());
            }
            if let Some(content) = self.db.get_current_chapter_content(book_url, "local", index, chapter_url).map_err(|e| e.to_string())? {
                return Ok(content);
            }
            return self.db.get_cached_chapter_content(book_url, index)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "未找到本地章节内容".to_string());
        }
        let source = self.source(book_url, source_url)?;
        let list = self.get_chapter_list(book_url, Some(&source.book_source_url)).await?;
        let mut engine = self.interactive_engine.lock().await;
        let latest_source = self.source(book_url, Some(&source.book_source_url))?;
        let latest_hash = crate::db::source_parsing_rule_hash(&latest_source).map_err(|e| e.to_string())?;
        let expected_hash = crate::db::source_parsing_rule_hash(&source).map_err(|e| e.to_string())?;
        if latest_hash != expected_hash {
            return Err("书源规则已变更，请重新加载目录".into());
        }
        let chapter = list.iter().find(|c| c.index == index).ok_or("当前完整目录没有该章节")?;
        if chapter.url != chapter_url || chapter.is_volume == Some(true) { return Err("请求地址与当前目录章节不一致或为卷名".into()); }
        if let Some(content) = self.db.get_current_chapter_content(book_url, &source.book_source_url, index, chapter_url).map_err(|e| e.to_string())?.filter(|s| !s.trim().is_empty()) { return Ok(content); }
        let saved = self.db.get_rule_context(&source.book_source_url, book_url, chapter_url).map_err(|e| e.to_string())?;
        let mut values = chapter.variables.clone();
        values.extend(saved.variables);
        let mut raw = serde_json::to_value(chapter).map_err(|e| e.to_string())?;
        raw["variable"] = json!(serde_json::to_string(&values).map_err(|e| e.to_string())?);
        let deadline = tokio::time::Instant::now() + LEGADO_RATE_WAIT_BUDGET;
        let response = self.call_honoring_rate_limit(&mut engine, &source, json!({
            "op":"content","book":self.book(&source, book_url)?,"chapter":raw,
            "nextChapterUrl":list.iter().find(|c| c.index == index + 1).map(|c| &c.url),
        }), deadline, None).await.map_err(|e| clean_legado_error(&e))?;
        let content = response["result"].as_str().filter(|s| !s.trim().is_empty()).ok_or("核心正文为空，未缓存不完整结果")?.to_string();
        let values = variables(&response["chapter"])?;
        let context = Self::book_context(&source, &response["book"])?;
        if context.0 != book_url { return Err("核心正文返回的书籍地址已变化，未保存".into()); }
        self.db.save_core_result(&source, &[context, (book_url.into(), chapter_url.into(), RuleContext { variables: values, book: None })],
            None, Some((chapter, &content))).map_err(|e| format!("完整正文保存失败或书源已变更: {e}"))?;
        Ok(content)
    }

    pub async fn shutdown(&self) -> Result<(), String> {
        if let Ok(mut engine) = self.interactive_engine.try_lock() {
            let _ = engine.shutdown().await;
        }
        for engine in self.search_engines.iter() {
            if let Ok(mut engine) = engine.try_lock() {
                let _ = engine.shutdown().await;
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct ValidationSession {
    crawler: Crawler,
}

impl ValidationSession {
    pub async fn validate_source(&self, source: &BookSource, keyword: &str, verify_toc: bool) -> Result<(usize, Option<usize>), String> {
        self.crawler.db.save_book_source(source).map_err(|e| format!("写入验证库失败: {e}"))?;
        let hits = self.crawler.search_single_source(source, keyword).await?;
        if hits.is_empty() {
            return Err("未搜到相关书籍".into());
        }
        let picked = hits.iter()
            .find(|b| b.name.trim() == keyword)
            .or_else(|| hits.iter().find(|b| b.name.contains(keyword) || b.author.contains(keyword)))
            .ok_or_else(|| "搜索结果未匹配目标书名".to_string())?;
        if !verify_toc {
            return Ok((hits.len(), None));
        }
        let toc_fut = self.crawler.get_chapter_list(&picked.book_url, Some(&source.book_source_url));
        let chapters = tokio::time::timeout(std::time::Duration::from_secs(16), toc_fut)
            .await
            .map_err(|_| "目录解析超时".to_string())??;
        if chapters.is_empty() {
            return Err("目录章节为空".into());
        }
        Ok((hits.len(), Some(chapters.len())))
    }

    pub async fn shutdown(&self) {
        let _ = self.crawler.shutdown().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_legado_error_formats_host_http_failures() {
        let raw = "canceled due to java.lang.IllegalStateException: Legado宿主调用失败: http: HTTP 请求失败: error sending request for url (https://www.luoxia123.com/guimizhizhu/)";
        assert_eq!(clean_legado_error(raw), "书源站点网络连接超时或无法访问，该书源可能已失效");
        assert_eq!(clean_legado_error("unexpected end of stream"), "书源站点网络连接超时或无法访问，该书源可能已失效");
    }

    #[tokio::test]
    async fn local_txt_books_open_and_read_with_empty_book_sources() {
        let db = Database::new_in_memory().unwrap();
        assert!(db.get_book_sources().unwrap().is_empty());
        let book = db.import_local_txt(
            "本地小说",
            Some("作者甲"),
            "第1章 初入江湖\n清晨山风微凉，故事从这一页展开。\n第2章 暗潮涌动\n第二段正文内容紧随其后。",
        ).unwrap();
        let crawler = Crawler::new(db, NetworkClient::new().unwrap(), Legado::new("missing-java", String::new())).unwrap();
        let chapters = crawler.get_chapter_list(&book.book_url, Some(&book.origin)).await.unwrap();
        assert_eq!(chapters.len(), 2);
        let ch2 = crawler.get_chapter_content(&book.book_url, &chapters[1].url, chapters[1].index, Some(&book.origin)).await.unwrap();
        assert!(ch2.contains("第二段正文内容"));
        assert!(crawler.get_chapter_content(&book.book_url, "local://wrong/1", 1, Some("local")).await.is_err());
        assert!(crawler.get_chapter_list(&book.book_url, Some("https://evil.test")).await.is_err());
    }

    #[tokio::test]
    async fn refresh_chapter_list_preserves_existing_cache_when_network_fails() {
        let db = Database::new_in_memory().unwrap();
        let source = BookSource {
            book_source_url: "https://cache-safe.test".into(),
            book_source_name: "缓存测试源".into(),
            enabled: true,
            ..Default::default()
        };
        db.save_book_source(&source).unwrap();
        let book = SearchBook {
            book_url: "https://cache-safe.test/book/1".into(),
            name: "测试书".into(),
            author: "作者".into(),
            origin: source.book_source_url.clone(),
            ..Default::default()
        };
        db.save_book(&book).unwrap();
        let chapters = vec![BookChapter {
            book_url: book.book_url.clone(),
            url: "https://cache-safe.test/book/1/c1".into(),
            title: "第一章".into(),
            index: 0,
            ..Default::default()
        }];
        db.save_chapter_list(&book.book_url, &source.book_source_url, &chapters).unwrap();
        db.save_chapter_content(&book.book_url, &source.book_source_url, 0, &chapters[0].url, &chapters[0].title, "离线可读正文").unwrap();

        let crawler = Crawler::new(db.clone(), NetworkClient::new().unwrap(), Legado::new("missing-java", String::new())).unwrap();
        assert!(crawler.refresh_chapter_list(&book.book_url, Some(&book.origin)).await.is_err());

        let cached_list = crawler.get_chapter_list(&book.book_url, Some(&book.origin)).await.unwrap();
        assert_eq!(cached_list.len(), 1);
        assert_eq!(
            db.get_current_chapter_content(&book.book_url, &source.book_source_url, 0, &chapters[0].url).unwrap().as_deref(),
            Some("离线可读正文")
        );
    }

    #[test]
    fn validation_session_isolates_cookies_from_production_network() {
        let db = Database::new_in_memory().unwrap();
        let prod_net = NetworkClient::new().unwrap();
        let site = url::Url::parse("https://cookie-iso.test/").unwrap();
        prod_net.set_cookie(&site, "session=prod_secret").unwrap();

        let crawler = Crawler::new(db, prod_net.clone(), Legado::new("missing-java", String::new())).unwrap();
        let session = crawler.new_validation_session().unwrap();
        assert!(session.crawler.host.client().is_public_only());
        assert_eq!(session.crawler.host.client().get_cookie(&site), "");

        session.crawler.host.client().set_cookie(&site, "session=val_temp").unwrap();
        assert_eq!(prod_net.get_cookie(&site), "session=prod_secret");
    }

    #[tokio::test]
    async fn validation_session_blocks_private_host_requests() {
        let db = Database::new_in_memory().unwrap();
        let crawler = Crawler::new(db, NetworkClient::new().unwrap(), Legado::new("missing-java", String::new())).unwrap();
        let session = crawler.new_validation_session().unwrap();
        let err = session.crawler.host.call("http://127.0.0.1:8080", json!({
            "method": "http",
            "args": {
                "url": "http://127.0.0.1:8080/search",
                "method": "GET"
            }
        })).await.unwrap_err();
        assert!(err.contains("安全策略") || err.contains("内网") || err.contains("本地") || err.contains("环回"), "实际错误: {err}");
    }

    #[tokio::test]
    async fn search_cancel_immediately_frees_waiting_slot() {
        let db = Database::new_in_memory().unwrap();
        let crawler = Crawler::new_with_concurrency(db, NetworkClient::new().unwrap(), Legado::new("missing-java", String::new()), 1).unwrap();
        let source = BookSource {
            book_source_url: "https://slot-test.test".into(),
            book_source_name: "槽位测试".into(),
            ..Default::default()
        };

        // 预先占满唯一并发槽位，模拟慢书源阻塞状态
        let occupied = crawler.search_receiver.lock().await.recv().await.unwrap();
        let (tx, mut rx) = tokio::sync::watch::channel(false);
        let c2 = crawler.clone();
        let s2 = source.clone();
        let waiting = tokio::spawn(async move {
            c2.search_single_source_cancellable(&s2, "测试", &mut rx).await
        });
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let _ = tx.send(true);
        let res = tokio::time::timeout(std::time::Duration::from_millis(300), waiting)
            .await
            .expect("等待队列中的搜索应当随取消信号立即退出")
            .unwrap();
        assert_eq!(res.unwrap_err(), "搜索已取消");

        // 归还槽位后新搜索通道依然健康可用
        crawler.search_slots.try_send(occupied).unwrap();
        let mut rx_ok = tokio::sync::watch::channel(false).1;
        let _ = crawler.search_single_source_cancellable(&source, "测试", &mut rx_ok).await;
    }

    #[test]
    fn parse_concurrent_wait_ms_extracts_wait_and_cleans_error() {
        assert_eq!(
            parse_concurrent_wait_ms("io.legado.app.exception.ConcurrentException: 根据并发率还需等待995毫秒才可以访问"),
            Some(995)
        );
        assert_eq!(
            parse_concurrent_wait_ms("canceled due to ConcurrentException: 根据并发率还需等待120毫秒才可以访问"),
            Some(120)
        );
        assert_eq!(parse_concurrent_wait_ms("普通网络错误"), None);
        assert_eq!(
            clean_legado_error("canceled due to io.legado.app.exception.ConcurrentException: 根据并发率还需等待1000毫秒才可以访问"),
            "根据并发率还需等待1000毫秒才可以访问"
        );
    }
}
