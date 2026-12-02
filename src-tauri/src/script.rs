use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::{Arc, atomic::{AtomicUsize, Ordering}, Mutex};
use std::time::{Duration, Instant};
use base64::Engine;
use rquickjs::context::EvalOptions;
use rquickjs::function::Opt;
use rquickjs::{Coerced, Context, Ctx, Exception, Function, Object, Runtime};
use md5::{Digest, Md5};
use serde_json::Value;
use crate::{engine::RuleEngine, network::NetworkClient, types::{BookSource, SearchBook}};

const MAX_BYTES: usize = 2 * 1024 * 1024;
const HEAP_LIMIT: usize = 32 * 1024 * 1024;
const CPU_LIMIT: Duration = Duration::from_secs(2);
const WALL_LIMIT: Duration = Duration::from_secs(15);
const SOURCE_VARIABLE: &str = "__source_variable__";
pub(crate) type Variables = Arc<Mutex<BTreeMap<String, String>>>;

// 只在阻塞工作线程使用；每次脚本有独立堆，同一页共用时间和请求预算。
pub(crate) struct SourceRules<'a> {
    source: &'a BookSource,
    client: &'a NetworkClient,
    pub base_url: &'a str,
    pub key: &'a str,
    pub chapter_title: String,
    pub chapter_url: &'a str,
    pub chapter_index: i32,
    pub next_chapter_url: &'a str,
    pub page: i32,
    pub book: Option<SearchBook>,
    pub variables: Variables,
    pub chapter_variables: Option<Variables>,
    pub source_variables: Variables,
    pub request_headers: Option<reqwest::header::HeaderMap>,
    deadline: Instant,
    cpu_used: Cell<Duration>,
    requests: Arc<AtomicUsize>,
    logs: Arc<AtomicUsize>,
    depth: Cell<usize>,
}

impl<'a> SourceRules<'a> {
    pub fn new(source: &'a BookSource, client: &'a NetworkClient, base_url: &'a str) -> Self {
        Self { source, client, base_url, key: "", chapter_title: String::new(), chapter_url: "", chapter_index: 0,
            next_chapter_url: "", page: 1, book: None, deadline: Instant::now() + WALL_LIMIT,
            variables: Variables::default(), chapter_variables: None, source_variables: Variables::default(), request_headers: None,
            cpu_used: Cell::new(Duration::ZERO), requests: Arc::new(AtomicUsize::new(0)), logs: Arc::new(AtomicUsize::new(0)), depth: Cell::new(0) }
    }

    pub fn limit_deadline(&mut self, deadline: Instant) { self.deadline = self.deadline.min(deadline); }

    fn get_variable(&self, key: &str) -> String {
        if key == "bookName" { return self.book.as_ref().map(|book| book.name.clone()).unwrap_or_default(); }
        if key == "title" { return self.chapter_title.to_string(); }
        self.chapter_variables.as_ref().and_then(|v| v.lock().unwrap().get(key).cloned())
            .or_else(|| self.variables.lock().unwrap().get(key).cloned()).unwrap_or_default()
    }

    fn put_variable(&self, key: String, value: String) -> Result<String, String> {
        put_variable(self.chapter_variables.as_ref().unwrap_or(&self.variables), key, value)
    }

    fn eval(&self, code: &str, input: Value, document: &str, allow_ajax: bool) -> Result<Value, String> {
        let input = input.to_string();
        if code.len() > 128 * 1024 || input.len() > MAX_BYTES || document.len() > MAX_BYTES {
            return Err("书源脚本或输入超过安全大小限制".into());
        }
        let remaining = CPU_LIMIT.saturating_sub(self.cpu_used.get());
        if remaining.is_zero() || Instant::now() >= self.deadline {
            return Err("书源JavaScript执行超过时间限制".into());
        }
        let started = Instant::now();
        let network_time = Arc::new(Mutex::new(Duration::ZERO));
        let interrupt_time = network_time.clone();
        let deadline = self.deadline;
        let runtime = Runtime::new().map_err(|e| format!("初始化JavaScript失败: {e}"))?;
        runtime.set_memory_limit(HEAP_LIMIT);
        runtime.set_max_stack_size(256 * 1024);
        runtime.set_interrupt_handler(Some(Box::new(move || {
            Instant::now() >= deadline || started.elapsed().saturating_sub(*interrupt_time.lock().unwrap()) >= remaining
        })));
        let context = Context::full(&runtime).map_err(|e| format!("初始化JavaScript上下文失败: {e}"))?;
        let output = context.with(|ctx| {
            let execute = || -> rquickjs::Result<String> {
                let globals = ctx.globals();
                globals.set("result", ctx.json_parse(input)?)?;
                globals.set("src", document)?;
                globals.set("baseUrl", self.base_url)?;
                globals.set("key", self.key)?;
                globals.set("page", self.page)?;
                globals.set("title", self.chapter_title.as_str())?;
                globals.set("nextChapterUrl", self.next_chapter_url)?;
                let chapter = Object::new(ctx.clone())?;
                chapter.set("title", self.chapter_title.as_str())?;
                chapter.set("url", self.chapter_url)?;
                chapter.set("index", self.chapter_index)?;
                attach_variables(&chapter, &ctx, self.chapter_variables.clone().unwrap_or_default(), None)?;
                globals.set("chapter", chapter)?;
                let book = Object::from_value(ctx.json_parse(serde_json::to_string(&self.book.clone().unwrap_or_default()).unwrap())?)?;
                attach_variables(&book, &ctx, self.variables.clone(), None)?;
                globals.set("book", book)?;
                let source = Object::new(ctx.clone())?;
                source.set("key", self.source.book_source_url.as_str())?;
                source.set("bookSourceUrl", self.source.book_source_url.as_str())?;
                source.set("bookSourceName", self.source.book_source_name.as_str())?;
                source.set("bookSourceType", self.source.book_source_type.unwrap_or(0))?;
                source.set("bookSourceComment", self.source.book_source_comment.as_deref().unwrap_or_default())?;
                let source_url = self.source.book_source_url.clone();
                source.set("getKey", Function::new(ctx.clone(), move || source_url.clone())?)?;
                let variable = self.source.variable.clone().unwrap_or_default();
                let source_values = self.source_variables.clone();
                source.set("getVariable", Function::new(ctx.clone(), move ||
                    source_values.lock().unwrap().get(SOURCE_VARIABLE).cloned().unwrap_or_else(|| variable.clone()))?)?;
                let source_values = self.source_variables.clone();
                source.set("setVariable", Function::new(ctx.clone(), move |ctx: Ctx<'_>, value: Option<Coerced<String>>| {
                    put_variable(&source_values, SOURCE_VARIABLE.into(), value.map(|v| v.0).unwrap_or_default())
                        .map(|_| ()).map_err(|e| Exception::throw_range(&ctx, &e))
                })?)?;
                attach_variables(&source, &ctx, self.source_variables.clone(), None)?;
                globals.set("source", source)?;

                let cookie = Object::new(ctx.clone())?;
                for method in ["getCookie", "removeCookie", "setCookie"] {
                    let (source_url, client) = (self.source.book_source_url.clone(), self.client.clone());
                    cookie.set(method, Function::new(ctx.clone(), move |ctx: Ctx<'_>, target: Coerced<String>, value: Opt<Coerced<String>>| {
                        let apply = || -> Result<Option<String>, String> {
                            if target.0.len() > 8192 { return Err("脚本Cookie地址超过安全大小限制".into()); }
                            validate_ajax_url(&source_url, &target.0)?;
                            let url = url::Url::parse(&target.0).map_err(|e| e.to_string())?;
                            match method {
                                "getCookie" => Ok(Some(client.get_cookie(&url))),
                                "removeCookie" => { client.remove_cookie(&url); Ok(None) },
                                _ => { client.set_cookie(&url, &value.0.ok_or("setCookie需要Cookie字符串")?.0)?; Ok(None) },
                            }
                        };
                        apply().map_err(|e| Exception::throw_message(&ctx, &e))
                    })?)?;
                }
                globals.set("cookie", cookie)?;

                let java = Object::new(ctx.clone())?;
                attach_variables(&java, &ctx, self.chapter_variables.clone().unwrap_or_else(|| self.variables.clone()),
                    self.chapter_variables.as_ref().map(|_| self.variables.clone()))?;
                for (method, list) in [("getString", false), ("getStringList", true)] {
                    let html = document.to_string();
                    let base = self.base_url.to_string();
                    java.set(method, Function::new(ctx.clone(), move |ctx: Ctx<'_>, rule: String, content: Opt<Coerced<String>>, is_url: Opt<bool>| {
                        static_rule_only(&rule).map_err(|e| Exception::throw_message(&ctx, &e))?;
                        let content = content.0.map(|s| s.0).unwrap_or_else(|| html.clone());
                        if content.len() > MAX_BYTES { return Err(Exception::throw_range(&ctx, "java提取输入超过安全大小限制")); }
                        let mut values = RuleEngine::extract_list(&content, &rule, Some(&base));
                        if is_url.0 == Some(true) { values = values.into_iter().map(|v| crate::engine::resolve_url(Some(&base), &v)).collect(); }
                        if values.iter().map(String::len).sum::<usize>() > MAX_BYTES {
                            return Err(Exception::throw_range(&ctx, "java提取输出超过安全大小限制"));
                        }
                        let json = if list { serde_json::json!(values) } else { Value::String(values.join("\n")) };
                        Ok(json.to_string())
                    })?)?;
                }
                let html = document.to_string();
                java.set("getElements", Function::new(ctx.clone(), move |ctx: Ctx<'_>, rule: String| {
                    static_rule_only(&rule).map_err(|e| Exception::throw_message(&ctx, &e))?;
                    RuleEngine::extract_script_elements(&html, &rule, MAX_BYTES).map_err(|e| Exception::throw_message(&ctx, &e))
                })?)?;
                java.set("_elementQuery", Function::new(ctx.clone(), |ctx: Ctx<'_>, html: Coerced<String>, rule: String, elements: bool| {
                    static_rule_only(&rule).map_err(|e| Exception::throw_message(&ctx, &e))?;
                    if html.0.len() > MAX_BYTES { return Err(Exception::throw_range(&ctx, "元素输入超过安全大小限制")); }
                    let values = if elements { RuleEngine::extract_script_elements(&html.0, &rule, MAX_BYTES) }
                        else { Ok(RuleEngine::extract_list(&html.0, &rule, None)) }
                        .map_err(|e| Exception::throw_message(&ctx, &e))?;
                    if values.iter().map(String::len).sum::<usize>() > MAX_BYTES { return Err(Exception::throw_range(&ctx, "元素输出超过安全大小限制")); }
                    Ok(values)
                })?)?;
                java.set("base64Decode", Function::new(ctx.clone(), |ctx: Ctx<'_>, text: Coerced<String>, flags: Opt<i32>| {
                    let text = text.0;
                    if text.len() > MAX_BYTES { return Err(Exception::throw_range(&ctx, "Base64输入超过安全大小限制")); }
                    let text: String = text.chars().filter(|c| !c.is_ascii_whitespace()).collect();
                    let bytes = base64_engine(flags.0.unwrap_or(2)).decode(text)
                        .map_err(|e| Exception::throw_message(&ctx, &format!("Base64解码失败: {e}")))?;
                    String::from_utf8(bytes).map_err(|e| Exception::throw_message(&ctx, &format!("Base64内容不是UTF-8: {e}")))
                })?)?;
                java.set("base64Encode", Function::new(ctx.clone(), |ctx: Ctx<'_>, text: Coerced<String>, flags: Opt<i32>| {
                    if text.0.len() > MAX_BYTES * 3 / 4 { return Err(Exception::throw_range(&ctx, "Base64输入超过安全大小限制")); }
                    Ok(base64_engine(flags.0.unwrap_or(2)).encode(text.0))
                })?)?;
                java.set("md5Encode", Function::new(ctx.clone(), |ctx: Ctx<'_>, text: Coerced<String>| {
                    if text.0.len() > MAX_BYTES { return Err(Exception::throw_range(&ctx, "MD5输入超过安全大小限制")); }
                    Ok(format!("{:x}", Md5::digest(text.0.as_bytes())))
                })?)?;
                java.set("HMacBase64", Function::new(ctx.clone(), |ctx: Ctx<'_>, data: Coerced<String>, algorithm: String, key: Coerced<String>| {
                    if algorithm != "HmacSHA256" { return Err(Exception::throw_type(&ctx, "HMacBase64尚未支持该算法，仅支持HmacSHA256")); }
                    if data.0.len() > MAX_BYTES || key.0.len() > MAX_BYTES { return Err(Exception::throw_range(&ctx, "HMAC输入超过安全大小限制")); }
                    let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, key.0.as_bytes());
                    Ok(base64::engine::general_purpose::STANDARD.encode(ring::hmac::sign(&key, data.0.as_bytes()).as_ref()))
                })?)?;
                // shortcut: 返回抓取器声明的桌面UA；网站WebView尚未开放，不启动浏览器。
                java.set("getWebViewUA", Function::new(ctx.clone(), || crate::network::DEFAULT_USER_AGENT)?)?;
                java.set("timeFormat", Function::new(ctx.clone(), |ctx: Ctx<'_>, time: Coerced<String>| {
                    format_time(&time.0, "yyyy/MM/dd HH:mm", None).map_err(|e| Exception::throw_message(&ctx, &e))
                })?)?;
                java.set("timeFormatUTC", Function::new(ctx.clone(), |ctx: Ctx<'_>, time: Coerced<String>, format: String, offset: i32| {
                    format_time(&time.0, &format, Some(offset)).map_err(|e| Exception::throw_message(&ctx, &e))
                })?)?;
                let logs = self.logs.clone();
                java.set("log", Function::new(ctx.clone(), move |ctx: Ctx<'_>, text: Coerced<String>| {
                    if logs.fetch_add(1, Ordering::Relaxed) >= 32 { return Err(Exception::throw_range(&ctx, "单页脚本日志超过32条")); }
                    eprintln!("书源脚本: {}", text.0.chars().take(512).collect::<String>());
                    Ok(())
                })?)?;
                let client = self.client.clone();
                let source = self.source.clone();
                let base = self.base_url.to_string();
                let requests = self.requests.clone();
                let elapsed = network_time.clone();
                let handle = tokio::runtime::Handle::try_current().ok();
                let request_headers = self.request_headers.clone();
                java.set("ajax", Function::new(ctx.clone(), move |ctx: Ctx<'_>, target: String| {
                    let fetch = || -> Result<String, String> {
                        if !allow_ajax { return Err("动态请求头脚本不允许网络请求".into()); }
                        if target.len() > 8192 { return Err("脚本ajax地址超过安全大小限制".into()); }
                        if requests.fetch_add(1, Ordering::Relaxed) >= 4 {
                            return Err("书源脚本单页最多请求4次".into());
                        }
                        let (raw, options) = crate::crawler::split_search_url(&target, None)?;
                        let url = crate::engine::resolve_url(Some(&base), raw);
                        validate_ajax_url(&source.book_source_url, &url)?;
                        // shortcut: ajax只开放同源GET，跨域CDN/POST需有实际书源需求后单独核定权限。
                        if options.as_ref().is_some_and(|v| v.get("body").is_some()
                            || v.get("method").is_some_and(|m| m.as_str().is_none_or(|m| !m.eq_ignore_ascii_case("GET")))
                            || v.get("webView").and_then(Value::as_bool) == Some(true)) {
                            return Err("书源脚本ajax仅支持普通GET请求".into());
                        }
                        let mut headers = match &request_headers { Some(headers) => headers.clone(),
                            None => crate::crawler::source_headers(&source)? };
                        headers.extend(crate::crawler::json_headers(options.as_ref().and_then(|v| v.get("headers")))?);
                        if headers.contains_key(reqwest::header::HOST) { return Err("脚本不能修改Host请求头".into()); }
                        let timeout = deadline.saturating_duration_since(Instant::now());
                        if timeout.is_zero() { return Err("书源脚本请求超过时间限制".into()); }
                        let handle = handle.as_ref().ok_or("脚本网络请求只能在爬虫工作线程执行")?;
                        handle.block_on(client.get_script_html(&url, &headers, timeout, MAX_BYTES)).map_err(|e| e.to_string())
                    };
                    let start = Instant::now();
                    let result = fetch();
                    *elapsed.lock().unwrap() += start.elapsed();
                    result.map_err(|e| Exception::throw_message(&ctx, &e))
                })?)?;
                globals.set("java", java)?;
                ctx.eval::<(), _>(r#"
                    (function(java) {
                        const query=java._elementQuery;
                        const elements=java.getElements;
                        function list(items) {
                            Object.defineProperties(items, {size:{value:()=>items.length},toArray:{value:()=>items.slice()},
                                get:{value:index=>items[index]},first:{value:()=>items[0]},last:{value:()=>items[items.length-1]}});
                            return items;
                        }
                        function element(html) {
                            try { return JSON.parse(html); } catch (_) {}
                            if(!String(html).trim().startsWith('<')) return html;
                            return Object.freeze({
                                toString:()=>html, toJSON:()=>html, outerHtml:()=>html,
                                attr:name=>query(html,'@@'+String(name),false)[0] || '',
                                text:()=>query(html,'@text',false).join('\n'),
                                ownText:()=>query(html,'@ownText',false).join('\n'),
                                html:()=>query(html,'@innerHtml',false).join('\n'),
                                select:rule=>list(query(html,String(rule),true).map(element))
                            });
                        }
                        java.getElements=rule=>list(elements(String(rule)).map(element));
                        java.getElement=rule=>java.getElements(rule)[0] ?? null;
                        const string=java.getString, strings=java.getStringList;
                        java.getString=(...args)=>JSON.parse(string(...args));
                        java.getStringList=(...args)=>list(JSON.parse(strings(...args)));
                        java.md5Encode16=text=>java.md5Encode(text).slice(8,24);
                        const get=java.get;
                        java.get=key=>key==='bookName'?book.name:key==='title'?title:get(key);
                        for(const object of [book,chapter]) {
                            object.putVariable=object.put;
                            object.getVariable=object.get;
                        }
                        if(Array.isArray(result)) result=list(result.map(item=>typeof item==='string' && item.trim().startsWith('<')?element(item):item));
                        delete java._elementQuery;
                        Object.freeze(source);
                    })(java);
                "#)?;
                // 旧Legado脚本允许未声明的局部全局变量；它们仍只存在于本次隔离上下文。
                let mut options = EvalOptions::default();
                options.strict = false;
                let value = ctx.eval_with_options::<rquickjs::Value, _>(code, options)?;
                if value.is_promise() { return Err(Exception::throw_type(&ctx, "书源脚本不支持异步Promise")); }
                let json = ctx.json_stringify(value)?.map(|s| s.to_string()).transpose()?.unwrap_or("null".into());
                if json.len() > MAX_BYTES { return Err(Exception::throw_range(&ctx, "书源脚本输出超过安全大小限制")); }
                Ok(json)
            };
            execute().map_err(|error| {
                let message = if error.is_exception() {
                    let thrown = ctx.catch();
                    thrown.as_exception().and_then(|e| e.message())
                        .or_else(|| thrown.as_string().and_then(|s| s.to_string().ok())).unwrap_or_else(|| error.to_string())
                } else { error.to_string() };
                format!("书源JavaScript执行失败: {message}")
            })
        });
        self.cpu_used.set(self.cpu_used.get() + started.elapsed().saturating_sub(*network_time.lock().unwrap()));
        let output = output.map_err(|error| {
            // 堆耗尽时QuickJS可能无法创建异常对象，附实际分配量而不是猜测异常原因。
            let memory = runtime.memory_usage();
            format!("{error}（JS堆内存 {}/{} 字节）", memory.malloc_size, memory.malloc_limit)
        })?;
        serde_json::from_str(&output).map_err(|e| format!("书源脚本返回值无效: {e}"))
    }

    pub fn headers(&self) -> Result<reqwest::header::HeaderMap, String> {
        let Some(raw) = self.source.header.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(reqwest::header::HeaderMap::new());
        };
        if raw.len() > 128 * 1024 { return Err("书源请求头超过128KB安全大小限制".into()); }
        let value = if raw.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("@js:")) {
            self.eval(&raw[4..], Value::Null, "", false)?
        } else if let Some(code) = raw.strip_prefix("<js>") {
            self.eval(code.strip_suffix("</js>").ok_or("请求头<js>缺少结束标签")?, Value::Null, "", false)?
        } else {
            Value::String(render_template(raw, str::to_string, |expression|
                scalar(self.eval(expression, Value::Null, "", false)?))?)
        };
        crate::crawler::json_headers(Some(&value))
    }

    pub fn expand_search(&self, text: &str, key: &str) -> Result<String, String> {
        render_template(text, |literal| literal.replace("{page}", &self.page.to_string()), |expression| {
            if let Some(key) = get_rule_key(expression) { return Ok(self.get_variable(key)); }
            match expression { "key" => Ok(key.to_string()), "page" => Ok(self.page.to_string()),
                _ => scalar(self.eval(expression, Value::Null, "", true)?) }
        })
    }

    fn expand_rule(&self, input: &str, rule: &str) -> Result<String, String> {
        render_template(rule, str::to_string, |expression| {
            if let Some(key) = get_rule_key(expression) { return Ok(self.get_variable(key)); }
            if expression.starts_with('@') || expression.starts_with("$.") || expression.starts_with("$[") || expression.starts_with("//") {
                Ok(self.single(input, expression)?.unwrap_or_default())
            } else if expression == "chapter.title" {
                Ok(regex::escape(&self.chapter_title))
            } else { scalar(self.eval(expression, Value::String(input.to_string()), input, true)?) }
        })
    }

    fn extract(&self, input: &str, rule: &str, elements: bool) -> Result<Vec<String>, String> {
        let depth = self.depth.get();
        if depth >= 16 || input.len() > MAX_BYTES { return Err("书源提取递归深度或输入超过安全大小限制".into()); }
        if Instant::now() >= self.deadline { return Err("书源提取超过时间限制".into()); }
        self.depth.set(depth + 1);
        let result = self.extract_inner(input, rule, elements);
        self.depth.set(depth);
        let result = result?;
        if result.len() > 50_000 || result.iter().map(String::len).sum::<usize>() > MAX_BYTES {
            return Err("书源提取结果超过安全大小限制".into());
        }
        Ok(result)
    }

    fn extract_inner(&self, input: &str, rule: &str, elements: bool) -> Result<Vec<String>, String> {
        let rule = self.prepare_put_rules(input, rule)?;
        let rule = rule.trim();
        if rule.is_empty() { return Ok(Vec::new()); }
        if let Some((prefix, rest)) = rule.split_once("<js>") {
            let (code, suffix) = rest.split_once("</js>").ok_or("书源<js>规则缺少结束标签")?;
            let value = if prefix.trim().is_empty() { Value::String(input.to_string()) }
                else { self.input_value(input, prefix, elements)? };
            let values = self.script_values(input, code, value)?;
            return if suffix.trim().is_empty() { Ok(values) } else { self.extract(&values.join("\n"), suffix, elements) };
        }
        if let Some((prefix, code)) = rule.split_once("@js:") {
            let value = if prefix.trim().is_empty() { Value::String(input.to_string()) }
                else { self.input_value(input, prefix, elements)? };
            return self.script_values(input, code, value);
        }
        let (base, replace) = crate::engine::split_rule_regex(rule);
        if base.contains("{{") || contains_get_rule(base) {
            let text = self.expand_rule(input, base)?;
            let text = match replace { Some(rule) => crate::engine::apply_replace_regex(&text, &self.expand_rule(input, rule)?), None => text };
            return Ok(if text.is_empty() { Vec::new() } else { vec![text] });
        }
        let expanded = self.expand_rule(input, rule)?;
        static_rule_only(&expanded)?;
        Ok(if elements { RuleEngine::extract_elements(input, &expanded) }
            else { RuleEngine::extract_list(input, &expanded, Some(self.base_url)) })
    }

    fn script_values(&self, input: &str, code: &str, value: Value) -> Result<Vec<String>, String> {
        let (code, replace) = crate::engine::split_rule_regex(code);
        let code = self.expand_rule(input, code)?;
        let values = values(if code.trim().is_empty() { value } else { self.eval(&code, value, input, true)? });
        match replace {
            Some(replace) => {
                let replace = self.expand_rule(input, replace)?;
                Ok(values.into_iter().map(|text| crate::engine::apply_replace_regex(&text, &replace)).filter(|text| !text.is_empty()).collect())
            },
            None => Ok(values),
        }
    }

    pub fn initialize(&self, input: &str, rule: &str) -> Result<String, String> {
        let rule = self.prepare_put_rules(input, rule)?;
        if rule.trim().is_empty() { return Ok(input.to_string()); }
        self.elements(input, &rule)?.into_iter().next().ok_or_else(|| "详情页init提取结果为空".into())
    }

    fn prepare_put_rules(&self, input: &str, rule: &str) -> Result<String, String> {
        if rule.len() > 128 * 1024 { return Err("书源规则超过安全大小限制".into()); }
        static PUT: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let pattern = PUT.get_or_init(|| regex::Regex::new(r"(?i)@put:\s*\{").unwrap());
        let mut output = String::new();
        let mut rest = rule;
        let mut count = 0;
        while let Some(found) = pattern.find(rest) {
            count += 1;
            if count > 32 { return Err("单条规则变量块超过32个".into()); }
            let start = found.end() - 1;
            let end = matching_brace(&rest[start..]).ok_or("@put变量对象未闭合")? + start;
            for entry in crate::engine::split_top_level(&rest[start + 1..end], ",") {
                if entry.is_empty() { continue; }
                let (key, value) = entry.split_once(':').ok_or("@put变量需要键和提取规则")?;
                let decode = |text: &str| serde_json::from_str::<String>(text.trim())
                    .unwrap_or_else(|_| text.trim().trim_matches('\'').to_string());
                let key = decode(key);
                let value = decode(value);
                let value = self.single(input, &value)?.unwrap_or_default();
                self.put_variable(key, value)?;
            }
            output.push_str(&rest[..found.start()]);
            rest = &rest[end + 1..];
        }
        output.push_str(rest);
        Ok(output)
    }

    fn input_value(&self, input: &str, rule: &str, elements: bool) -> Result<Value, String> {
        if crate::engine::is_json_rule(input, rule) && !rule.contains("##") && !rule.contains("{{")
            && !contains_get_rule(rule) && !rule.to_ascii_lowercase().contains("@put:") && !rule.contains("@js:") && !rule.contains("<js>") {
            let extracted = RuleEngine::extract_jsonpath_values(input, rule.trim());
            return Ok(if elements { Value::Array(extracted) } else { extracted.into_iter().next().unwrap_or(Value::Null) });
        }
        let extracted = self.extract(input, rule, elements)?;
        Ok(if elements {
            Value::Array(extracted.into_iter().map(|s| serde_json::from_str(&s).unwrap_or(Value::String(s))).collect())
        } else if extracted.is_empty() { Value::Null } else { Value::String(extracted.join("\n")) })
    }

    pub fn strings(&self, input: &str, rule: &str) -> Result<Vec<String>, String> { self.extract(input, rule, false) }
    pub fn elements(&self, input: &str, rule: &str) -> Result<Vec<String>, String> { self.extract(input, rule, true) }
    pub fn single(&self, input: &str, rule: &str) -> Result<Option<String>, String> {
        let values = self.strings(input, rule)?;
        Ok(if values.is_empty() { None } else { Some(values.join("\n")) })
    }
    pub fn first(&self, input: &str, rule: &str) -> Result<Option<String>, String> { Ok(self.strings(input, rule)?.into_iter().next()) }

    pub fn urls(&self, input: &str, rule: &str) -> Result<Vec<String>, String> {
        let mut urls = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for value in self.strings(input, rule)? {
            for value in value.lines().map(str::trim).filter(|value| !value.is_empty()) {
                let url = crate::engine::resolve_url(Some(self.base_url), value);
                if seen.insert(url.clone()) { urls.push(url); }
                if urls.len() > 50_000 { return Err("书源地址列表超过安全大小限制".into()); }
            }
        }
        Ok(urls)
    }

    pub fn content(&self, input: &str, rule: &str, replace: Option<&str>) -> Result<String, String> {
        let content = if rule.contains("@js:") || rule.contains("<js>") || rule.contains("{{")
            || contains_get_rule(rule) || rule.to_ascii_lowercase().contains("@put:") || crate::engine::is_json_rule(input, rule) {
            RuleEngine::format_content(&self.strings(input, rule)?.join("\n"), None)
        } else {
            static_rule_only(rule)?;
            RuleEngine::extract_content(input, rule, None)
        };
        self.replace_content(&content, replace)
    }

    pub fn replace_content(&self, content: &str, replace: Option<&str>) -> Result<String, String> {
        let Some(replace) = replace.filter(|s| !s.trim().is_empty()) else { return Ok(content.to_string()); };
        let content = if replace.contains("@js:") || replace.contains("<js>") {
            self.single(content, replace)?.unwrap_or_default()
        } else { crate::engine::apply_replace_regex(content, &self.expand_rule(content, replace)?) };
        Ok(RuleEngine::format_content(&content, None))
    }
}

fn attach_variables<'js>(object: &Object<'js>, ctx: &Ctx<'js>, variables: Variables, fallback: Option<Variables>) -> rquickjs::Result<()> {
    let values = variables.clone();
    object.set("get", Function::new(ctx.clone(), move |key: Coerced<String>| {
        let value = values.lock().unwrap().get(&key.0).cloned();
        value.or_else(|| fallback.as_ref().and_then(|v| v.lock().unwrap().get(&key.0).cloned())).unwrap_or_default()
    })?)?;
    object.set("put", Function::new(ctx.clone(), move |ctx: Ctx<'_>, key: Coerced<String>, value: Coerced<String>| {
        put_variable(&variables, key.0, value.0).map_err(|e| Exception::throw_range(&ctx, &e))
    })?)
}

fn put_variable(variables: &Variables, key: String, value: String) -> Result<String, String> {
    let mut values = variables.lock().unwrap();
    let size = values.iter().filter(|(k, _)| *k != &key).map(|(k, v)| k.len() + v.len()).sum::<usize>();
    if key.is_empty() || key.len() > 256 || value.len() > 64 * 1024 || size + key.len() + value.len() > MAX_BYTES
        || (!values.contains_key(&key) && values.len() >= 256) {
        return Err("脚本变量超过安全大小限制".into());
    }
    values.insert(key, value.clone());
    Ok(value)
}

fn matching_brace(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        if escaped { escaped = false; continue; }
        if character == '\\' { escaped = true; continue; }
        if let Some(current) = quote { if character == current { quote = None; } continue; }
        match character {
            '\'' | '"' | '`' => quote = Some(character),
            '{' => { depth += 1; if depth > 16 { return None; } },
            '}' => { depth -= 1; if depth == 0 { return Some(index); } },
            _ => (),
        }
    }
    None
}

fn contains_get_rule(rule: &str) -> bool { rule.to_ascii_lowercase().contains("@get:{") }

fn get_rule_key(rule: &str) -> Option<&str> {
    if rule.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("@get:{")) { rule[6..].strip_suffix('}').map(str::trim) } else { None }
}

fn base64_engine(flags: i32) -> base64::engine::GeneralPurpose {
    let alphabet = if flags & 8 != 0 { &base64::alphabet::URL_SAFE } else { &base64::alphabet::STANDARD };
    base64::engine::GeneralPurpose::new(alphabet, base64::engine::GeneralPurposeConfig::new()
        .with_encode_padding(flags & 1 == 0).with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent))
}

fn format_time(time: &str, format: &str, offset: Option<i32>) -> Result<String, String> {
    let time = time.parse::<f64>().map_err(|_| "时间戳必须是数字")?;
    if !time.is_finite() || time.abs() > i64::MAX as f64 || format.len() > 128 { return Err("时间格式参数超出限制".into()); }
    let date = chrono::DateTime::from_timestamp_millis(time as i64).ok_or("时间戳超出范围")?;
    let mut rest = format;
    let mut pattern = String::new();
    while !rest.is_empty() {
        if let Some(literal) = rest.strip_prefix('\'') {
            let (literal, tail) = literal.split_once('\'').ok_or("时间格式引号未闭合")?;
            pattern.push_str(&literal.replace('%', "%%"));
            rest = tail;
            continue;
        }
        let tokens = [("yyyy", "%Y"), ("SSS", "%3f"), ("yy", "%y"), ("MM", "%m"), ("dd", "%d"),
            ("HH", "%H"), ("hh", "%I"), ("mm", "%M"), ("ss", "%S"), ("M", "%-m"), ("d", "%-d"), ("H", "%-H"), ("m", "%-M"), ("s", "%-S")];
        if let Some((token, value)) = tokens.iter().find(|(token, _)| rest.starts_with(*token)) {
            pattern.push_str(value);
            rest = &rest[token.len()..];
        } else {
            let character = rest.chars().next().unwrap();
            if character.is_ascii_alphabetic() { return Err(format!("尚未支持的时间格式标记: {character}")); }
            if character == '%' { pattern.push('%'); }
            pattern.push(character);
            rest = &rest[character.len_utf8()..];
        }
    }
    if let Some(offset) = offset {
        let zone = offset.checked_mul(3600).and_then(chrono::FixedOffset::east_opt).ok_or("UTC时区偏移超出范围")?;
        Ok(date.with_timezone(&zone).format(&pattern).to_string())
    } else { Ok(date.with_timezone(&chrono::Local).format(&pattern).to_string()) }
}

fn static_rule_only(rule: &str) -> Result<(), String> {
    if rule.len() > 8192 || rule.contains("@js:") || rule.contains("<js>") || rule.contains("{{") {
        return Err("java提取接口只接受有界的静态规则".into());
    }
    if rule.trim_start().starts_with('/') || rule.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("@xpath:")) {
        return Err("书源需要尚未支持的XPath规则".into());
    }
    let mut depth = 0;
    for character in rule.chars() {
        match character { '(' | '[' => depth += 1, ')' | ']' => depth -= 1, _ => () }
        if !(0..=16).contains(&depth) { return Err("java提取规则嵌套深度超限".into()); }
    }
    Ok(())
}

fn validate_ajax_url(source: &str, target: &str) -> Result<(), String> {
    let source = url::Url::parse(source).map_err(|e| e.to_string())?;
    let target = url::Url::parse(target).map_err(|e| e.to_string())?;
    if !matches!(target.scheme(), "http" | "https") || !target.username().is_empty() || target.password().is_some()
        || source.origin() != target.origin() {
        return Err("脚本ajax只允许无凭据的同源HTTP/HTTPS地址".into());
    }
    Ok(())
}

fn scalar(value: Value) -> Result<String, String> {
    match value { Value::String(s) => Ok(s), Value::Number(n) => Ok(n.to_string()), Value::Bool(b) => Ok(b.to_string()),
        Value::Null => Ok(String::new()), _ => Err("书源模板必须返回字符串或数值".into()) }
}

fn values(value: Value) -> Vec<String> {
    let list = match value { Value::Array(list) => list, other => vec![other] };
    list.into_iter().filter_map(|v| match v {
        Value::Null => None, Value::String(s) if s.is_empty() => None, Value::String(s) => Some(s), other => Some(other.to_string())
    }).collect()
}

// 只扫描模板原文一次，搜索词和脚本输出中的{{...}}永远不再次执行。
fn render_template(text: &str, literal: impl Fn(&str) -> String, mut evaluate: impl FnMut(&str) -> Result<String, String>) -> Result<String, String> {
    let mut output = String::new();
    let mut rest = text;
    loop {
        let template = rest.find("{{");
        let get = rest.to_ascii_lowercase().find("@get:{");
        let Some(start) = template.into_iter().chain(get).min() else { break; };
        output.push_str(&literal(&rest[..start]));
        if get == Some(start) {
            let end = rest[start + 6..].find('}').ok_or("@get变量缺少结束标记")? + start + 6;
            output.push_str(&evaluate(&rest[start..end + 1])?);
            rest = &rest[end + 1..];
        } else {
            let end = template_end(&rest[start + 2..]).ok_or("书源模板缺少结束标记")? + start + 2;
            output.push_str(&evaluate(rest[start + 2..end].trim())?);
            rest = &rest[end + 2..];
        }
        if output.len() > MAX_BYTES { return Err("书源模板输出超过安全大小限制".into()); }
    }
    output.push_str(&literal(rest));
    Ok(output)
}

fn template_end(text: &str) -> Option<usize> {
    let mut depth = 0;
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        if escaped { escaped = false; continue; }
        if character == '\\' { escaped = true; continue; }
        if let Some(current) = quote { if character == current { quote = None; } continue; }
        if depth == 0 && text[index..].starts_with("}}") { return Some(index); }
        match character {
            '\'' | '"' | '`' => quote = Some(character),
            '{' => { depth += 1; if depth > 16 { return None; } },
            '}' => depth -= 1,
            _ => (),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_original_style_scripts_and_literal_templates() {
        let source = BookSource { book_source_url: "https://source.test/".into(), ..Default::default() };
        let client = NetworkClient::new().unwrap();
        let mut rules = SourceRules::new(&source, &client, "https://source.test/book/42");
        rules.key = "三体{{page}}";
        assert_eq!(rules.expand_search("{{String(source.getVariable()!=''?source.getVariable():source.getKey()).replace(/\\/$/, '')}}/search?q={{key}}&p={{page}}", rules.key).unwrap(),
            "https://source.test/search?q=三体{{page}}&p=1");
        assert_eq!(rules.single(r#"{"id":42}"#, "$.id@js:'https://source.test/book/'+result").unwrap().as_deref(), Some("https://source.test/book/42"));
        assert_eq!(rules.elements("<ul class='list'><li><a href='/1'>第一章</a></li></ul>", "<js>java.getElements('.list').join('')</js>li a").unwrap().len(), 1);
        assert_eq!(rules.elements("<ul class='list'><li><a href='/1'>第一章</a></li></ul>", "<js>list = [];list1 = java.getElements('.list');list = list.concat(list1);list.join('')</js>li a").unwrap().len(), 1);
        assert_eq!(rules.single("", "@js:typeof list").unwrap().as_deref(), Some("undefined"));
        assert_eq!(rules.single("", "@js:java.base64Decode('5LiJ5L2T')").unwrap().as_deref(), Some("三体"));
        assert_eq!(rules.single(r#"{"free":false,"seq":0}"#, "$.free@js:result === false").unwrap().as_deref(), Some("true"));
        assert_eq!(rules.single(r#"{"free":false,"seq":0}"#, "$.seq@js:result === 0").unwrap().as_deref(), Some("true"));
        rules.chapter_title = "第1章 (前言)".into();
        let text = rules.content("<div id='content'><p>第1章 (前言)</p><p>第一段<br>第二段</p></div>", "#content@p@html##{{chapter.title}}", None).unwrap();
        assert!(text.contains("第一段") && text.contains("第二段") && !text.contains("前言"));
    }

    #[test]
    fn test_common_extraction_interfaces_dom_and_json_default_rules() {
        let source = BookSource { book_source_url: "https://source.test".into(), ..Default::default() };
        let client = NetworkClient::new().unwrap();
        let rules = SourceRules::new(&source, &client, "https://source.test/book");
        let html = "<ul><li><a href='/1'>第一章</a></li><li><a href='/2'>第二章</a></li></ul>";
        assert_eq!(rules.single(html, "@js:java.getString('li@text')").unwrap().as_deref(), Some("第一章\n第二章"));
        assert_eq!(rules.single(html, "@js:java.getStringList('li@text').size()").unwrap().as_deref(), Some("2"));
        assert_eq!(rules.single(html, "@js:java.getElements('li').toArray()[0].select('a')[0].attr('href')").unwrap().as_deref(), Some("/1"));
        assert_eq!(rules.elements(html, "li<js>result.toArray().reverse()</js>a").unwrap().len(), 2);
        assert_eq!(rules.single(html, "@js:src.includes('第二章') && source.bookSourceType===0").unwrap().as_deref(), Some("true"));
        let json = r#"{"data":{"books":[{"name":"三体","id":42}]},"free":false}"#;
        assert_eq!(rules.single(json, "@js:java.getString('free')").unwrap().as_deref(), Some("false"));
        assert_eq!(rules.single(json, "@js:java.getElements('data.books')[0].name").unwrap().as_deref(), Some("三体"));
        assert_eq!(rules.single(r#"{"id":42}"#, "@js:'https://source.test/book/'+{{$.id}}").unwrap().as_deref(), Some("https://source.test/book/42"));
        assert_eq!(rules.single(r#"{"status":1,"title":"三体{{page}}##.*"}"#, "连载{{$.status}}完结").unwrap().as_deref(), Some("连载1完结"));
        assert_eq!(rules.single(r#"{"title":"三体{{page}}##.*"}"#, "{{$.title}}").unwrap().as_deref(), Some("三体{{page}}##.*"));
        assert_eq!(rules.single("", "@js:if(true){if(true){result='正常'}};result").unwrap().as_deref(), Some("正常"));
        assert!(rules.single(html, "@XPath://li/text()").unwrap_err().contains("XPath"));
    }

    #[test]
    fn test_explicit_variables_hashes_base64_and_time_are_bounded() {
        let source = BookSource { book_source_url: "https://source.test".into(), ..Default::default() };
        let client = NetworkClient::new().unwrap();
        let rules = SourceRules::new(&source, &client, &source.book_source_url);
        assert_eq!(rules.single("", "@js:java.put('id',42)").unwrap().as_deref(), Some("42"));
        assert_eq!(rules.single("", "@js:java.get('id')").unwrap().as_deref(), Some("42"));
        assert_eq!(rules.single("", "@js:source.put('type','novel');source.get('type')").unwrap().as_deref(), Some("novel"));
        assert_eq!(rules.single("", "@js:java.get('type')").unwrap(), None, "书源变量不能混入书籍变量");
        let other = SourceRules::new(&source, &client, &source.book_source_url);
        assert_eq!(other.single("", "@js:java.get('id')").unwrap(), None);
        assert!(rules.single("", "@js:java.put('too-large','x'.repeat(65537))").is_err());
        assert_eq!(rules.single("", "@js:java.get('too-large')").unwrap(), None);
        assert_eq!(rules.single("", "@js:java.md5Encode('abc')").unwrap().as_deref(), Some("900150983cd24fb0d6963f7d28e17f72"));
        assert_eq!(rules.single("", "@js:java.md5Encode16('abc')").unwrap().as_deref(), Some("3cd24fb0d6963f7d"));
        assert_eq!(rules.single("", "@js:java.base64Decode(java.base64Encode('💡',9),9)").unwrap().as_deref(), Some("💡"));
        assert_eq!(rules.single("", "@js:java.base64Decode('5LiJ\\n5L2T')").unwrap().as_deref(), Some("三体"));
        assert_eq!(rules.single("", "@js:java.timeFormatUTC('0','yyyy-MM-dd HH:mm:ss',8)").unwrap().as_deref(), Some("1970-01-01 08:00:00"));
        assert!(rules.single("", "@js:java.timeFormatUTC(NaN,'yyyy',8)").is_err());
        assert!(rules.single("", "@js:java.timeFormatUTC(0,'yyyy',100)").is_err());
        assert!(rules.single("", "@js:java.timeFormatUTC(0,'yyyy z',8)").is_err());
    }

    #[test]
    fn test_dynamic_headers_and_source_scalar_state_are_bounded_and_isolated() {
        let client = NetworkClient::new().unwrap();
        for header in [
            "@js:JSON.stringify({'Referer':baseUrl,'X-State':source.getVariable()})",
            "<js>({'Referer':baseUrl,'X-State':source.getVariable()})</js>",
            r#"{"Referer":"{{source.getKey()}}","X-State":"{{source.getVariable()}}"}"#,
        ] {
            let source = BookSource { book_source_url:"https://source.test".into(), header:Some(header.into()), ..Default::default() };
            let rules = SourceRules::new(&source, &client, &source.book_source_url);
            rules.single("", "@js:source.setVariable('state')").unwrap();
            let headers = rules.headers().unwrap();
            assert_eq!(headers["referer"], "https://source.test");
            assert_eq!(headers["x-state"], "state");
            assert_eq!(rules.single("", "@js:java.get('__source_variable__')").unwrap(), None);
            let other = SourceRules::new(&source, &client, &source.book_source_url);
            assert_eq!(other.single("", "@js:source.getVariable()").unwrap(), None);
            rules.single("", "@js:source.setVariable(null)").unwrap();
            assert_eq!(rules.single("", "@js:source.getVariable()").unwrap(), None);
            assert!(rules.single("", "@js:source.setVariable('x'.repeat(65537))").is_err());
        }
        for header in [
            "@js:java.ajax(source.getKey())",
            r#"{"Referer":"{{java.ajax(source.getKey())}}"}"#,
            "@js:({'X-Bad':'one\\r\\nX-Injection: two'})",
            "@js:({'X-Bad':1})",
            "<js>({})",
        ] {
            let source = BookSource { book_source_url:"https://source.test".into(), header:Some(header.into()), ..Default::default() };
            let rules = SourceRules::new(&source, &client, &source.book_source_url);
            assert!(rules.headers().is_err(), "不应接受: {header}");
            assert_eq!(rules.requests.load(Ordering::Relaxed), 0);
        }
    }

    #[test]
    fn test_script_stage_regex_and_variable_only_init_do_not_execute_as_javascript() {
        let source = BookSource { book_source_url: "https://source.test".into(), book_source_comment:Some("原样注释".into()), ..Default::default() };
        let client = NetworkClient::new().unwrap();
        let rules = SourceRules::new(&source, &client, &source.book_source_url);
        let html = "<a href='/files/123456.html'>第1章</a>";
        assert_eq!(rules.single(html, "a@href@js:##.+\\D((\\d+)\\d{3})\\D##https://source.test/$2/$1.jpg###").unwrap().as_deref(), Some("https://source.test/123/123456.jpg"));
        assert_eq!(rules.single("正文 (求票)", "<js>result</js><js>##\\(.*?\\)</js>").unwrap().as_deref(), Some("正文 "));
        assert_eq!(rules.single("x1-y2", "@js:result##(\\d)##N$1###").unwrap().as_deref(), Some("N1"));
        assert_eq!(rules.single("abc", "@js:result##\\d##x###").unwrap(), None);
        assert_eq!(rules.single("", "@js:'##literal'").unwrap().as_deref(), Some("##literal"));
        assert_eq!(rules.initialize(html, "@put:{name:'a@text'}").unwrap(), html);
        assert_eq!(rules.single("", "@get:{name}").unwrap().as_deref(), Some("第1章"));
        assert!(rules.initialize(html, ".missing").is_err());
        assert_eq!(rules.single("", "@js:source.bookSourceComment").unwrap().as_deref(), Some("原样注释"));
        assert_eq!(rules.single("", "@js:java.getWebViewUA()").unwrap().as_deref(), Some(crate::network::DEFAULT_USER_AGENT));
    }

    #[test]
    fn test_hmac_sha256_signatures_are_pure_bounded_and_support_original_comment_calls() {
        let source = BookSource { book_source_url:"https://source.test".into(), book_source_comment:Some(r#"
            url=source.getKey()+"/free/"+uid+",";
            body=JSON.stringify(body);
            sign=java.HMacBase64(body,"HmacSHA256","Jefe");
            url+JSON.stringify({body:body,headers:{sign:sign},method:"POST"});
        "#.into()), ..Default::default() };
        let client = NetworkClient::new().unwrap();
        let mut rules = SourceRules::new(&source, &client, &source.book_source_url);
        // RFC4231向量及.NET独立核对的UTF-8长key，不能用本实现计算预期值。
        assert_eq!(rules.single("", "@js:java.HMacBase64('what do ya want for nothing?', 'HmacSHA256', 'Jefe')").unwrap().as_deref(),
            Some("W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEM="));
        assert_eq!(rules.single("", r#"@js:java.HMacBase64('三体 "正文"', 'HmacSHA256', 'k'.repeat(131)+'钥匙')"#).unwrap().as_deref(),
            Some("iCwBlnhFTDO231ESPlDs+2msgIrddgO2S84ODvWHf/8="));
        rules.key = "三体{{page}}";
        let request = rules.single("", "@js:uid=1141;body={index:page,keyword:key};eval(String(source.bookSourceComment))").unwrap().unwrap();
        let (url, options) = crate::crawler::split_search_url(&request, None).unwrap();
        assert_eq!(url, "https://source.test/free/1141");
        let options = options.unwrap();
        assert_eq!(options["method"], "POST");
        let body: Value = serde_json::from_str(options["body"].as_str().unwrap()).unwrap();
        assert_eq!(body["keyword"], rules.key);
        assert_eq!(body["index"], 1);
        assert_eq!(base64::engine::general_purpose::STANDARD.decode(options["headers"]["sign"].as_str().unwrap()).unwrap().len(), 32);
        assert_eq!(rules.requests.load(Ordering::Relaxed), 0);
        assert!(rules.single("", "@js:java.HMacBase64('data','HmacSHA1','key')").unwrap_err().contains("尚未支持"));
        for code in ["java.HMacBase64('x'.repeat(2097153),'HmacSHA256','key')", "java.HMacBase64('data','HmacSHA256','x'.repeat(2097153))"] {
            assert!(rules.single("", &format!("@js:{code}")).unwrap_err().contains("大小限制"));
        }
    }

    #[tokio::test]
    async fn test_cookie_host_calls_share_real_http_state_and_reject_other_origins() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            for expected in [None, Some("received=server"), Some("manual=client"), None] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buffer = [0; 8192];
                let length = socket.read(&mut buffer).await.unwrap();
                let request = String::from_utf8_lossy(&buffer[..length]).to_lowercase();
                match expected { Some(cookie) => assert!(request.contains(&format!("cookie: {cookie}")), "{request}"),
                    None => assert!(!request.contains("cookie:"), "{request}") };
                let set = if expected.is_none() { "Set-Cookie: received=server; Path=/\r\nSet-Cookie: scoped=path; Path=/hidden\r\n" } else { "" };
                socket.write_all(format!("HTTP/1.1 200 OK\r\n{set}Content-Length: 2\r\nConnection: close\r\n\r\nok").as_bytes()).await.unwrap();
            }
        });
        tokio::task::spawn_blocking(move || {
            let source = BookSource { book_source_url:origin.clone(), ..Default::default() };
            let client = NetworkClient::new().unwrap();
            let rules = SourceRules::new(&source, &client, &origin);
            assert_eq!(rules.single("", "@js:java.ajax(source.getKey());cookie.getCookie(source.getKey())").unwrap().as_deref(), Some("received=server"));
            rules.single("", "@js:java.ajax(source.getKey())").unwrap();
            rules.single("", "@js:cookie.setCookie(source.getKey(),'manual=client');java.ajax(source.getKey())").unwrap();
            assert!(rules.single("", "@js:cookie.getCookie(source.getKey()+'/hidden').includes('scoped')").unwrap().as_deref() == Some("false"));
            rules.single("", "@js:cookie.removeCookie(source.getKey());java.ajax(source.getKey())").unwrap();
            rules.single("", "@js:cookie.removeCookie(source.getKey())").unwrap();
            assert_eq!(rules.single("", "@js:cookie.getCookie(source.getKey()+'/hidden')").unwrap(), None);
            for code in ["cookie.getCookie('https://other.test/')", "cookie.removeCookie('https://other.test/')", "cookie.setCookie('https://other.test/','a=b')",
                "cookie.setCookie(source.getKey(),'a=b\\r\\nX-Injection: yes')", "cookie.setCookie(source.getKey(),'x'.repeat(8193))"] {
                assert!(rules.single("", &format!("@js:{code}")).is_err(), "{code}");
            }
        }).await.unwrap();
        server.await.unwrap();
    }

    #[test]
    fn test_put_get_rules_and_chapter_priority_without_global_leaks() {
        let source = BookSource { book_source_url: "https://source.test".into(), ..Default::default() };
        let client = NetworkClient::new().unwrap();
        let mut rules = SourceRules::new(&source, &client, &source.book_source_url);
        rules.book = Some(SearchBook { name: "三体".into(), ..Default::default() });
        let json = r#"{"id":42,"name":"三体"}"#;
        assert_eq!(rules.single(json, r#"@put:{"id":"id","link":"@js:JSON.stringify({id:java.get('id')})"}name@js:java.get('id')+'|'+result"#).unwrap().as_deref(), Some("42|三体"));
        assert_eq!(rules.single("", "@get:{link}").unwrap().as_deref(), Some(r#"{"id":"42"}"#));
        assert_eq!(rules.expand_search("/read?id=@GET:{id}", "").unwrap(), "/read?id=42");
        rules.chapter_title = "第一章".into();
        rules.chapter_variables = Some(Variables::default());
        assert_eq!(rules.single("", "@js:java.put('id','chapter');java.get('id')").unwrap().as_deref(), Some("chapter"));
        assert_eq!(rules.single("", "@get:{id}").unwrap().as_deref(), Some("chapter"));
        assert_eq!(rules.single("", "@js:book.getVariable('id')+'|'+java.get('bookName')+'|'+java.get('title')").unwrap().as_deref(), Some("42|三体|第一章"));
        rules.chapter_variables = Some(Variables::default());
        assert_eq!(rules.single("", "@get:{id}").unwrap().as_deref(), Some("42"));
        assert_eq!(rules.single("", "@js:book.putVariable('other','book');java.get('other')").unwrap().as_deref(), Some("book"));
        assert!(rules.single(json, "@put:{\"id\":\"id\"").is_err());
        assert!(rules.single("", "@get:{missing").is_err());
    }

    #[test]
    fn test_nested_template_braces_and_returned_template_text_are_literal() {
        let source = BookSource::default();
        let client = NetworkClient::new().unwrap();
        let rules = SourceRules::new(&source, &client, "https://source.test");
        assert_eq!(rules.single("", "{{({nested:{value:'正常'}}).nested.value}}/{{'}}'}}").unwrap().as_deref(), Some("正常/}}"));
        rules.variables.lock().unwrap().insert("literal".into(), "{{java.ajax('https://other.test')}}##.*".into());
        assert_eq!(rules.single("", "@get:{literal}").unwrap().as_deref(), Some("{{java.ajax('https://other.test')}}##.*"));
        assert_eq!(rules.requests.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn test_scripts_cannot_access_host_or_leak_between_calls() {
        let source = BookSource { book_source_url: "https://source.test".into(), ..Default::default() };
        let client = NetworkClient::new().unwrap();
        let rules = SourceRules::new(&source, &client, &source.book_source_url);
        assert_eq!(rules.single("", "@js:[typeof process,typeof require,typeof std,typeof os,typeof fetch].join(',')").unwrap().as_deref(),
            Some("undefined,undefined,undefined,undefined,undefined"));
        assert!(rules.single("", "@js:throw new Error('明确故障')").unwrap_err().contains("明确故障"));
        assert!(rules.single("", "@js:'use strict';undeclared=1").is_err());
        assert!(rules.single("", "@js:Promise.resolve('不支持')").is_err());
        assert_eq!(rules.single("", "@js:globalThis.secret='私有';secret").unwrap().as_deref(), Some("私有"));
        assert_eq!(rules.single("", "@js:typeof secret").unwrap().as_deref(), Some("undefined"));
        assert!(rules.single(&"x".repeat(MAX_BYTES + 1), "@js:result").unwrap_err().contains("大小限制"));
        assert!(rules.single("", "@js:'x'.repeat(2*1024*1024)").unwrap_err().contains("大小限制"));
        assert!(rules.single("", "@js:java.getElements('('.repeat(17))").unwrap_err().contains("深度"));
        rules.requests.store(4, Ordering::Relaxed);
        assert!(rules.single("", "@js:java.ajax(source.getKey())").unwrap_err().contains("最多请求4次"));
        for url in ["file:///C:/private", "https://other.test/", "https://user:password@source.test/", "http://127.0.0.1/"] {
            assert!(validate_ajax_url(&source.book_source_url, url).is_err(), "{url}");
        }
    }

    #[test]
    fn test_infinite_script_and_heap_growth_are_bounded() {
        let source = BookSource::default();
        let client = NetworkClient::new().unwrap();
        let rules = SourceRules::new(&source, &client, "https://source.test");
        rules.cpu_used.set(CPU_LIMIT - Duration::from_millis(40));
        let start = Instant::now();
        assert!(rules.single("", "@js:while(true){}").is_err());
        assert!(start.elapsed() < Duration::from_secs(3));
        let rules = SourceRules::new(&source, &client, "https://source.test");
        let error = rules.single("", "@js:let a=[];while(true){a.push(new Array(10000).fill('x'))}").unwrap_err().to_lowercase();
        let memory = error.split_once("js堆内存 ").unwrap().1.split_whitespace().next().unwrap();
        let (used, limit) = memory.split_once('/').unwrap();
        let used = used.parse::<usize>().unwrap();
        assert_eq!(limit.parse::<usize>().unwrap(), HEAP_LIMIT);
        assert!((HEAP_LIMIT - 512 * 1024..=HEAP_LIMIT).contains(&used), "堆限制没有明确生效: {error}");
        assert!(rules.single("", "@js:function recurse(){return recurse()}recurse()").unwrap_err().to_lowercase().contains("stack"));
        assert_eq!(rules.single("", "@js:'仍可执行'").unwrap().as_deref(), Some("仍可执行"));
    }

    #[tokio::test]
    async fn test_ajax_timeout_consumes_the_shared_page_deadline() {
        use tokio::io::AsyncReadExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = [0; 4096];
            assert!(socket.read(&mut buffer).await.unwrap() > 0);
            std::future::pending::<()>().await;
        });
        tokio::task::spawn_blocking(move || {
            let source = BookSource { book_source_url: origin.clone(), ..Default::default() };
            let client = NetworkClient::new().unwrap();
            let mut rules = SourceRules::new(&source, &client, &origin);
            rules.deadline = Instant::now() + Duration::from_millis(150);
            let started = Instant::now();
            assert!(rules.single("", "@js:java.ajax(source.getKey())").is_err());
            assert!(started.elapsed() < Duration::from_secs(3));
            assert!(rules.single("", "@js:'不能另起预算'").unwrap_err().contains("时间限制"));
        }).await.unwrap();
        server.abort();
    }
}
