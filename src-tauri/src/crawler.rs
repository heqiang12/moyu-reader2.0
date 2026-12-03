use crate::db::Database;
use crate::network::NetworkClient;
use crate::script::{SourceRules, Variables};
use crate::types::{BookChapter, BookSource, ExploreKind, RuleContext, RuleSearch, SearchBook};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_TOC_PAGES: usize = 128;
const MAX_CONTENT_PAGES: usize = 32;
const MAX_PAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_CHAIN_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone)]
pub struct Crawler {
    client: NetworkClient,
    db: Database,
    source_variables: Arc<Mutex<HashMap<String, Variables>>>,
}

fn book_from_item(item_html: &str, rule_search: &RuleSearch, source: &BookSource, rules: &mut SourceRules<'_>) -> Result<Option<SearchBook>, String> {
    let mut book = SearchBook {
        origin: source.book_source_url.clone(),
        origin_name: Some(source.book_source_name.clone()),
        ..Default::default()
    };
    rules.book = Some(book.clone());
    book.name = rules.single(item_html, rule_search.name.as_deref().unwrap_or(""))?.unwrap_or_default();
    if book.name.trim().is_empty() { return Ok(None); }
    rules.book = Some(book.clone());
    book.author = rules.single(item_html, rule_search.author.as_deref().unwrap_or(""))?.unwrap_or_default();
    rules.book = Some(book.clone());
    book.kind = rules.single(item_html, rule_search.kind.as_deref().unwrap_or(""))?;
    rules.book = Some(book.clone());
    book.word_count = rules.single(item_html, rule_search.word_count.as_deref().unwrap_or(""))?;
    rules.book = Some(book.clone());
    book.latest_chapter_title = rules.single(item_html, rule_search.last_chapter.as_deref().unwrap_or(""))?;
    rules.book = Some(book.clone());
    book.intro = rules.single(item_html, rule_search.intro.as_deref().unwrap_or(""))?;
    rules.book = Some(book.clone());
    book.cover_url = rules.first(item_html, rule_search.cover_url.as_deref().unwrap_or(""))?
        .map(|url| crate::engine::resolve_url(Some(rules.base_url), &url));
    rules.book = Some(book.clone());
    book.book_url = rules.first(item_html, rule_search.book_url.as_deref().unwrap_or(""))?.unwrap_or_default();
    // Legado 在 bookUrl 提取为空时回退到当前页地址，不会丢弃这本书。
    if book.book_url.trim().is_empty() { book.book_url = rules.base_url.to_string(); }
    book.book_url = crate::engine::resolve_url(Some(rules.base_url), &book.book_url);
    rules.book = Some(book.clone());
    if let Some(rule) = rule_search.extra.get("tocUrl").and_then(serde_json::Value::as_str) {
        book.toc_url = rules.first(item_html, rule)?.map(|url| crate::engine::resolve_url(Some(rules.base_url), &url));
    }
    Ok(Some(book))
}

fn parse_books_from_html(html: &str, rule_search: &RuleSearch, source: &BookSource, rules: &mut SourceRules<'_>, db: &Database) -> Result<Vec<SearchBook>, String> {
    let book_list_rule = match rule_search.book_list.as_deref() {
        Some(r) => r,
        None => return Err("书源缺少bookList列表规则".into()),
    };

    let reverse = book_list_rule.starts_with('-');
    let items = rules.elements(html, book_list_rule.trim_start_matches(['-', '+']))?;
    if items.len() > 500 { return Err("单页搜索结果超过500本安全限制".into()); }
    let seed = rules.variables.lock().unwrap().clone();
    let mut books = Vec::new();
    let mut contexts = Vec::new();
    for item in items {
        rules.variables = Arc::new(Mutex::new(seed.clone()));
        if let Some(book) = book_from_item(&item, rule_search, source, rules)? {
            contexts.push(RuleContext { variables: rules.variables.lock().unwrap().clone(), book: Some(book.clone()) });
            books.push(book);
        }
    }
    for (book, context) in books.iter().zip(&contexts) {
        db.save_rule_context(&source.book_source_url, &book.book_url, "", context).map_err(|e| format!("保存书籍规则上下文失败: {e}"))?;
    }
    if reverse { books.reverse(); }
    Ok(books)
}

struct SourceRequest {
    url: String,
    body: Option<Vec<u8>>,
    headers: reqwest::header::HeaderMap,
}

impl SourceRequest {
    fn normalized_url(&self) -> String {
        let mut url = url::Url::parse(&self.url).expect("请求地址已验证");
        url.set_fragment(None);
        url.to_string()
    }
    fn key(&self) -> String {
        let headers: BTreeMap<_, _> = self.headers.iter().map(|(name, value)| (name.as_str(), value.as_bytes())).collect();
        serde_json::to_string(&(self.normalized_url(), &self.body, headers)).expect("请求身份可序列化")
    }
}

struct PageBudget {
    deadline: Instant,
    pages: usize,
    max_pages: usize,
    bytes: usize,
}

impl PageBudget {
    fn new(max_pages: usize) -> Self {
        Self { deadline: Instant::now() + Duration::from_secs(120), pages: 0, max_pages, bytes: 0 }
    }
    fn timeout(&mut self) -> Result<Duration, String> {
        if self.pages >= self.max_pages { return Err(format!("分页请求超过{}页安全限制，未缓存不完整结果", self.max_pages)); }
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() { return Err("分页抓取超过120秒限制，未缓存不完整结果".into()); }
        self.pages += 1;
        Ok(remaining.min(Duration::from_secs(30)))
    }
    fn record(&mut self, bytes: usize) -> Result<(), String> {
        self.bytes += bytes;
        if self.bytes > MAX_CHAIN_BYTES { return Err("分页响应总量超过32MB限制，未缓存不完整结果".into()); }
        Ok(())
    }
}

/// 拆分 Legado 地址尾部的请求选项，包括逗号后的空白。
pub(crate) fn split_search_url(raw: &str, template_page: Option<i32>) -> Result<(&str, Option<serde_json::Value>), String> {
    let mut first_cut = None;
    let mut attempts = 0;
    for (idx, _) in raw.rmatch_indices(',') {
        let tail = raw[idx + 1..].trim();
        if !tail.starts_with('{') { continue; }
        attempts += 1;
        if attempts > 256 { break; }
        first_cut.get_or_insert(idx);
        let prepared = template_page.map(|page| quote_json_templates(tail, page));
        match parse_request_json(prepared.as_deref().unwrap_or(tail)) {
            Ok(value) if value.is_object() => return Ok((raw[..idx].trim(), Some(value))),
            // Legado 在选项 JSON 无效时忽略选项，仍按逗号前的基本 URL 请求。
            _ => continue,
        }
    }
    match first_cut { Some(idx) => Ok((raw[..idx].trim(), None)), None => Ok((raw, None)) }
}

// 裸key只转成字符串占位，不插入用户输入；page是爬虫自身的整数。
fn quote_json_templates(text: &str, page: i32) -> String {
    let (mut quote, mut escaped, mut next) = (None, false, 0);
    let mut output = String::new();
    let mut characters = text.char_indices().peekable();
    while let Some((index, character)) = characters.next() {
        if index < next { continue; }
        if escaped { escaped = false; output.push(character); continue; }
        if let Some(current) = quote {
            if character == '\\' { escaped = true; }
            else if character == current { quote = None; }
        } else if character == '/' && characters.peek().is_some_and(|(_, c)| *c == '/') {
            output.push(character);
            for (_, character) in characters.by_ref() { output.push(character); if matches!(character, '\n' | '\r') { break; } }
            continue;
        } else if character == '/' && characters.peek().is_some_and(|(_, c)| *c == '*') {
            output.push_str("/*"); characters.next();
            while let Some((_, character)) = characters.next() {
                output.push(character);
                if character == '*' && characters.peek().is_some_and(|(_, c)| *c == '/') { output.push('/'); characters.next(); break; }
            }
            continue;
        } else if matches!(character, '\'' | '"') { quote = Some(character); }
        else if text[index..].starts_with("{{key}}") {
            output.push_str("\"{{key}}\""); next = index + 7; continue;
        } else if text[index..].starts_with("{{page}}") {
            output.push_str(&page.to_string()); next = index + 8; continue;
        }
        output.push(character);
    }
    output
}

fn expand_json_values(value: &mut serde_json::Value, expand: &impl Fn(&str) -> Result<String, String>) -> Result<(), String> {
    match value {
        serde_json::Value::String(text) => *text = expand(text)?,
        serde_json::Value::Array(values) => for value in values { expand_json_values(value, expand)?; },
        serde_json::Value::Object(values) => for value in values.values_mut() { expand_json_values(value, expand)?; },
        _ => (),
    }
    Ok(())
}

fn escape_field(text: &str) -> String {
    text.encode_utf16().map(|code| match code {
        48..=57 | 65..=90 | 97..=122 => char::from_u32(code as u32).unwrap().to_string(),
        0..=255 => format!("%{code:02x}"),
        _ => format!("%u{code:x}"),
    }).collect()
}

pub(crate) fn parse_request_json(text: &str) -> Result<serde_json::Value, String> {
    if text.len() > 128 * 1024 { return Err("请求JSON超过128KB安全大小限制".into()); }
    let (mut depth, mut quote, mut escaped) = (0, None, false);
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if escaped { escaped = false; continue; }
        if let Some(current) = quote {
            if character == '\\' { escaped = true; }
            else if character == current { quote = None; }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '/' if characters.peek() == Some(&'/') => {
                for character in characters.by_ref() { if matches!(character, '\r' | '\n') { break; } }
            },
            '/' if characters.peek() == Some(&'*') => {
                characters.next();
                while let Some(character) = characters.next() {
                    if character == '*' && characters.peek() == Some(&'/') { characters.next(); break; }
                }
            },
            '{' | '[' => { depth += 1; if depth > 16 { return Err("请求JSON嵌套超过16层安全限制".into()); } },
            '}' | ']' => { depth -= 1; if depth < 0 { return Err("请求JSON括号无效".into()); } },
            _ => (),
        }
    }
    match serde_json::from_str(text) { Ok(value) => Ok(value), Err(_) => json5::from_str(text).map_err(|e| e.to_string()) }
}

pub(crate) fn json_headers(value: Option<&serde_json::Value>) -> Result<reqwest::header::HeaderMap, String> {
    let mut map = reqwest::header::HeaderMap::new();
    let Some(value) = value else { return Ok(map); };
    let object = match value {
        // Legado 对非 JSON 的 header 字段静默忽略（常见于直接写 UA 字符串的旧源）。
        serde_json::Value::String(text) => match parse_request_json(text) {
            Ok(value) => value,
            Err(_) => return Ok(map),
        },
        other => other.clone(),
    };
    let Some(pairs) = object.as_object() else { return Ok(map); };
    if pairs.len() > 64 { return Err("书源请求头超过64项安全限制".into()); }
    for (name, value) in pairs {
        let name = reqwest::header::HeaderName::from_bytes(name.as_bytes())
            .map_err(|e| format!("书源请求头名称无效: {e}"))?;
        let value = value.as_str().ok_or("书源请求头值必须是字符串")?;
        if value.len() > 8192 { return Err("书源单项请求头超过8KB安全大小限制".into()); }
        let value = reqwest::header::HeaderValue::from_str(value)
            .map_err(|e| format!("书源请求头值无效: {e}"))?;
        map.insert(name, value);
    }
    Ok(map)
}

pub(crate) fn source_headers(source: &BookSource) -> Result<reqwest::header::HeaderMap, String> {
    let value = source.header.as_ref().filter(|text| !text.trim().is_empty())
        .map(|text| serde_json::Value::String(text.clone()));
    json_headers(value.as_ref())
}

#[cfg(test)]
fn build_search_request(source: &BookSource, keyword: &str, client: &NetworkClient) -> Result<SourceRequest, String> {
    let mut rules = SourceRules::new(source, client, &source.book_source_url);
    rules.key = keyword;
    let headers = rules.headers()?;
    rules.request_headers = Some(headers.clone());
    build_source_request(source.search_url.as_deref().ok_or("书源缺少 searchUrl")?, &rules, true, &headers)
}

fn build_source_request(raw: &str, rules: &SourceRules<'_>, expand_templates: bool, source_headers: &reqwest::header::HeaderMap) -> Result<SourceRequest, String> {
    if raw.len() > 128 * 1024 { return Err("书源请求地址及选项超过128KB安全限制".into()); }
    let keyword = rules.key;
    let scripted = expand_templates && (raw.trim_start().starts_with("@js:") || raw.contains("<js>"));
    let raw = if scripted {
        rules.url_script.set(true);
        let value = rules.single("", raw);
        rules.url_script.set(false);
        value?.ok_or("书源搜索脚本没有返回地址")?
    } else { raw.to_string() };
    let template_page = if expand_templates && !scripted { Some(rules.page) } else { None };
    let (raw_url, options) = split_search_url(&raw, template_page)?;
    let raw_url = raw_url.trim();
    let charset = options
        .as_ref()
        .and_then(|value| value.get("charset"))
        .map(|value| value.as_str().ok_or("书源charset必须是字符串"))
        .transpose()?
        .filter(|charset| !charset.trim().is_empty()).unwrap_or("UTF-8");
    let escape = charset == "escape";
    let request_charset = if escape { "UTF-8" } else { charset };
    let encoding = encoding_rs::Encoding::for_label(request_charset.trim().as_bytes())
        .ok_or_else(|| format!("书源指定了不支持的编码: {charset}"))?;
    let (key_bytes, _, invalid_key) = encoding.encode(keyword);
    if invalid_key { return Err(format!("搜索词不能按 {charset} 编码")); }
    let encoded_key = if escape { escape_field(keyword) } else { urlencoding::encode_binary(&key_bytes).into_owned() };
    // 脚本生成的地址保持原样，避免把用户输入再次当成模板执行。
    let expand = |text: &str, key: &str| if scripted || !expand_templates { Ok(text.to_string()) } else { rules.expand_search(text, key) };
    let url = crate::engine::resolve_url(Some(rules.base_url), &expand(raw_url, &encoded_key)?);
    let parsed_url = url::Url::parse(&url).map_err(|e| format!("书源请求地址无效: {e}"))?;
    if !matches!(parsed_url.scheme(), "http" | "https") || !parsed_url.username().is_empty() || parsed_url.password().is_some() {
        return Err("书源请求仅允许无凭据的HTTP或HTTPS地址".to_string());
    }
    if options.as_ref().and_then(|value| value.get("webView")).is_some_and(|value|
        value == &serde_json::json!(true) || value.as_str().is_some_and(|s| s == "true" || s == "1")) {
        return Err("书源请求需要尚未支持的WebView脚本请求".to_string());
    }
    if options.as_ref().is_some_and(|value| ["js", "webJs"].iter().any(|key|
        value.get(key).is_some_and(|v| !v.is_null() && v.as_str() != Some("")))) {
        return Err("书源请求需要尚未支持的URL后处理脚本".into());
    }
    let declared_method = options
        .as_ref()
        .and_then(|value| value.get("method"))
        .map(|value| value.as_str().ok_or("书源method必须是字符串"))
        .transpose()?;
    if declared_method.is_some_and(|method| !method.eq_ignore_ascii_case("GET") && !method.eq_ignore_ascii_case("POST")) {
        return Err("书源仅支持GET或POST请求".to_string());
    }
    let raw_body = options.as_ref().and_then(|value| value.get("body"));
    let is_post = declared_method.is_some_and(|method| method.eq_ignore_ascii_case("POST"))
        || (raw_body.is_some() && declared_method.is_none());
    if !is_post && raw_body.is_some() { return Err("GET请求不能携带POST body".to_string()); }

    let mut headers = source_headers.clone();
    headers.extend(json_headers(options.as_ref().and_then(|value| value.get("headers")))?);
    let body = if is_post {
        let body_text = match raw_body { Some(serde_json::Value::String(text)) => text.clone(),
            Some(serde_json::Value::Object(object)) => serde_json::to_string(object).map_err(|e| e.to_string())?,
            None => String::new(), _ => return Err("书源POST body必须是字符串或JSON对象".into()) };
        let raw_body = body_text.as_str();
        if !headers.contains_key(reqwest::header::CONTENT_TYPE) {
            headers.insert(reqwest::header::CONTENT_TYPE,
                reqwest::header::HeaderValue::from_str(&format!("application/x-www-form-urlencoded; charset={request_charset}"))
                    .map_err(|e| format!("书源请求编码无效: {e}"))?);
        }
        let content_type = headers[reqwest::header::CONTENT_TYPE].to_str()
            .map_err(|e| format!("书源Content-Type无效: {e}"))?.to_ascii_lowercase();
        let is_form = content_type.starts_with("application/x-www-form-urlencoded");
        let body = if is_form && !raw_body.trim_start().starts_with('{') {
            let mut pairs = Vec::new();
            for pair in raw_body.split('&') {
                let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                let mut fields = Vec::new();
                for (index, part) in [name, value].into_iter().enumerate() {
                    // 先解码模板中的静态转义，再替换已编码关键词，避免&/+/%改变表单结构。
                    let part = expand(&part.replace('+', " "), "{{key}}")?;
                    let (bytes, _, invalid) = encoding.encode(&part);
                    if invalid { return Err(format!("POST表单不能按 {charset} 编码")); }
                    let decoded = urlencoding::decode_binary(&bytes);
                    let encoded = if escape && index == 1 { escape_field(&String::from_utf8(decoded.to_vec()).map_err(|e| format!("escape表单不是UTF-8: {e}"))?) }
                        else { urlencoding::encode_binary(&decoded).into_owned() };
                    let placeholder = if escape && index == 1 { "%7b%7bkey%7d%7d" } else { "%7B%7Bkey%7D%7D" };
                    fields.push(if scripted || !expand_templates { encoded } else { encoded.replace(placeholder, &encoded_key) });
                }
                pairs.push(format!("{}={}", fields[0], fields[1]));
            }
            if raw_body.is_empty() { String::new() } else { pairs.join("&") }
        } else if content_type.starts_with("application/json") || raw_body.trim_start().starts_with('{') {
            if is_form { headers.insert(reqwest::header::CONTENT_TYPE, reqwest::header::HeaderValue::from_static("application/json")); }
            let prepared = template_page.map(|page| quote_json_templates(raw_body, page));
            let mut body = parse_request_json(prepared.as_deref().unwrap_or(raw_body))
                .map_err(|e| format!("书源JSON body无效: {e}"))?;
            if template_page.is_some() { expand_json_values(&mut body, &|text| expand(text, keyword))?; }
            serde_json::to_string(&body).map_err(|e| e.to_string())?
        } else { expand(raw_body, keyword)? };
        let (bytes, _, invalid) = encoding.encode(&body);
        if invalid { return Err(format!("POST body不能按 {charset} 编码")); }
        if bytes.len() > 128 * 1024 { return Err("书源请求body超过128KB安全限制".into()); }
        Some(bytes.into_owned())
    } else { None };

    Ok(SourceRequest {
        url,
        body,
        headers,
    })
}

fn parse_book_info(html: &str, source: &BookSource, rules: &mut SourceRules<'_>, mut book: SearchBook) -> Result<SearchBook, String> {
    rules.book = Some(book.clone());
    let Some(info) = source.get_rule_book_info() else { return Ok(book); };
    let input = if let Some(init) = info.init.as_deref().filter(|s| !s.trim().is_empty()) {
        rules.initialize(html, init)?
    } else { html.to_string() };
    let name = rules.single(&input, info.name.as_deref().unwrap_or(""))?.unwrap_or_default();
    if book.name.is_empty() { book.name = name; }
    rules.book = Some(book.clone());
    let author = rules.single(&input, info.author.as_deref().unwrap_or(""))?.unwrap_or_default();
    if book.author.is_empty() { book.author = author; }
    rules.book = Some(book.clone());
    if let Some(value) = rules.single(&input, info.kind.as_deref().unwrap_or(""))? { book.kind = Some(value); }
    rules.book = Some(book.clone());
    if let Some(value) = rules.single(&input, info.word_count.as_deref().unwrap_or(""))? { book.word_count = Some(value); }
    rules.book = Some(book.clone());
    if let Some(value) = rules.single(&input, info.last_chapter.as_deref().unwrap_or(""))? { book.latest_chapter_title = Some(value); }
    rules.book = Some(book.clone());
    if let Some(value) = rules.single(&input, info.intro.as_deref().unwrap_or(""))? { book.intro = Some(value); }
    rules.book = Some(book.clone());
    if let Some(url) = rules.first(&input, info.cover_url.as_deref().unwrap_or(""))? {
        book.cover_url = Some(crate::engine::resolve_url(Some(rules.base_url), &url));
    }
    rules.book = Some(book.clone());
    if let Some(url) = rules.first(&input, info.toc_url.as_deref().unwrap_or(""))? {
        book.toc_url = Some(crate::engine::resolve_url(Some(rules.base_url), &url));
    }
    Ok(book)
}

fn parse_toc_page(html: &str, source: &BookSource, book: &SearchBook, rules: &mut SourceRules<'_>, offset: usize, get_next: bool) -> Result<(Vec<BookChapter>, Vec<String>), String> {
    let toc = source.get_rule_toc().ok_or("书源缺少目录规则")?;
    let list_rule = toc.chapter_list.as_deref().ok_or("缺少chapterList目录规则")?.trim_start_matches(['-', '+']);
    rules.book = Some(book.clone());
    let items = rules.elements(html, list_rule)?;
    let next = match toc.next_toc_url.as_deref().filter(|s| get_next && !s.trim().is_empty()) {
        Some(rule) => rules.urls(html, rule)?, None => Vec::new(),
    };
    let mut chapters = Vec::new();
    for item in items {
        rules.chapter_title.clear();
        rules.chapter_url = "";
        rules.chapter_index = (offset + chapters.len()) as i32;
        rules.chapter_variables = Some(Variables::default());
        let title = rules.single(&item, toc.chapter_name.as_deref().unwrap_or("text"))?.unwrap_or_default();
        rules.chapter_title = title.clone();
        let raw = rules.first(&item, toc.chapter_url.as_deref().unwrap_or("href"))?.unwrap_or_default();
        let volume = rules.single(&item, toc.extra.get("isVolume").and_then(serde_json::Value::as_str).unwrap_or(""))?
            .is_some_and(|s| s == "true" || s == "1");
        // 当前阅读界面只接收可读章节，卷名不伪造正文地址。
        if title.trim().is_empty() { continue; }
        let url = if raw.trim().is_empty() {
            // Legado: 卷名用标题占位，普通章节回退到目录页地址，避免整条目录失败。
            if volume { format!("{title}{}", rules.chapter_index) } else { rules.base_url.to_string() }
        } else {
            crate::engine::resolve_url(Some(rules.base_url), &raw)
        };
        let variables = rules.chapter_variables.as_ref().unwrap().lock().unwrap().clone();
        chapters.push(BookChapter { url, title: title.clone(), index: 0, book_url: book.book_url.clone(),
            is_volume: Some(volume), base_url: Some(rules.base_url.to_string()), variables });
    }
    rules.chapter_title.clear();
    rules.chapter_variables = None;
    if chapters.is_empty() { return Err("章节目录提取结果为空，请检查书源规则或网络响应".into()); }
    Ok((chapters, next))
}

impl Crawler {
    pub fn new(client: NetworkClient, db: Database) -> Self {
        Self { client, db, source_variables: Default::default() }
    }

    fn source_variables(&self, source_url: &str) -> Result<Variables, String> {
        let mut values = self.source_variables.lock().unwrap();
        if let Some(value) = values.get(source_url) { return Ok(value.clone()); }
        let context = self.db.get_rule_context(source_url, "", "").map_err(|e| e.to_string())?;
        let value = Arc::new(Mutex::new(context.variables));
        values.insert(source_url.to_string(), value.clone());
        Ok(value)
    }

    fn save_source_variables(&self, source_url: &str, variables: &Variables) -> Result<(), String> {
        let values = variables.lock().unwrap();
        self.db.save_rule_context(source_url, "", "", &RuleContext { variables: values.clone(), book: None }).map_err(|e| e.to_string())
    }

    pub fn forget_source_variables(&self, source_url: Option<&str>) {
        let mut values = self.source_variables.lock().unwrap();
        if let Some(source_url) = source_url { values.remove(source_url); } else { values.clear(); }
    }

    async fn fetch_page(&self, request: &SourceRequest, budget: &mut PageBudget) -> Result<(String, String), String> {
        let timeout = budget.timeout()?;
        let (html, base) = self.client.request_html(&request.url, request.body.clone(), &request.headers, timeout, MAX_PAGE_BYTES)
            .await.map_err(|e| e.to_string())?;
        budget.record(html.len())?;
        Ok((html, base))
    }

    fn literal_request(&self, source: &BookSource, base: &str, raw: &str, headers: &reqwest::header::HeaderMap) -> Result<SourceRequest, String> {
        build_source_request(raw, &SourceRules::new(source, &self.client, base), false, headers)
    }

    async fn request_headers(&self, source: &BookSource, variables: &Variables) -> Result<reqwest::header::HeaderMap, String> {
        let source_url = source.book_source_url.clone();
        let saved_variables = variables.clone();
        let (source, client, variables) = (source.clone(), self.client.clone(), variables.clone());
        // shortcut: 每条请求链求值一次源级header；需要分页轮换令牌时改为逐页求值。
        let result = tokio::task::spawn_blocking(move || {
            let mut rules = SourceRules::new(&source, &client, &source.book_source_url);
            rules.source_variables = variables;
            rules.headers()
        }).await.map_err(|e| format!("解析书源请求头失败: {e}"))?;
        self.save_source_variables(&source_url, &saved_variables)?;
        result
    }

    fn source_for_book(&self, book_url: &str, source_url: Option<&str>) -> Result<BookSource, String> {
        let source_url = match source_url {
            Some(url) => url.to_string(),
            None => self.db.get_book(book_url).map_err(|e| e.to_string())?
                .ok_or("未找到该书籍记录且未指定书源")?.origin,
        };
        self.db.get_book_source(&source_url).map_err(|e| e.to_string())?
            .ok_or_else(|| format!("未找到对应书源: {source_url}"))
    }

    fn book_context(&self, source: &BookSource, book_url: &str) -> Result<(SearchBook, Variables), String> {
        let context = self.db.get_rule_context(&source.book_source_url, book_url, "").map_err(|e| e.to_string())?;
        let book = if let Some(book) = context.book { book } else {
            let saved = self.db.get_book(book_url).map_err(|e| e.to_string())?;
            SearchBook { book_url: book_url.to_string(), origin: source.book_source_url.clone(),
                origin_name: Some(source.book_source_name.clone()),
                name: saved.as_ref().map(|book| book.name.clone()).unwrap_or_default(),
                author: saved.as_ref().map(|book| book.author.clone()).unwrap_or_default(), ..Default::default() }
        };
        Ok((book, Arc::new(Mutex::new(context.variables))))
    }

    /// 针对单个书源执行搜索（支持外部取消信号提前中止）
    pub async fn search_single_source(
        &self,
        source: &BookSource,
        keyword: &str,
    ) -> Result<Vec<SearchBook>, String> {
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
        let future = self.search_single_source_inner(source, keyword);
        tokio::select! {
            res = future => res,
            _ = cancel_rx.wait_for(|&c| c) => Err("搜索已取消".into()),
        }
    }

    async fn search_single_source_inner(
        &self,
        source: &BookSource,
        keyword: &str,
    ) -> Result<Vec<SearchBook>, String> {
        let rule_search = source
            .get_rule_search()
            .ok_or_else(|| "书源缺少 ruleSearch/searchRule 规则".to_string())?;
        let request_source = source.clone();
        let client = self.client.clone();
        let key = keyword.to_string();
        let variables = Variables::default();
        let source_variables = self.source_variables(&source.book_source_url)?;
        let request_variables = variables.clone();
        let request_source_variables = source_variables.clone();
        let request = tokio::task::spawn_blocking(move || {
            let mut rules = SourceRules::new(&request_source, &client, &request_source.book_source_url);
            rules.key = &key;
            rules.variables = request_variables;
            rules.source_variables = request_source_variables;
            let headers = rules.headers()?;
            rules.request_headers = Some(headers.clone());
            build_source_request(request_source.search_url.as_deref().ok_or("书源缺少searchUrl")?, &rules, true, &headers)
        })
            .await.map_err(|e| format!("构造搜索请求失败: {e}"))?;
        self.save_source_variables(&source.book_source_url, &source_variables)?;
        let request = request?;

        let (html, base) = self.fetch_page(&request, &mut PageBudget::new(1)).await.map_err(|e| format!("搜索请求失败: {e}"))?;

        let rule_search = rule_search.clone();
        let source = source.clone();
        let client = self.client.clone();
        let key = keyword.to_string();
        let db = self.db.clone();
        let parse_source_variables = source_variables.clone();
        let source_url = source.book_source_url.clone();
        let parse_headers = request.headers.clone();
        let result = tokio::task::spawn_blocking(move || {
            let mut rules = SourceRules::new(&source, &client, &base);
            rules.key = &key;
            rules.variables = variables;
            rules.source_variables = parse_source_variables;
            rules.request_headers = Some(parse_headers);
            parse_books_from_html(&html, &rule_search, &source, &mut rules, &db)
        }).await.map_err(|e| format!("解析搜索结果失败: {e}"))?;
        self.save_source_variables(&source_url, &source_variables)?;
        result
    }

    /// 解析书源的分类/发现入口列表
    pub fn get_source_explore_kinds(&self, source_url: &str) -> Result<Vec<ExploreKind>, String> {
        let source = self
            .db
            .get_book_source(source_url)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("未找到书源: {}", source_url))?;

        let raw_explore = match source.explore_url.as_deref() {
            Some(s) if !s.trim().is_empty() => s.trim(),
            _ => return Ok(Vec::new()),
        };

        // @js: 脚本生成发现列表——执行脚本获取 JSON 结果
        let raw_explore = if raw_explore.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("@js:")) {
            let client = self.client.clone();
            let rules = SourceRules::new(&source, &client, &source.book_source_url);
            rules.url_script.set(true);
            let result = rules.single("", raw_explore);
            rules.url_script.set(false);
            result?.unwrap_or_default()
        } else if raw_explore.contains("<js>") {
            let client = self.client.clone();
            let rules = SourceRules::new(&source, &client, &source.book_source_url);
            rules.url_script.set(true);
            let result = rules.single("", raw_explore);
            rules.url_script.set(false);
            result?.unwrap_or_default()
        } else {
            raw_explore.to_string()
        };
        let raw_explore = raw_explore.trim();
        if raw_explore.is_empty() {
            return Ok(Vec::new());
        }

        let mut kinds = Vec::new();

        // 格式 1：JSON 数组
        if raw_explore.starts_with('[') {
            if let Some(val) = parse_explore_json(raw_explore) {
                if let Some(arr) = val.as_array() {
                    for item in arr {
                        let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
                        let url = item.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
                        if !title.is_empty() && !url.is_empty() {
                            kinds.push(ExploreKind {
                                title: title.to_string(),
                                url: url.to_string(),
                            });
                        }
                    }
                }
            }
        } else {
            // 格式 2：Legado 按行或 && 分割格式
            for raw_line in raw_explore.lines() {
                for segment in raw_line.split("&&") {
                    let trimmed = segment.trim();
                    if trimmed.is_empty() || trimmed.starts_with('#') {
                        continue;
                    }
                    if let Some((title, url)) = trimmed.split_once("::") {
                        let title = title.trim();
                        let url = url.trim();
                        if !title.is_empty() && !url.is_empty() {
                            kinds.push(ExploreKind {
                                title: title.to_string(),
                                url: url.to_string(),
                            });
                        }
                    }
                }
            }
        }

        Ok(kinds)
    }

    /// 根据书源与分类 URL 抓取该分类的书籍列表
    pub async fn explore_source_kind(
        &self,
        source_url: &str,
        kind_url: &str,
        page: i32,
    ) -> Result<Vec<SearchBook>, String> {
        let source = self
            .db
            .get_book_source(source_url)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("未找到书源: {}", source_url))?;

        let rule_explore = source
            .get_rule_explore()
            .ok_or_else(|| "书源缺少 ruleExplore/ruleSearch 规则".to_string())?;

        // 使用和搜索相同的请求管线：解析 Legado 请求选项 `,{...}`、展开 {{page}} 并传递书源自定义 header
        let source_variables = self.source_variables(&source.book_source_url)?;
        let headers = self.request_headers(&source, &source_variables).await?;
        let explore_source = source.clone();
        let client_for_request = self.client.clone();
        let kind_url = kind_url.to_string();
        let request = tokio::task::spawn_blocking(move || {
            let mut rules = SourceRules::new(&explore_source, &client_for_request, &explore_source.book_source_url);
            rules.page = page;
            rules.source_variables = source_variables;
            rules.request_headers = Some(headers.clone());
            let scripted = kind_url.trim_start().starts_with("@js:") || kind_url.contains("<js>");
            if !scripted { return build_source_request(&kind_url, &rules, true, &headers); }
            // 发现脚本先生成地址，再展开地址里的 {{...}} 和页码模板（与 Legado 的 AnalyzeUrl 顺序一致）。
            rules.url_script.set(true);
            let target = rules.single("", &kind_url);
            rules.url_script.set(false);
            let target = target?.ok_or("书源发现脚本没有返回地址")?;
            let target = if target.contains("{{") { rules.expand_search(&target, "")? } else { target };
            build_source_request(&target, &rules, false, &headers)
        }).await.map_err(|e| format!("构造发现请求失败: {e}"))??;

        let (html, base) = self.fetch_page(&request, &mut PageBudget::new(1)).await
            .map_err(|e| format!("请求分类书籍失败: {}", e))?;

        let rule_explore = rule_explore.clone();
        let client = self.client.clone();
        let db = self.db.clone();
        tokio::task::spawn_blocking(move || {
            let mut rules = SourceRules::new(&source, &client, &base);
            rules.page = page;
            parse_books_from_html(&html, &rule_explore, &source, &mut rules, &db)
        }).await.map_err(|e| format!("解析分类书籍失败: {e}"))?
    }

    /// 获取书籍的完整章节目录
    pub async fn get_chapter_list(
        &self,
        book_url: &str,
        book_source_url: Option<&str>,
    ) -> Result<Vec<BookChapter>, String> {
        self.fetch_chapter_list(book_url, book_source_url, false).await
    }

    /// 强制刷新书籍目录，但仅在远端抓取与解析成功后再覆盖原有目录缓存。
    pub async fn refresh_chapter_list(
        &self,
        book_url: &str,
        book_source_url: Option<&str>,
    ) -> Result<Vec<BookChapter>, String> {
        self.fetch_chapter_list(book_url, book_source_url, true).await
    }

    async fn fetch_chapter_list(
        &self,
        book_url: &str,
        book_source_url: Option<&str>,
        force_refresh: bool,
    ) -> Result<Vec<BookChapter>, String> {
        if book_url.starts_with("local://") || book_source_url == Some("local") {
            if !book_url.starts_with("local://") || book_source_url.is_some_and(|s| s != "local") {
                return Err("本地书籍与书源归属不匹配".into());
            }
            if let Some(cached) = self.db.get_cached_chapter_list(book_url).map_err(|e| e.to_string())?.filter(|list| !list.is_empty()) {
                return Ok(cached);
            }
            return Err("未找到本地书籍目录".into());
        }
        let source = self.source_for_book(book_url, book_source_url)?;
        if !force_refresh && self.db.has_current_chapter_list(book_url, &source.book_source_url).map_err(|e| e.to_string())? {
            if let Some(cached) = self
                .db
                .get_cached_chapter_list(book_url)
                .map_err(|e| e.to_string())?
                .filter(|list| list.iter().any(|c| c.is_volume != Some(true)))
            {
                return Ok(cached);
            }
        }
        let reverse = source.get_rule_toc().and_then(|rule| rule.chapter_list.as_deref())
            .ok_or("书源缺少chapterList目录规则")?.starts_with('-');
        let (book, variables) = self.book_context(&source, book_url)?;
        let source_variables = self.source_variables(&source.book_source_url)?;
        let mut budget = PageBudget::new(MAX_TOC_PAGES);
        let headers = self.request_headers(&source, &source_variables).await?;
        let info_request = self.literal_request(&source, &source.book_source_url, book_url, &headers)?;
        let (html, base) = self.fetch_page(&info_request, &mut budget).await.map_err(|e| format!("请求书籍详情失败: {e}"))?;
        let (info_source, client, info_html, info_base) = (source.clone(), self.client.clone(), html.clone(), base.clone());
        let (info_variables, info_source_variables) = (variables.clone(), source_variables.clone());
        let info_headers = headers.clone();
        let deadline = budget.deadline;
        let book = tokio::task::spawn_blocking(move || {
            let mut rules = SourceRules::new(&info_source, &client, &info_base);
            rules.variables = info_variables;
            rules.source_variables = info_source_variables;
            rules.request_headers = Some(info_headers);
            rules.limit_deadline(deadline);
            parse_book_info(&info_html, &info_source, &mut rules, book)
        }).await.map_err(|e| format!("解析书籍详情失败: {e}"))??;
        let toc_request = self.literal_request(&source, &base, book.toc_url.as_deref().unwrap_or(book_url), &headers)?;
        let (html, base) = if toc_request.key() == info_request.key() { (html, base) }
            else { self.fetch_page(&toc_request, &mut budget).await.map_err(|e| format!("请求章节目录失败: {e}"))? };
        let mut first_page = Some((html, base));
        let mut pending = VecDeque::from([toc_request]);
        let mut visited = HashSet::new();
        let mut chapter_urls = HashSet::new();
        let mut chapters = Vec::new();
        let mut continuous = None;
        let mut page = 0;
        while let Some(request) = pending.pop_front() {
            let request_key = request.key();
            if !visited.insert(request_key.clone()) { continue; }
            let (html, base) = match first_page.take() { Some(page) => page,
                None => self.fetch_page(&request, &mut budget).await.map_err(|e| format!("目录分页请求失败: {e}"))? };
            let mut redirected = request;
            redirected.url = base.clone();
            let redirected_key = redirected.key();
            if redirected_key != request_key && !visited.insert(redirected_key) { continue; }
            page += 1;
            let (page_source, client, page_book) = (source.clone(), self.client.clone(), book.clone());
            let (page_variables, page_source_variables) = (variables.clone(), source_variables.clone());
            let page_headers = headers.clone();
            let offset = chapters.len();
            let get_next = continuous != Some(false);
            let (items, next) = tokio::task::spawn_blocking(move || {
                let mut rules = SourceRules::new(&page_source, &client, &base);
                rules.page = page;
                rules.variables = page_variables;
                rules.source_variables = page_source_variables;
                rules.request_headers = Some(page_headers);
                rules.limit_deadline(deadline);
                parse_toc_page(&html, &page_source, &page_book, &mut rules, offset, get_next)
            }).await.map_err(|e| format!("解析章节目录失败: {e}"))??;
            for chapter in items {
                let identity = self.literal_request(&source, chapter.base_url.as_deref().unwrap_or(book_url), &chapter.url, &headers)?.key();
                if chapter_urls.insert(identity) { chapters.push(chapter); }
            }
            if chapters.len() > 50_000 { return Err("目录超过50000章安全限制，未缓存不完整结果".into()); }
            let mut next_requests = Vec::new();
            for next in next {
                let request = self.literal_request(&source, &redirected.url, &next, &headers)?;
                if !visited.contains(&request.key()) { next_requests.push(request); }
            }
            let follow = *continuous.get_or_insert(next_requests.len() <= 1);
            if page == 1 || follow {
                if next_requests.len() + budget.pages > budget.max_pages { return Err("目录分页地址超过页数安全限制，未缓存不完整结果".into()); }
                pending.extend(next_requests.into_iter().take(if follow { 1 } else { MAX_TOC_PAGES }));
            }
        }
        if reverse { chapters.reverse(); }
        for (index, chapter) in chapters.iter_mut().enumerate() { chapter.index = index as i32; }
        if chapters.is_empty() || !chapters.iter().any(|c| c.is_volume != Some(true)) {
            return Err("目录不含可读章节，未覆盖原缓存".into());
        }
        let contexts = vec![
            (
                book.book_url.clone(),
                String::new(),
                RuleContext {
                    variables: variables.lock().unwrap().clone(),
                    book: Some(book),
                },
            ),
            (
                String::new(),
                String::new(),
                RuleContext {
                    variables: source_variables.lock().unwrap().clone(),
                    book: None,
                },
            ),
        ];
        self.db
            .save_core_result(&source, &contexts, Some((book_url, &chapters)), None)
            .map_err(|e| format!("保存完整目录失败或书源已变更: {e}"))?;
        Ok(chapters)
    }

    /// 获取特定章节的正文内容
    pub async fn get_chapter_content(
        &self,
        book_url: &str,
        chapter_url: &str,
        chapter_index: i32,
        book_source_url: Option<&str>,
    ) -> Result<String, String> {
        if chapter_index < 0 { return Err("章节索引不能为负数".into()); }
        if book_url.starts_with("local://") || book_source_url == Some("local") {
            if !book_url.starts_with("local://") || book_source_url.is_some_and(|s| s != "local") {
                return Err("本地书籍与书源归属不匹配".into());
            }
            let list = self.get_chapter_list(book_url, Some("local")).await?;
            let chapter = list.iter().find(|c| c.index == chapter_index).ok_or("当前完整目录没有该章节")?;
            if chapter.url != chapter_url || chapter.is_volume == Some(true) {
                return Err("请求地址与当前目录章节不一致或为卷名".into());
            }
            if let Some(content) = self.db.get_current_chapter_content(book_url, "local", chapter_index, chapter_url).map_err(|e| e.to_string())? {
                return Ok(content);
            }
            if let Some(content) = self.db.get_cached_chapter_content(book_url, chapter_index).map_err(|e| e.to_string())? {
                return Ok(content);
            }
            return Err("未找到本地章节内容".into());
        }
        let source = self.source_for_book(book_url, book_source_url)?;
        let content_rule = source.get_rule_content().ok_or("书源缺少正文规则")?.clone();
        let rule = content_rule.content.as_deref().ok_or("缺少正文提取规则")?.to_string();
        let current_catalog = self.db.has_current_chapter_list(book_url, &source.book_source_url).map_err(|e| e.to_string())?;
        let mut catalog = if current_catalog { self.db.get_cached_chapter_list(book_url).map_err(|e| e.to_string())?.unwrap_or_default() }
            else { Vec::new() };
        if content_rule.next_content_url.as_deref().is_some_and(|s| !s.trim().is_empty())
            && catalog.is_empty() {
            catalog = self.get_chapter_list(book_url, Some(&source.book_source_url)).await?;
        }
        if !catalog.is_empty() && !catalog.iter().any(|chapter| chapter.index == chapter_index) {
            return Err("当前完整目录没有该章节，未读取或缓存正文".into());
        }
        let chapter = catalog.iter().find(|chapter| chapter.index == chapter_index).cloned().unwrap_or_else(||
            BookChapter { url: chapter_url.to_string(), book_url: book_url.to_string(), index: chapter_index, ..Default::default() });
        if chapter.is_volume == Some(true) { return Err("当前目录项为卷名，没有正文".into()); }
        let (book, variables) = self.book_context(&source, book_url)?;
        let source_variables = self.source_variables(&source.book_source_url)?;
        let headers = self.request_headers(&source, &source_variables).await?;
        let first_request = self.literal_request(&source, chapter.base_url.as_deref().unwrap_or(book_url), chapter_url, &headers)?;
        if self.literal_request(&source, chapter.base_url.as_deref().unwrap_or(book_url), &chapter.url, &headers)?.key() != first_request.key() {
            return Err("请求地址与当前目录章节不一致，请重新加载目录".into());
        }
        if let Some(content) = self.db.get_current_chapter_content(book_url, &source.book_source_url, chapter_index, chapter_url).map_err(|e| e.to_string())?
            .filter(|content| !content.trim().is_empty()) { return Ok(content); }
        let mut sibling_keys = HashSet::new();
        let mut sibling_urls = HashSet::new();
        for sibling in catalog.iter().filter(|chapter| chapter.index != chapter_index && chapter.is_volume != Some(true)) {
            let request = self.literal_request(&source, sibling.base_url.as_deref().unwrap_or(book_url), &sibling.url, &headers)?;
            sibling_keys.insert(request.key());
            if request.body.is_none() && request.normalized_url() != first_request.normalized_url() { sibling_urls.insert(request.normalized_url()); }
        }
        let next_chapter = catalog.iter().find(|chapter| chapter.index == chapter_index + 1).map(|chapter| chapter.url.clone()).unwrap_or_default();
        let saved_chapter = self.db.get_rule_context(&source.book_source_url, book_url, chapter_url).map_err(|e| e.to_string())?;
        let mut chapter_values = chapter.variables.clone();
        chapter_values.extend(saved_chapter.variables);
        let chapter_variables = Arc::new(Mutex::new(chapter_values));
        let mut budget = PageBudget::new(MAX_CONTENT_PAGES);
        let deadline = budget.deadline;
        let mut pending = VecDeque::from([first_request]);
        let mut visited = HashSet::new();
        let mut continuous = None;
        let mut parts = Vec::new();
        let mut total_bytes = 0;
        let mut last_base = chapter_url.to_string();
        while let Some(request) = pending.pop_front() {
            if !parts.is_empty() && (sibling_keys.contains(&request.key()) || sibling_urls.contains(&request.normalized_url())) { continue; }
            let request_key = request.key();
            if !visited.insert(request_key.clone()) { continue; }
            let (html, base) = self.fetch_page(&request, &mut budget).await.map_err(|e| format!("正文分页请求失败: {e}"))?;
            let mut redirected = request;
            redirected.url = base.clone();
            if !parts.is_empty() && (sibling_keys.contains(&redirected.key()) || sibling_urls.contains(&redirected.normalized_url())) {
                return Err("正文分页重定向到了其它章节，未缓存不完整结果".into());
            }
            let redirected_key = redirected.key();
            if redirected_key != request_key && !visited.insert(redirected_key) { continue; }
            last_base = base.clone();
            let (page_source, client, page_book, page_chapter, page_rule, page_next) =
                (source.clone(), self.client.clone(), book.clone(), chapter.clone(), rule.clone(), next_chapter.clone());
            let (page_variables, page_chapter_variables, page_source_variables) =
                (variables.clone(), chapter_variables.clone(), source_variables.clone());
            let page_headers = headers.clone();
            let next_rule = content_rule.next_content_url.clone();
            let get_next = continuous != Some(false);
            let page = parts.len() as i32 + 1;
            let (content, next) = tokio::task::spawn_blocking(move || {
                let mut rules = SourceRules::new(&page_source, &client, &base);
                rules.book = Some(page_book);
                rules.chapter_title = page_chapter.title.clone();
                rules.chapter_url = &page_chapter.url;
                rules.chapter_index = page_chapter.index;
                rules.next_chapter_url = &page_next;
                rules.page = page;
                rules.variables = page_variables;
                rules.chapter_variables = Some(page_chapter_variables);
                rules.source_variables = page_source_variables;
                rules.request_headers = Some(page_headers);
                rules.limit_deadline(deadline);
                let content = rules.content(&html, &page_rule, None)?;
                let next = match next_rule.as_deref().filter(|s| get_next && !s.trim().is_empty()) { Some(rule) => rules.urls(&html, rule)?, None => Vec::new() };
                Ok::<_, String>((content, next))
            }).await.map_err(|e| format!("解析正文失败: {e}"))??;
            // 与 Legado 一致：分页链末尾的空页直接结束，不能因此丢掉已抓到的正文。
            if content.trim().is_empty() {
                if parts.is_empty() { return Err("正文提取结果为空，未缓存不完整结果".to_string()); }
                break;
            }
            total_bytes += content.len();
            if total_bytes > MAX_PAGE_BYTES { return Err("整章正文超过2MB安全限制，未缓存不完整结果".into()); }
            parts.push(content);
            let mut next_requests = Vec::new();
            for next in next {
                let request = self.literal_request(&source, &redirected.url, &next, &headers)?;
                if !visited.contains(&request.key()) && !sibling_keys.contains(&request.key()) && !sibling_urls.contains(&request.normalized_url()) {
                    next_requests.push(request);
                }
            }
            let follow = *continuous.get_or_insert(next_requests.len() <= 1);
            if parts.len() == 1 || follow {
                if next_requests.len() + budget.pages > budget.max_pages { return Err("正文分页地址超过页数安全限制，未缓存不完整结果".into()); }
                pending.extend(next_requests.into_iter().take(if follow { 1 } else { MAX_CONTENT_PAGES }));
            }
        }
        let text = parts.join("\n\n");
        let (replace_source, client, replace_book, replace_chapter, replace_variables, replace_chapter_variables, replace_source_variables) =
            (source.clone(), self.client.clone(), book.clone(), chapter.clone(), variables.clone(), chapter_variables.clone(), source_variables.clone());
        let content = tokio::task::spawn_blocking(move || {
            let mut rules = SourceRules::new(&replace_source, &client, &last_base);
            rules.book = Some(replace_book);
            rules.chapter_title = replace_chapter.title.clone();
            rules.chapter_url = &replace_chapter.url;
            rules.chapter_index = replace_chapter.index;
            rules.variables = replace_variables;
            rules.chapter_variables = Some(replace_chapter_variables);
            rules.source_variables = replace_source_variables;
            rules.request_headers = Some(headers);
            rules.limit_deadline(deadline);
            rules.replace_content(&text, content_rule.replace_regex.as_deref())
        }).await.map_err(|e| format!("清洗正文失败: {e}"))??;
        if content.trim().is_empty() { return Err("正文清洗结果为空，未缓存不完整结果".into()); }
        let mut chapter_to_save = chapter.clone();
        chapter_to_save.book_url = book_url.to_string();
        chapter_to_save.index = chapter_index;
        chapter_to_save.url = chapter_url.to_string();
        let contexts = vec![
            (
                book.book_url.clone(),
                String::new(),
                RuleContext {
                    variables: variables.lock().unwrap().clone(),
                    book: Some(book),
                },
            ),
            (
                String::new(),
                String::new(),
                RuleContext {
                    variables: source_variables.lock().unwrap().clone(),
                    book: None,
                },
            ),
            (
                book_url.to_string(),
                chapter_url.to_string(),
                RuleContext {
                    variables: chapter_variables.lock().unwrap().clone(),
                    book: None,
                },
            ),
        ];
        self.db
            .save_core_result(&source, &contexts, None, Some((&chapter_to_save, &content)))
            .map_err(|e| format!("保存完整正文失败或书源已变更: {e}"))?;
        Ok(content)
    }

    pub fn new_validation_session(&self) -> Result<ValidationSession, String> {
        let mem_db = Database::new_in_memory().map_err(|e| format!("初始化验证内存库失败: {e}"))?;
        let isolated_network = NetworkClient::new_public_only().map_err(|e| format!("初始化验证网络失败: {e}"))?;
        Ok(ValidationSession {
            crawler: Self::new(isolated_network, mem_db),
        })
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
        let chapters = tokio::time::timeout(Duration::from_secs(16), toc_fut)
            .await
            .map_err(|_| "目录解析超时".to_string())??;
        if chapters.is_empty() {
            return Err("目录章节为空".into());
        }
        Ok((hits.len(), Some(chapters.len())))
    }

    pub async fn shutdown(&self) {}
}

/// 书源发现页 JSON 常见宽松写法：单引号、无引号键、字符串内裸换行。
fn parse_explore_json(text: &str) -> Option<serde_json::Value> {
    serde_json::from_str(text).ok()
        .or_else(|| json5::from_str(text).ok())
        .or_else(|| serde_json::from_str(&escape_control_in_strings(text)).ok())
        .or_else(|| json5::from_str(&escape_control_in_strings(text)).ok())
}

/// GSON 会把字符串里的裸换行原样写出，标准 JSON 不允许。
fn escape_control_in_strings(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let (mut in_string, mut escaped) = (false, false);
    for ch in text.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            } else if ch.is_control() {
                match ch {
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    _ => out.push_str(&format!("\\u{:04x}", ch as u32)),
                }
                continue;
            }
        } else if ch == '"' {
            in_string = true;
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn build_request(source: &BookSource, keyword: &str) -> Result<SourceRequest, String> {
        build_search_request(source, keyword, &NetworkClient::new().unwrap())
    }

    // 只使用回环HTTP及内嵌HTML，验证真实搜索调用构造的请求，不访问外部书源。
    async fn assert_search_request(template: &str, expected_path: &str) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let template = template.replace("{origin}", &origin);
        let response = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 1024];
            while !request.windows(4).any(|part| part == b"\r\n\r\n") {
                let length = socket.read(&mut buffer).await.unwrap();
                assert!(length > 0);
                request.extend_from_slice(&buffer[..length]);
            }
            let html = "<div class='book'><a href='/book/1'>测试书籍</a></div>";
            let http = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                html.len(), html
            );
            socket.write_all(http.as_bytes()).await.unwrap();
            String::from_utf8(request).unwrap().lines().next().unwrap().to_string()
        });
        let source = BookSource {
            book_source_name: "回环测试源".to_string(),
            book_source_url: format!("{origin}/books/"),
            search_url: Some(template.clone()),
            rule_search: Some(RuleSearch {
                book_list: Some(".book".to_string()),
                name: Some("a@text".to_string()),
                book_url: Some("a@href".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let crawler = Crawler::new(NetworkClient::new().unwrap(), Database::new_in_memory().unwrap());
        let books = tokio::time::timeout(
            std::time::Duration::from_secs(5), crawler.search_single_source(&source, "三体")
        ).await.unwrap().unwrap();
        assert_eq!(response.await.unwrap(), format!("GET {expected_path} HTTP/1.1"));
        assert_eq!(books.len(), 1);
        assert_eq!(books[0].name, "测试书籍");
        assert_eq!(books[0].book_url, format!("{origin}/book/1"));
        assert_eq!(source.search_url.as_deref(), Some(template.as_str()));
    }

    #[tokio::test]
    async fn test_root_relative_search_url_uses_source_origin() {
        assert_search_request("/?s={{key}}", "/?s=%E4%B8%89%E4%BD%93").await;
    }

    #[tokio::test]
    async fn test_search_url_relative_and_absolute_controls() {
        for (template, path) in [
            ("search?s={{key}}", "/books/search?s=%E4%B8%89%E4%BD%93"),
            ("?s={{key}}", "/books/?s=%E4%B8%89%E4%BD%93"),
            ("{origin}/search?s={{key}}", "/search?s=%E4%B8%89%E4%BD%93"),
        ] {
            assert_search_request(template, path).await;
        }
    }

    // 捕获完整 HTTP 请求（含 body），验证 Legado searchUrl 的 `,{...}` 扩展。
    async fn capture_search_request(search_url: String, header: Option<String>) -> Vec<u8> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let search_url = search_url.replace("{origin}", &origin);
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let length = socket.read(&mut buffer).await.unwrap();
                if length == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..length]);
                if request.windows(4).any(|part| part == b"\r\n\r\n") {
                    let head_end = request.windows(4).position(|part| part == b"\r\n\r\n").unwrap() + 4;
                    let head = String::from_utf8_lossy(&request[..head_end]).to_lowercase();
                    let length = head
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length:"))
                        .and_then(|value| value.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if request.len() >= head_end + length {
                        break;
                    }
                }
            }
            let html = "<div class='book'><a href='/book/1'>测试书籍</a></div>";
            let http = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                html.len(), html
            );
            socket.write_all(http.as_bytes()).await.unwrap();
            request
        });
        let source = BookSource {
            book_source_name: "回环测试源".to_string(),
            book_source_url: format!("{origin}/books/"),
            search_url: Some(search_url),
            header,
            rule_search: Some(RuleSearch {
                book_list: Some(".book".to_string()),
                name: Some("a@text".to_string()),
                book_url: Some("a@href".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let crawler = Crawler::new(NetworkClient::new().unwrap(), Database::new_in_memory().unwrap());
        let books = tokio::time::timeout(
            std::time::Duration::from_secs(5), crawler.search_single_source(&source, "三体")
        ).await.unwrap().unwrap();
        assert_eq!(books.len(), 1);
        server.await.unwrap()
    }

    #[tokio::test]
    async fn test_legado_post_search_extension_and_charset() {
        let request = capture_search_request(
            "/search.php,{\"method\":\"POST\",\"body\":\"searchkey={{key}}&pageNo={{page}}\",\"charset\":\"GBK\",\"headers\":{\"Referer\":\"https://ref.test/\"}}".to_string(),
            None,
        ).await;
        let split = request.windows(4).position(|part| part == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(&request[..split]).to_string();
        let body = &request[split + 4..];
        assert!(head.starts_with("POST /search.php HTTP/1.1"), "{head}");
        let lower = head.to_lowercase();
        assert!(lower.contains("content-type: application/x-www-form-urlencoded; charset=gbk"), "{head}");
        assert!(lower.contains("referer: https://ref.test/"), "{head}");
        assert_eq!(body, b"searchkey=%C8%FD%CC%E5&pageNo=1");
    }

    #[tokio::test]
    async fn test_legado_get_query_options_and_empty_post() {
        let request = capture_search_request(
            "/search?q={{key}}&page={{page}}, {\"retry\":1}".to_string(),
            None,
        ).await;
        assert!(String::from_utf8_lossy(&request).starts_with("GET /search?q=%E4%B8%89%E4%BD%93&page=1 HTTP/1.1"));
        let request = capture_search_request("/search, {\"method\":\"post\"}".to_string(), None).await;
        assert!(String::from_utf8_lossy(&request).starts_with("POST /search HTTP/1.1"));
    }

    #[test]
    fn test_js_search_url_runs_without_dropping_unsupported_host_calls() {
        let mut source = BookSource {
            book_source_url: "https://source.test".to_string(),
            search_url: Some("@js:source.getKey()+'/search?q='+encodeURIComponent(key)".to_string()),
            ..Default::default()
        };
        assert_eq!(build_request(&source, "三体").unwrap().url, "https://source.test/search?q=%E4%B8%89%E4%BD%93");
        source.search_url = Some("{{cookie.removeCookie(source.getKey())}}/search?q={{key}}".into());
        assert_eq!(build_request(&source, "三体").unwrap().url, "https://source.test/search?q=%E4%B8%89%E4%BD%93");
        source.search_url = Some("{{java.webView()}}/search?q={{key}}".into());
        assert!(build_request(&source, "三体").err().unwrap().contains("JavaScript"));
    }

    #[test]
    fn test_js_generated_request_keeps_user_template_text_literal() {
        let mut source = BookSource { book_source_url: "https://s.test".into(),
            search_url: Some("@js:source.getKey()+'/search?q='+key".into()), ..Default::default() };
        let key = "三体{{page}}{{key}}";
        assert_eq!(build_request(&source, key).unwrap().url, format!("https://s.test/search?q={key}"));
        source.search_url = Some("@js:source.getKey()+'/search,'+JSON.stringify({method:'POST',body:'q='+encodeURIComponent(key)})".into());
        let fields: Vec<_> = url::form_urlencoded::parse(&build_request(&source, key).unwrap().body.unwrap()).into_owned().collect();
        assert_eq!(fields, vec![("q".into(), key.into())]);
    }

    #[test]
    fn test_search_page_macro_and_post_without_body() {
        let mut source = BookSource {
            book_source_url: "https://s.test".to_string(),
            search_url: Some("/search?q={{key}}&page={{page}}".to_string()),
            ..Default::default()
        };
        let request = build_request(&source, "三体").unwrap();
        assert_eq!(request.url, "https://s.test/search?q=%E4%B8%89%E4%BD%93&page=1");
        source.search_url = Some(r#"/search, {"method":"POST"}"#.to_string());
        let request = build_request(&source, "三体").unwrap();
        assert_eq!(request.url, "https://s.test/search");
        assert!(request.body.is_some(), "不能把无body的POST悄悄改成GET");
    }

    #[test]
    fn test_search_does_not_silently_drop_javascript_or_invalid_headers() {
        let mut source = BookSource {
            book_source_url: "https://s.test".to_string(),
            search_url: Some("{{java.getCookie()}}/search?q={{key}}".to_string()),
            ..Default::default()
        };
        assert!(build_request(&source, "三体").is_err());
        source.search_url = Some("/search?q={{key}}".to_string());
        source.header = Some(r#"{"X-Test":"bad\r\nvalue"}"#.to_string());
        assert!(build_request(&source, "三体").is_err());
    }

    #[test]
    fn test_json5_request_options_headers_and_empty_charset_keep_validation() {
        let mut source = BookSource {
            book_source_url:"https://source.test".into(),
            header:Some("{'User-Agent':'original-UA', Referer:'https://source.test/'}".into()),
            search_url:Some("/search, {method:'POST',charset:'',body:'searchkey={{key}}&page={{page}}',headers:\"{os:'pc'}\",}".into()),
            ..Default::default()
        };
        let request = build_request(&source, "三体 & +").unwrap();
        assert_eq!(request.url, "https://source.test/search");
        assert_eq!(request.headers["os"], "pc");
        assert_eq!(request.headers["referer"], "https://source.test/");
        let body = request.body.unwrap();
        let fields: Vec<_> = url::form_urlencoded::parse(&body).into_owned().collect();
        assert_eq!(fields, vec![("searchkey".into(), "三体 & +".into()), ("page".into(), "1".into())]);
        for options in ["{webView:true}", "{method:'DELETE'}", "{headers:{Bad:1}}", "{headers:{'X-Bad':'one\\r\\nX-Injected: two'}}"] {
            source.search_url = Some(format!("/search,{options}"));
            assert!(build_request(&source, "三体").is_err(), "不应接受: {options}");
        }
        // 选项 JSON 无法解析时按 Legado 的容错忽略选项，仍按基础 URL 请求。
        for options in ["{headers:java.ajax('https://other.test')}", "{body:'id'='search-form'}"] {
            source.search_url = Some(format!("/search,{options}"));
            assert!(build_request(&source, "三体").unwrap().body.is_none(), "应忽略: {options}");
        }
        assert!(parse_request_json("{x:'[[[{{{',/* [ { */ y:{a:1},}").is_ok());
        assert!(parse_request_json(&format!("{}0{}", "[".repeat(17), "]".repeat(17))).unwrap_err().contains("16层"));
        assert!(parse_request_json(&" ".repeat(128 * 1024 + 1)).unwrap_err().contains("大小限制"));
    }

    #[test]
    fn test_pure_variable_init_preserves_the_detail_document_and_field_effects() {
        let source: BookSource = serde_json::from_value(serde_json::json!({
            "bookSourceUrl":"https://source.test", "bookSourceName":"init回归",
            "ruleBookInfo":{"init":"@put:{n:'h1@text',a:'.author@text'}", "name":"@get:{n}","author":"@get:{a}","intro":".intro@text","tocUrl":"a@href"}
        })).unwrap();
        let client = NetworkClient::new().unwrap();
        let mut rules = SourceRules::new(&source, &client, "https://source.test/book/1");
        let html = "<h1>三体</h1><span class='author'>刘慈欣</span><p class='intro'>科幻</p><a href='/toc'>目录</a>";
        let book = parse_book_info(html, &source, &mut rules, SearchBook::default()).unwrap();
        assert_eq!(book.name, "三体");
        assert_eq!(book.author, "刘慈欣");
        assert_eq!(book.intro.as_deref(), Some("科幻"));
        assert_eq!(book.toc_url.as_deref(), Some("https://source.test/toc"));
    }

    #[test]
    fn test_bare_json_body_templates_keep_types_and_never_reexecute_keyword_text() {
        let mut source = BookSource { book_source_url:"https://source.test".into(), ..Default::default() };
        let key = "三体\"\\\n{{page}}{{java.put('injected','yes')}}";
        for body in [
            r#"{"method":"POST","body":{"keyword":{{key}},"pageIndex":{{page}},"quoted":"{{key}}","pageString":"{{page}}"}}"#,
            r#"{"method":"POST","body":"{keyword:{{key}},pageIndex:{{page}},quoted:'{{key}}',pageString:'{{page}}'}"}"#,
        ] {
            source.search_url = Some(format!("/search?q={{{{key}}}},{body}"));
            let request = build_request(&source, key).unwrap();
            assert_eq!(request.headers[reqwest::header::CONTENT_TYPE], "application/json");
            let body: serde_json::Value = serde_json::from_slice(&request.body.unwrap()).unwrap();
            assert_eq!(body["keyword"], key);
            assert_eq!(body["quoted"], key);
            assert_eq!(body["pageIndex"], 1);
            assert_eq!(body["pageString"], "1");
        }
        let client = NetworkClient::new().unwrap();
        let mut rules = SourceRules::new(&source, &client, &source.book_source_url);
        rules.key = key;
        rules.page = 7;
        let request = build_source_request("/search,{method:'POST',body:{keyword:{{key}},pageIndex:{{page}}}}", &rules, true, &Default::default()).unwrap();
        let body: serde_json::Value = serde_json::from_slice(&request.body.unwrap()).unwrap();
        assert_eq!(body["pageIndex"], 7);
        assert!(rules.variables.lock().unwrap().is_empty());
        let literal = "/search,{method:'POST',body:{keyword:'{{key}}'}}";
        let request = build_source_request(literal, &rules, false, &Default::default()).unwrap();
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&request.body.unwrap()).unwrap()["keyword"], "{{key}}");
        assert!(build_source_request("/search,{body:{keyword:{{key}}}}", &rules, false, &Default::default()).unwrap().body.is_none());
        assert!(parse_request_json("{headers:java.ajax('https://other.test')}").is_err());
        assert_eq!(quote_json_templates("{x:{{key}}, /* '\" {{page}} */ y:{{page}}}", 7), "{x:\"{{key}}\", /* '\" {{page}} */ y:7}");
    }

    #[test]
    fn test_escape_charset_is_utf16_field_escaping_not_a_byte_codec() {
        assert_eq!(escape_field("三体 A_+😀"), "%u4e09%u4f53%20A%5f%2b%ud83d%ude00");
        let mut source = BookSource { book_source_url:"https://source.test".into(),
            search_url:Some("/search?q={{key}}&page={{page}},{charset:'escape'}".into()), ..Default::default() };
        assert_eq!(build_request(&source, "三体 &").unwrap().url, "https://source.test/search?q=%u4e09%u4f53%20%26&page=1");
        source.search_url = Some("/search,{method:'POST',charset:'escape',body:'q={{key}}&fixed=A_+B'}".into());
        let request = build_request(&source, "三体 &").unwrap();
        assert_eq!(request.headers[reqwest::header::CONTENT_TYPE], "application/x-www-form-urlencoded; charset=UTF-8");
        assert_eq!(String::from_utf8(request.body.unwrap()).unwrap(), "q=%u4e09%u4f53%20%26&fixed=A%5f%20B");
    }

    #[test]
    fn test_form_fields_and_json_body_keep_keyword_literal() {
        let mut source = BookSource {
            book_source_url: "https://s.test".to_string(),
            search_url: Some(r#"/search, {"method":"post","body":"q={{key}}&space=a+b&plus=%2B&submit=搜索"}"#.to_string()),
            ..Default::default()
        };
        let key = "三体 & + %2B {{literal}} {{page}}";
        let request = build_request(&source, key).unwrap();
        let body = request.body.unwrap();
        let fields: Vec<_> = url::form_urlencoded::parse(&body).into_owned().collect();
        assert_eq!(fields, vec![("q".into(), key.into()), ("space".into(), "a b".into()), ("plus".into(), "+".into()), ("submit".into(), "搜索".into())]);
        source.search_url = Some(r#"/search, {"method":"POST","body":"{\"q\":\"{{key}}\"}","headers":{"Content-Type":"application/json","X-Test":"comma,{not-options}"}}"#.to_string());
        let key = "三体\"\\\n{{page}}";
        let request = build_request(&source, key).unwrap();
        let body: serde_json::Value = serde_json::from_slice(&request.body.unwrap()).unwrap();
        assert_eq!(body["q"], key);
    }

    #[test]
    fn test_charset_query_and_invalid_request_options() {
        let mut source = BookSource {
            book_source_url: "https://s.test".to_string(),
            search_url: Some(r#"/search?q={{key}}, {"charset":"GBK"}"#.to_string()),
            ..Default::default()
        };
        assert_eq!(build_request(&source, "三体").unwrap().url, "https://s.test/search?q=%C8%FD%CC%E5");
        for raw in [
            r#"/search, {"charset":"unknown"}"#,
            r#"/search, {"method":"PUT"}"#,
            r#"/search, {"method":"GET","body":"q={{key}}"}"#,
            r#"/search, {"method":"POST","body":"q={{java.getCookie()}}"}"#,
            r#"/search, {"webView":true}"#,
        ] {
            source.search_url = Some(raw.to_string());
            assert!(build_request(&source, "三体").is_err(), "{raw}");
        }
        // 选项 JSON 截断时忽略选项，按基础 URL 请求。
        source.search_url = Some(r#"/search, {"method":"POST""#.into());
        assert_eq!(build_request(&source, "三体").unwrap().url, "https://s.test/search");
    }

    #[test]
    fn test_css_search_table_items_and_field_chains() {
        let html = r#"<table><tr><th>书名</th></tr><tr><td><h2><a href="/1">三体</a></h2></td><td><a href="/renwu/liu/">刘慈欣</a></td></tr></table>"#;
        let source = BookSource { book_source_url: "https://s.test".to_string(), ..Default::default() };
        let rule = RuleSearch {
            book_list: Some("tr!0||.missing".to_string()),
            name: Some("h2@a.0@text".to_string()),
            author: Some("[href*=/renwu/]@text".to_string()),
            book_url: Some("h2@a@href".to_string()),
            ..Default::default()
        };
        let client = NetworkClient::new().unwrap();
        let mut rules = SourceRules::new(&source, &client, &source.book_source_url);
        let books = parse_books_from_html(html, &rule, &source, &mut rules, &Database::new_in_memory().unwrap()).unwrap();
        assert_eq!(books.len(), 1);
        assert_eq!(books[0].name, "三体");
        assert_eq!(books[0].author, "刘慈欣");
        assert_eq!(books[0].book_url, "https://s.test/1");
    }

    #[test]
    fn test_json_search_response_items_use_jsonpath_rules() {
        let html = r#"{"data":{"books":[{"title":"三体","url":"https://s.test/1","author":"刘慈欣"},{"title":"三体2","url":"/2","author":"刘慈欣"}]}}"#;
        let source = BookSource {
            book_source_url: "https://s.test".to_string(),
            ..Default::default()
        };
        let rule = RuleSearch {
            book_list: Some("$.data.books[*]".to_string()),
            name: Some("$.title".to_string()),
            author: Some("$.author".to_string()),
            book_url: Some("$.url".to_string()),
            ..Default::default()
        };
        let client = NetworkClient::new().unwrap();
        let mut rules = SourceRules::new(&source, &client, &source.book_source_url);
        let books = parse_books_from_html(html, &rule, &source, &mut rules, &Database::new_in_memory().unwrap()).unwrap();
        assert_eq!(books.len(), 2);
        assert_eq!(books[0].name, "三体");
        assert_eq!(books[0].author, "刘慈欣");
        assert_eq!(books[1].book_url, "https://s.test/2");
    }

    #[test]
    fn test_json_search_array_node_and_plain_relative_book_url() {
        // JSON 内容里的 {$.x} 按 Legado 作为内嵌表达式展开为书籍地址。
        let html = r#"{"status":"1","searchResult":{"count":"1","data":[{"bookId":"7304","bookName":"斗罗大陆之龙王穿越"}]}}"#;
        let source = BookSource {
            book_source_url: "https://hareading.com".to_string(),
            ..Default::default()
        };
        let rule = RuleSearch {
            book_list: Some("$.searchResult.data".to_string()),
            name: Some("$.bookName".to_string()),
            book_url: Some("/books?bookId={$.bookId}".to_string()),
            ..Default::default()
        };
        let client = NetworkClient::new().unwrap();
        let mut rules = SourceRules::new(&source, &client, &source.book_source_url);
        // 单花括号 + 前导斜杠在 Legado 里按 XPath 处理，提取为空；此时回退当前页地址而不是丢书。
        let books = parse_books_from_html(html, &rule, &source, &mut rules, &Database::new_in_memory().unwrap()).unwrap();
        assert_eq!(books.len(), 1);
        assert_eq!(books[0].name, "斗罗大陆之龙王穿越");
        assert_eq!(books[0].book_url, "https://hareading.com/books?bookId=7304");
    }

    #[tokio::test]
    async fn test_script_search_toc_ajax_content_and_cache_pipeline() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut paths = Vec::new();
            for _ in 0..5 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut data = Vec::new();
                let mut buffer = [0; 2048];
                while !data.windows(4).any(|v| v == b"\r\n\r\n") {
                    let read = socket.read(&mut buffer).await.unwrap();
                    assert!(read > 0);
                    data.extend_from_slice(&buffer[..read]);
                }
                let request = String::from_utf8(data).unwrap();
                let path = request.split_whitespace().nth(1).unwrap().to_string();
                assert!(request.to_lowercase().contains("x-dynamic: inherited"));
                let body = match path.as_str() {
                    "/search?q=%E4%B8%89%E4%BD%93" => "<div class='book'><a href='/book'>三体</a><span>刘慈欣</span></div>",
                    "/book" => "<a href='/toc'>章节列表</a>",
                    "/toc" => "<ul class='first'><li><a href='/ch1'>第一章</a></li></ul>",
                    "/more" => {
                        assert!(request.to_lowercase().contains("referer:"));
                        assert!(request.contains("reader=ok"), "脚本与普通请求必须共用本站cookie");
                        "<ul><li><a href='/ch2'>第二章</a></li></ul>"
                    },
                    "/ch1" => r#"{"text":"第一段正文"}"#,
                    other => panic!("意外请求: {other}"),
                };
                let response = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nSet-Cookie: reader=ok; Path=/\r\nConnection: close\r\n\r\n{body}", body.len());
                socket.write_all(response.as_bytes()).await.unwrap();
                paths.push(path);
            }
            paths
        });
        let source = BookSource {
            book_source_url: origin.clone(), book_source_name: "脚本回归源".into(),
            header: Some("@js:JSON.stringify({'X-Dynamic':'inherited','Referer':source.getKey()})".into()),
            search_url: Some("{{source.getKey()}}/search?q={{key}}".into()),
            rule_search: Some(RuleSearch { book_list: Some(".book".into()), name: Some("a@text".into()),
                author: Some("span@text".into()), book_url: Some("a@href".into()), ..Default::default() }),
            rule_book_info: Some(crate::types::RuleBookInfo { toc_url: Some("text.章节列表@href".into()), ..Default::default() }),
            rule_toc: Some(crate::types::RuleToc {
                chapter_list: Some(r#"<js>list=[];list1=java.getElements('.first');list2=java.ajax(source.getKey()+'/more,'+JSON.stringify({headers:{Referer:baseUrl}}));list=list.concat(list1).concat(list2);list.join('')</js>li a"#.into()),
                chapter_name: Some("text".into()), chapter_url: Some("href".into()), ..Default::default() }),
            rule_content: Some(crate::types::RuleContent { content: Some("$.text@js:result+'\\n'+java.base64Decode('5LiJ5L2T')".into()), ..Default::default() }),
            ..Default::default()
        };
        let db = Database::new_in_memory().unwrap();
        db.save_book_source(&source).unwrap();
        let crawler = Crawler::new(NetworkClient::new().unwrap(), db.clone());
        let books = crawler.search_single_source(&source, "三体").await.unwrap();
        assert_eq!((&books[0].name, &books[0].author), (&"三体".into(), &"刘慈欣".into()));
        let chapters = crawler.get_chapter_list(&books[0].book_url, Some(&origin)).await.unwrap();
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[1].url, format!("{origin}/ch2"));
        assert_eq!(chapters[0].base_url.as_deref(), Some(format!("{origin}/toc").as_str()));
        let content = crawler.get_chapter_content(&books[0].book_url, &chapters[0].url, 0, Some(&origin)).await.unwrap();
        assert!(content.contains("第一段正文") && content.contains("三体"));
        assert_eq!(crawler.get_chapter_content(&books[0].book_url, &chapters[0].url, 0, Some(&origin)).await.unwrap(), content);
        assert_eq!(server.await.unwrap().len(), 5);
    }

    #[test]
    fn test_script_field_error_is_not_an_empty_search_result() {
        let source = BookSource { book_source_url: "https://s.test".into(), ..Default::default() };
        let client = NetworkClient::new().unwrap();
        let mut rules = SourceRules::new(&source, &client, &source.book_source_url);
        let rule = RuleSearch { book_list: Some("$.items".into()), name: Some("$.title@js:throw new Error('规则坏了')".into()),
            book_url: Some("$.url".into()), ..Default::default() };
        assert!(parse_books_from_html(r#"{"items":[{"title":"三体","url":"/1"}]}"#, &rule, &source, &mut rules, &Database::new_in_memory().unwrap()).unwrap_err().contains("规则坏了"));
    }

    struct TestServer {
        origin: String,
        requests: Arc<Mutex<Vec<String>>>,
        task: tokio::task::JoinHandle<()>,
    }

    impl Drop for TestServer {
        fn drop(&mut self) { self.task.abort(); }
    }

    impl TestServer {
        async fn new(handler: impl Fn(&str, &str) -> (u16, String) + Send + 'static) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let origin = format!("http://{}", listener.local_addr().unwrap());
            let requests = Arc::new(Mutex::new(Vec::new()));
            let log = requests.clone();
            let task = tokio::spawn(async move {
                loop {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    let mut data = Vec::new();
                    let mut buffer = [0; 4096];
                    loop {
                        let read = socket.read(&mut buffer).await.unwrap();
                        assert!(read > 0);
                        data.extend_from_slice(&buffer[..read]);
                        if let Some(end) = data.windows(4).position(|s| s == b"\r\n\r\n") {
                            let head = String::from_utf8_lossy(&data[..end]).to_lowercase();
                            let length = head.lines().find_map(|s| s.strip_prefix("content-length:"))
                                .and_then(|s| s.trim().parse::<usize>().ok()).unwrap_or(0);
                            if data.len() >= end + 4 + length { break; }
                        }
                    }
                    let raw = String::from_utf8(data).unwrap();
                    let path = raw.split_whitespace().nth(1).unwrap();
                    let (status, body) = handler(path, &raw);
                    let location = if status == 302 { format!("Location: {body}\r\n") } else { String::new() };
                    let response = format!("HTTP/1.1 {status} Test\r\n{location}Content-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                    log.lock().unwrap().push(raw);
                    socket.write_all(response.as_bytes()).await.unwrap();
                }
            });
            Self { origin, requests, task }
        }
    }

    fn paged_source(origin: &str) -> BookSource {
        BookSource {
            book_source_url: origin.into(), book_source_name: "回环分页源".into(),
            rule_toc: Some(crate::types::RuleToc {
                chapter_list: Some("#toc a".into()), chapter_name: Some("text".into()),
                chapter_url: Some("href".into()), next_toc_url: Some("#next@href".into()), ..Default::default()
            }),
            rule_content: Some(crate::types::RuleContent {
                content: Some("#body".into()), next_content_url: Some("#next@href".into()), ..Default::default()
            }), ..Default::default()
        }
    }

    #[tokio::test]
    async fn test_search_detail_post_and_chapter_variables_are_isolated_across_crawlers() {
        let server = TestServer::new(|path, raw| {
            let body = raw.split_once("\r\n\r\n").unwrap().1;
            let html = if path.starts_with("/search?") {
                assert!(raw.to_lowercase().contains("x-phase: initial"));
                serde_json::json!({"items":[
                    {"id":"A", "name":"三体A", "author":"刘慈欣", "url":"/book/A", "intro":"介绍A"},
                    {"id":"B", "name":"三体B", "author":"刘慈欣", "url":"/book/B", "intro":"介绍B"}
                ]}).to_string()
            } else if let Some(id) = path.strip_prefix("/book/") {
                assert!(raw.to_lowercase().contains("x-phase: saved"));
                serde_json::json!({"toc":"/wrong", "data":{"intro":"详情", "toc":format!("/toc/{id}")}}).to_string()
            } else if let Some(id) = path.strip_prefix("/toc/") {
                assert!(raw.starts_with("POST ") && raw.to_lowercase().contains("x-source: source"));
                assert!(raw.to_lowercase().contains("x-phase: saved"));
                assert_eq!(body, format!("id={id}"));
                serde_json::json!({"chapters":[
                    {"title":format!("第一章{id}"), "url":"/read", "c":"1"},
                    {"title":format!("第二章{id}"), "url":"/read", "c":"2"}
                ]}).to_string()
            } else if path == "/read" {
                assert!(raw.starts_with("POST "));
                assert!(raw.to_lowercase().contains("x-phase: saved"));
                serde_json::json!({"text":format!("正文{body}")}).to_string()
            } else { panic!("不应访问: {path}"); };
            (200, html)
        }).await;
        let source: BookSource = serde_json::from_value(serde_json::json!({
            "bookSourceUrl":server.origin, "bookSourceName":"变量回归源",
            "header":"@js:JSON.stringify({'X-Phase':source.getVariable()||'initial'})",
            "searchUrl":"@js:java.put('token','request');source.put('shared','source');source.setVariable('saved');source.getKey()+'/search?q='+encodeURIComponent(key)",
            "ruleSearch":{
                "bookList":"items", "name":"@put:{\"id\":\"id\"}name",
                "author":"@js:if(!book.name)throw new Error('书名未传递');java.getString('author')",
                "kind":"@js:if(java.get('id')==='A')java.put('onlyA','A');'科幻'",
                "wordCount":"@js:book.kind", "intro":"@put:{\"detail\":\"url\"}intro", "bookUrl":"@get:{detail}"
            },
            "ruleBookInfo":{
                "init":"data", "intro":"@put:{\"toc\":\"toc\"}intro",
                "tocUrl":"@js:if(java.get('token')!=='request'||java.get('onlyA')!==(java.get('id')==='A'?'A':''))throw new Error('变量串书');java.get('toc')+','+JSON.stringify({method:'POST',body:'id='+java.get('id'),headers:{'X-Source':source.get('shared')}})"
            },
            "ruleToc":{
                "chapterList":"chapters", "chapterName":"@put:{\"c\":\"c\"}title",
                "chapterUrl":"@js:java.getString('url')+','+JSON.stringify({method:'POST',body:'book='+java.get('id')+'&c='+java.get('c')})"
            },
            "ruleContent":{
                "content":"text@js:if(java.get('seen'))throw new Error('章节变量串章');java.put('seen','yes');result+'|'+java.get('id')+'|'+java.get('c')+'|'+title+'|'+source.get('shared')"
            }
        })).unwrap();
        let db = Database::new_in_memory().unwrap();
        db.save_book_source(&source).unwrap();
        let crawler = Crawler::new(NetworkClient::new().unwrap(), db.clone());
        let books = crawler.search_single_source(&source, "三体").await.unwrap();
        assert_eq!(books.len(), 2);
        assert_eq!(books[0].author, "刘慈欣");
        assert_eq!(books[1].word_count.as_deref(), Some("科幻"));
        drop(crawler);
        for (id, book) in ["A", "B"].into_iter().zip(&books) {
            let crawler = Crawler::new(NetworkClient::new().unwrap(), db.clone());
            let chapters = crawler.get_chapter_list(&book.book_url, Some(&server.origin)).await.unwrap();
            assert_eq!(chapters.len(), 2);
            for chapter in &chapters {
                let crawler = Crawler::new(NetworkClient::new().unwrap(), db.clone());
                let content = crawler.get_chapter_content(&book.book_url, &chapter.url, chapter.index, Some(&server.origin)).await.unwrap();
                assert!(content.contains(&format!("正文book={id}&c={}", chapter.index + 1)), "{content}");
                assert!(content.contains(&format!("|{id}|{}|{}|source", chapter.index + 1, chapter.title)), "{content}");
            }
            assert_eq!(db.get_rule_context(&server.origin, &book.book_url, "").unwrap().variables["id"], id);
        }
        assert_eq!(server.requests.lock().unwrap().len(), 9);
    }

    #[tokio::test]
    async fn test_continuous_pages_reverse_deduplicate_and_stop_at_next_chapter() {
        let server = TestServer::new(|path, _| (200, match path {
            "/book" => "<div id='toc'><a href='/read/d'>第四章</a><a href='/read/c'>第三章</a></div><a id='next' href='toc/2'>下一页</a>",
            "/toc/2" => "<div id='toc'><a href='/read/c#duplicate'>第三章</a><a href='/read/b'>第二章</a></div><a id='next' href='?page=3'>下一页</a>",
            "/toc/2?page=3" => "<div id='toc'><a href='/read/a'>第一章</a></div>",
            "/read/a" => "<div id='body'><p>第一段广告<br>小段</p></div><a id='next' href='a_2'>下一页</a>",
            "/read/a_2" => "<div id='body'><p>第二段广告</p></div><a id='next' href='b'>下一章</a>",
            other => panic!("不应请求其它章节: {other}"),
        }.into())).await;
        let mut source = paged_source(&server.origin);
        source.rule_toc.as_mut().unwrap().chapter_list = Some("-#toc a".into());
        source.rule_content.as_mut().unwrap().replace_regex = Some("@js:if(!result.includes('第一段')||!result.includes('第二段'))throw new Error('合并前替换');result.replace(/广告/g,'')".into());
        let db = Database::new_in_memory().unwrap();
        db.save_book_source(&source).unwrap();
        let crawler = Crawler::new(NetworkClient::new().unwrap(), db.clone());
        let book = format!("{}/book", server.origin);
        let chapters = crawler.get_chapter_list(&book, Some(&server.origin)).await.unwrap();
        assert_eq!(chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["第一章", "第二章", "第三章", "第四章"]);
        assert_eq!(chapters.iter().map(|c| c.index).collect::<Vec<_>>(), [0, 1, 2, 3]);
        let content = crawler.get_chapter_content(&book, &chapters[0].url, 0, Some(&server.origin)).await.unwrap();
        assert!(content.contains("第一段") && content.contains("第二段") && content.contains("小段") && !content.contains("广告"));
        assert_eq!(crawler.get_chapter_list(&book, Some(&server.origin)).await.unwrap().len(), 4);
        assert_eq!(crawler.get_chapter_content(&book, &chapters[0].url, 0, Some(&server.origin)).await.unwrap(), content);
        assert_eq!(server.requests.lock().unwrap().len(), 5);
    }

    #[tokio::test]
    async fn test_first_page_address_lists_keep_order_and_skip_duplicate_redirects() {
        let server = TestServer::new(|path, _| {
            if path == "/toc-alias" { return (302, "/book".into()); }
            if path == "/content-alias" { return (302, "/read/a".into()); }
            (200, match path {
                "/book" => "<div id='toc'><a href='/read/a'>第一章</a></div><div id='next'><a href='/book'>本页</a><a href='/toc-alias'>重复重定向</a><a href='/toc2'>第二页</a><a href='/toc2'>重复</a><a href='/toc3'>第三页</a></div>",
                "/toc2" => "<div id='toc'><a href='/read/b'>第二章</a></div>",
                "/toc3" => "<div id='toc'><a href='/read/c'>第三章</a></div>",
                "/read/a" => "<div id='body'>第一段</div><div id='next'><a href='/read/a'>本页</a><a href='/content-alias'>重复重定向</a><a href='a_2'>第二页</a><a href='a_3'>第三页</a></div>",
                "/read/a_2" => "<div id='body'>第二段</div>",
                "/read/a_3" => "<div id='body'>第三段</div>",
                other => panic!("不应请求: {other}"),
            }.into())
        }).await;
        let mut source = paged_source(&server.origin);
        source.rule_toc.as_mut().unwrap().next_toc_url = Some("@js:if(baseUrl.endsWith('/book'))java.getStringList('#next a@href');else throw new Error('不应继续提取多地址目录')".into());
        source.rule_content.as_mut().unwrap().next_content_url = Some("@js:if(baseUrl.endsWith('/read/a'))java.getStringList('#next a@href');else throw new Error('不应继续提取多地址正文')".into());
        let db = Database::new_in_memory().unwrap();
        db.save_book_source(&source).unwrap();
        let crawler = Crawler::new(NetworkClient::new().unwrap(), db);
        let book = format!("{}/book", server.origin);
        let chapters = crawler.get_chapter_list(&book, Some(&server.origin)).await.unwrap();
        assert_eq!(chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["第一章", "第二章", "第三章"]);
        let content = crawler.get_chapter_content(&book, &chapters[0].url, 0, Some(&server.origin)).await.unwrap();
        assert_eq!(content.matches("第一段").count(), 1);
        assert!(content.find("第一段") < content.find("第二段") && content.find("第二段") < content.find("第三段"));
        assert_eq!(server.requests.lock().unwrap().len(), 10);
    }

    #[tokio::test]
    async fn test_later_page_http_failure_does_not_cache_and_empty_page_keeps_partial_content() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let state = Arc::new(AtomicUsize::new(0));
        let control = state.clone();
        let server = TestServer::new(move |path, _| {
            let state = control.load(Ordering::Relaxed);
            if (path == "/toc2" && state == 0) || (path == "/read/a_2" && state == 1) {
                return (500, "正常HTTP故障".into());
            }
            (200, match path {
                "/book" => "<div id='toc'><a href='/read/a'>第一章</a></div><a id='next' href='/toc2'>下页</a>",
                "/toc2" => "<div id='toc'><a href='/read/b'>第二章</a></div>",
                "/read/a" => "<div id='body'>第一段</div><a id='next' href='a_2'>下页</a>",
                "/read/a_2" if state == 2 => "<title>页面成功但正文缺失</title>",
                "/read/a_2" => "<div id='body'>第二段</div><a id='next' href='b'>下一章</a>",
                other => panic!("不应请求: {other}"),
            }.into())
        }).await;
        let source = paged_source(&server.origin);
        let db = Database::new_in_memory().unwrap();
        db.save_book_source(&source).unwrap();
        let crawler = Crawler::new(NetworkClient::new().unwrap(), db.clone());
        let book = format!("{}/book", server.origin);
        assert!(crawler.get_chapter_list(&book, Some(&server.origin)).await.unwrap_err().contains("500"));
        assert!(!db.has_current_chapter_list(&book, &server.origin).unwrap());
        assert!(db.get_cached_chapter_list(&book).unwrap().is_none());
        state.store(1, Ordering::Relaxed);
        let chapters = crawler.get_chapter_list(&book, Some(&server.origin)).await.unwrap();
        assert!(crawler.get_chapter_content(&book, &chapters[0].url, 0, Some(&server.origin)).await.unwrap_err().contains("500"));
        assert!(db.get_cached_chapter_content(&book, 0).unwrap().is_none());
        // 与 Legado 一致：后续页为空只结束分页，保留已抓到的第一页。
        state.store(2, Ordering::Relaxed);
        let partial = crawler.get_chapter_content(&book, &chapters[0].url, 0, Some(&server.origin)).await.unwrap();
        assert_eq!(partial.matches("第一段").count(), 1);
        assert!(!partial.contains("第二段"));
        assert_eq!(db.get_cached_chapter_content(&book, 0).unwrap().as_deref(), Some(partial.as_str()));
        // 新库重跑，验证完整分页仍能取到两页。
        let db2 = Database::new_in_memory().unwrap();
        db2.save_book_source(&source).unwrap();
        let crawler2 = Crawler::new(NetworkClient::new().unwrap(), db2);
        state.store(3, Ordering::Relaxed);
        let content = crawler2.get_chapter_content(&book, &chapters[0].url, 0, Some(&server.origin)).await.unwrap();
        assert!(content.contains("第一段") && content.contains("第二段"));
    }

    #[tokio::test]
    async fn test_unbounded_page_chains_fail_at_limits_without_caching() {
        let server = TestServer::new(|path, _| {
            let page = path.rsplit('/').next().unwrap().parse::<usize>().unwrap();
            (200, if path.starts_with("/toc/") {
                format!("<div id='toc'><a href='/page/{page}'>第{page}章</a></div><a id='next' href='/toc/{}'>下页</a>", page + 1)
            } else {
                format!("<div id='body'>第{page}页正文</div><a id='next' href='/page/{}'>下页</a>", page + 1)
            })
        }).await;
        let mut source = paged_source(&server.origin);
        source.rule_content.as_mut().unwrap().next_content_url = None;
        let db = Database::new_in_memory().unwrap();
        db.save_book_source(&source).unwrap();
        let crawler = Crawler::new(NetworkClient::new().unwrap(), db.clone());
        let book = format!("{}/toc/0", server.origin);
        assert!(crawler.get_chapter_list(&book, Some(&server.origin)).await.unwrap_err().contains("安全限制"));
        assert!(db.get_cached_chapter_list(&book).unwrap().is_none());
        source.rule_toc.as_mut().unwrap().next_toc_url = None;
        db.save_book_source(&source).unwrap();
        let chapters = crawler.get_chapter_list(&book, Some(&server.origin)).await.unwrap();
        assert_eq!(chapters.len(), 1);
        source.rule_content.as_mut().unwrap().next_content_url = Some("#next@href".into());
        db.save_book_source(&source).unwrap();
        let url = format!("{}/page/0", server.origin);
        assert!(crawler.get_chapter_content(&book, &url, 0, Some(&server.origin)).await.unwrap_err().contains("安全限制"));
        assert!(db.get_cached_chapter_content(&book, 0).unwrap().is_none());
        let mut budget = PageBudget::new(1);
        budget.deadline = Instant::now();
        assert!(budget.timeout().unwrap_err().contains("120秒"));
        assert!(PageBudget::new(1).record(MAX_CHAIN_BYTES + 1).is_err());
    }

    #[tokio::test]
    async fn test_mismatched_catalog_cannot_supply_another_chapters_variables_or_cache() {
        let source = paged_source("https://source.test");
        let db = Database::new_in_memory().unwrap();
        db.save_book_source(&source).unwrap();
        let book = "https://source.test/book";
        let chapters: Vec<_> = (0..2).map(|index| BookChapter {
            book_url: book.into(), url: format!("https://source.test/read/{index}"), index,
            title: format!("第{index}章"), ..Default::default()
        }).collect();
        db.save_chapter_list(book, &source.book_source_url, &chapters).unwrap();
        db.save_chapter_content(book, &source.book_source_url, 1, &chapters[0].url, "错误索引的旧缓存", "不能返回").unwrap();
        let crawler = Crawler::new(NetworkClient::new().unwrap(), db);
        let error = tokio::time::timeout(Duration::from_secs(2),
            crawler.get_chapter_content(book, &chapters[0].url, 1, Some(&source.book_source_url))).await.unwrap().unwrap_err();
        assert!(error.contains("不一致"));
        assert!(crawler.get_chapter_content(book, &chapters[0].url, -1, Some(&source.book_source_url)).await.is_err());
    }

    #[tokio::test]
    async fn test_all_volume_refresh_rejected_and_preserves_cached_content() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let state = Arc::new(AtomicUsize::new(0));
        let server_state = state.clone();
        let server = TestServer::new(move |path, _| {
            let phase = server_state.load(Ordering::Relaxed);
            (200, match path {
                "/book" if phase == 0 => "<div id='toc'><a href='/read/1'>第一章</a><a href='/read/2'>第二章</a></div>",
                "/book" => "<div id='toc'><a href='/vol/1' data-volume='1'>第一卷</a><a href='/vol/2' data-volume='1'>第二卷</a></div>",
                "/read/2" if phase == 0 => "<div id='body'>离线第二章完整正文</div>",
                other => panic!("意外请求: {other} (phase={phase})"),
            }.into())
        }).await;

        let mut source = paged_source(&server.origin);
        source.rule_toc.as_mut().unwrap().next_toc_url = None;
        source.rule_toc.as_mut().unwrap().extra.insert("isVolume".into(), serde_json::json!("a@data-volume"));
        let db = Database::new_in_memory().unwrap();
        db.save_book_source(&source).unwrap();
        let crawler = Crawler::new(NetworkClient::new().unwrap(), db.clone());
        let book = format!("{}/book", server.origin);

        let initial = crawler.get_chapter_list(&book, Some(&server.origin)).await.unwrap();
        assert_eq!(initial.len(), 2);
        let ch2_content = crawler.get_chapter_content(&book, &initial[1].url, 1, Some(&server.origin)).await.unwrap();
        assert!(ch2_content.contains("离线第二章完整正文"));

        state.store(1, Ordering::Relaxed);
        let refresh_err = crawler.refresh_chapter_list(&book, Some(&server.origin)).await.unwrap_err();
        assert!(
            refresh_err.contains("可读章节") || refresh_err.contains("为空"),
            "全卷名刷新应被拒绝: {refresh_err}"
        );

        // 断开模拟书源后，原目录及第二章离线缓存仍完整保留
        drop(server);
        assert_eq!(db.get_cached_chapter_list(&book).unwrap().unwrap().len(), 2);
        assert_eq!(
            crawler.get_chapter_content(&book, &initial[1].url, 1, Some(&source.book_source_url)).await.unwrap(),
            ch2_content
        );
    }

    #[tokio::test]
    async fn validation_session_blocks_private_search_and_toc_without_connecting() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let origin = format!("http://{addr}");
        let accepted = Arc::new(AtomicUsize::new(0));
        let accepted_task = accepted.clone();
        let server = tokio::spawn(async move {
            while let Ok((_sock, _)) = listener.accept().await {
                accepted_task.fetch_add(1, Ordering::SeqCst);
            }
        });

        let mut source = paged_source(&origin);
        source.search_url = Some("/search?q={{key}}".into());
        source.rule_search = Some(crate::types::RuleSearch {
            book_list: Some(".book".into()),
            name: Some("a@text".into()),
            book_url: Some("a@href".into()),
            ..Default::default()
        });
        let db = Database::new_in_memory().unwrap();
        db.save_book_source(&source).unwrap();
        let crawler = Crawler::new(NetworkClient::new().unwrap(), db);
        let session = crawler.new_validation_session().unwrap();
        session.crawler.db.save_book_source(&source).unwrap();

        let search_err = session.crawler.search_single_source(&source, "三体").await.unwrap_err();
        let toc_err = session.crawler.get_chapter_list(&format!("{origin}/book"), Some(&source.book_source_url)).await.unwrap_err();
        assert!(search_err.contains("安全") || search_err.contains("内网") || search_err.contains("重定向"), "search_err={search_err}");
        assert!(toc_err.contains("安全") || toc_err.contains("内网") || toc_err.contains("重定向"), "toc_err={toc_err}");

        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(accepted.load(Ordering::SeqCst), 0, "验证会话搜书与目录入口均不得向内网发起任何 TCP 连接");
        server.abort();
    }

    #[tokio::test]
    async fn get_chapter_content_in_flight_source_edit_allows_group_and_rejects_rule_change() {
        let gate = Arc::new(tokio::sync::Notify::new());
        let entered = Arc::new(tokio::sync::Notify::new());
        let gate_srv = gate.clone();
        let entered_srv = entered.clone();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let srv = tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0; 4096];
                let n = socket.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.split_whitespace().nth(1).unwrap().to_string();
                let (status, body) = match path.as_str() {
                    "/book" => (200, "<div id='toc'><a href='/read/1'>第一章</a><a href='/read/2'>第二章</a></div>"),
                    "/read/1" | "/read/2" => {
                        entered_srv.notify_waiters();
                        gate_srv.notified().await;
                        (200, "<div id='body'>旧规则抓到的正文</div>")
                    }
                    _ => (404, "not found"),
                };
                let resp = format!("HTTP/1.1 {status} OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                socket.write_all(resp.as_bytes()).await.unwrap();
            }
        });

        let mut source = paged_source(&origin);
        source.rule_toc.as_mut().unwrap().next_toc_url = None;
        source.rule_content.as_mut().unwrap().next_content_url = None;
        source.book_source_group = Some("初始分组".into());
        let db = Database::new_in_memory().unwrap();
        db.save_book_source(&source).unwrap();
        let crawler = Arc::new(Crawler::new(NetworkClient::new().unwrap(), db.clone()));
        let book = format!("{origin}/book");
        let chapters = crawler.get_chapter_list(&book, Some(&origin)).await.unwrap();

        // 1) 正文请求在途中只编辑书源分组 -> 请求返回后应成功写回且保留新分组
        let c1 = crawler.clone();
        let b1 = book.clone();
        let u1 = chapters[0].url.clone();
        let o1 = origin.clone();
        let task_group = tokio::spawn(async move { c1.get_chapter_content(&b1, &u1, 0, Some(&o1)).await });
        entered.notified().await;
        source.book_source_group = Some("调整分组".into());
        db.save_book_sources(&[source.clone()]).unwrap();
        gate.notify_waiters();
        let content_ok = task_group.await.unwrap().unwrap();
        assert_eq!(content_ok.trim(), "旧规则抓到的正文");
        assert_eq!(db.get_book_source(&origin).unwrap().unwrap().book_source_group.as_deref(), Some("调整分组"));
        assert_eq!(db.get_current_chapter_content(&book, &origin, 0, &chapters[0].url).unwrap().as_deref().map(str::trim), Some("旧规则抓到的正文"));

        // 2) 未缓存的第 2 章正文请求在途中修改 ruleContent -> 旧响应不得写入正文或上下文，也不得套用新指纹
        let c2 = crawler.clone();
        let b2 = book.clone();
        let u2 = chapters[1].url.clone();
        let o2 = origin.clone();
        let task_rule = tokio::spawn(async move { c2.get_chapter_content(&b2, &u2, 1, Some(&o2)).await });
        entered.notified().await;
        source.rule_content.as_mut().unwrap().content = Some("#changed-midflight@text".into());
        db.save_book_sources(&[source.clone()]).unwrap();
        gate.notify_waiters();
        let rule_err = task_rule.await.unwrap().unwrap_err();
        assert!(rule_err.contains("已变更") || rule_err.contains("保存"), "rule_err={rule_err}");
        assert!(db.get_cached_chapter_content(&book, 1).unwrap().is_none(), "改规则期间的旧正文不得落库或打上新指纹");
        assert!(db.get_rule_context(&origin, &book, &chapters[1].url).unwrap().variables.is_empty());

        srv.abort();
    }

    #[test]
    fn test_parse_explore_json_lenient() {
        let gson = "[\n{\"title\":\"推荐\",\"url\":\"@js:\ntime=1\"}\n]";
        let parsed = parse_explore_json(gson).unwrap();
        assert_eq!(parsed[0]["url"], "@js:\ntime=1");
        let single = "[{'title':'榜单','url':''},]";
        assert_eq!(parse_explore_json(single).unwrap()[0]["title"], "榜单");
    }
}
