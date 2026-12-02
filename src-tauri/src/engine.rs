use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use regex::Regex;
use url::Url;

/// 规则提取类型
#[derive(Debug, Clone)]
pub enum RuleType {
    Css {
        selector: String,
        attr: Option<String>,
    },
    JsonPath(String),
    Regex(String),
    Text,
}

pub struct RuleEngine;

impl RuleEngine {
    /// 解析 Legado CSS 规则并提取内容
    /// 例如:
    /// "class.title@text" -> 查找 class 包含 title 的元素，提取文本
    /// "tag.a@href" -> 查找 a 标签，提取 href 属性
    /// "#content@html" -> 查找 id 为 content 的元素，提取 innerHTML
    /// "tag.p@textNodes" -> 提取段落文本
    pub fn parse_css_rule(rule_str: &str) -> (String, Option<String>) {
        let mut parts: Vec<&str> = rule_str.split('@').collect();
        let attr = if parts.len() > 1 { parts.pop().map(|s| s.trim().to_string()) } else { None };
        let raw_sel = parts.join(" ");

        // Legado 简写: class.a b 表示同一元素同时含 a、b 两个 class。
        // shortcut: 只处理纯 class 名列表；class.a tag.b 这类混合链按原分段方式近似。
        if let Some(rest) = raw_sel.strip_prefix("class.").or_else(|| raw_sel.strip_prefix("class ")) {
            let names: Vec<&str> = rest.split_whitespace().collect();
            if names.len() > 1 && names.iter().all(|name| name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')) {
                return (names.iter().map(|name| format!(".{name}")).collect::<Vec<_>>().join(""), attr);
            }
        }

        // 其他写法保持分段转换: class.name -> .name, tag.name -> name, id.name -> #name
        let mut selector = String::new();
        let tokens: Vec<&str> = raw_sel.split_whitespace().collect();
        for (i, token) in tokens.iter().enumerate() {
            if i > 0 {
                selector.push(' ');
            }
            if let Some(rest) = token.strip_prefix("class.") {
                selector.push('.');
                selector.push_str(rest);
            } else if let Some(rest) = token.strip_prefix("id.") {
                selector.push('#');
                selector.push_str(rest);
            } else if let Some(rest) = token.strip_prefix("tag.") {
                selector.push_str(rest);
            } else {
                selector.push_str(token);
            }
        }

        (selector, attr)
    }

    pub fn extract_elements(html_str: &str, rule: &str) -> Vec<String> {
        if is_json_rule(html_str, rule) { return Self::extract_list(html_str, rule, None); }
        if let Some(values) = combined_rule(rule, |part| Self::extract_elements(html_str, part)) { return values; }
        let document = Html::parse_document(html_str);
        select_elements(document.root_element(), rule)
            .into_iter().map(|element| element.html()).collect()
    }

    pub(crate) fn extract_script_elements(html_str: &str, rule: &str, max_bytes: usize) -> Result<Vec<String>, String> {
        let mut size = 0;
        let mut result = Vec::new();
        for html in Self::extract_elements(html_str, rule) {
            size += html.len();
            if size > max_bytes { return Err("java.getElements结果超过安全大小限制".into()); }
            result.push(html);
        }
        Ok(result)
    }

    /// 在 HTML 字符串中提取单个字符串
    pub fn extract_single(html_str: &str, rule_str: &str, base_url: Option<&str>) -> Option<String> {
        let results = Self::extract_list(html_str, rule_str, base_url);
        results.into_iter().next()
    }

    /// 在 HTML 字符串中根据规则提取一组字符串
    pub fn extract_list(html_str: &str, rule_str: &str, base_url: Option<&str>) -> Vec<String> {
        let rule_str = rule_str.trim();
        if rule_str.is_empty() {
            return Vec::new();
        }

        // 分离基础选择器与正则替换后缀: "h3@a@text##.*\\]" -> base: "h3@a@text", regex: "##.*\\]"
        let (base_rule, regex_rule) = split_rule_regex(rule_str);

        // 纯替换规则（如 "##=\"newWebView\\('([^']+)'##$1###"）直接作用于输入原文。
        if base_rule.is_empty() {
            if let Some(regex) = regex_rule {
                let value = apply_replace_regex(html_str, regex);
                return if value.is_empty() { Vec::new() } else { vec![value] };
            }
        }

        if base_rule.contains("{{") || base_rule.starts_with("https://") || base_rule.starts_with("http://") {
            let mut value = String::new();
            let mut rest = base_rule;
            while let Some(start) = rest.find("{{") {
                value.push_str(&rest[..start]);
                let Some(end) = rest[start + 2..].find("}}") else { return Vec::new(); };
                let rule = rest[start + 2..start + 2 + end].trim();
                let part = if rule == "baseUrl" {
                    base_url.map(str::to_string)
                } else {
                    Self::extract_single(html_str, rule.strip_prefix("@@").unwrap_or(rule), base_url)
                };
                let Some(part) = part else { return Vec::new(); };
                value.push_str(&part);
                rest = &rest[start + 2 + end + 2..];
            }
            value.push_str(rest);
            if let Some(regex) = regex_rule { value = apply_replace_regex(&value, regex); }
            return if value.is_empty() { Vec::new() } else { vec![value] };
        }

        if let Some(values) = combined_rule(base_rule, |rule| {
                let mut values = Self::extract_list(html_str, rule, base_url);
                if let Some(regex) = regex_rule {
                    values = values.into_iter().map(|s| apply_replace_regex(&s, regex))
                        .filter(|s| !s.is_empty()).collect();
                }
                values
        }) { return values; }

        // 处理 JSONPath 提取
        if is_json_rule(html_str, base_rule) {
            let mut list = Self::extract_jsonpath(html_str, base_rule);
            if let Some(reg) = regex_rule {
                list = list.into_iter().map(|item| apply_replace_regex(&item, reg)).collect();
            }
            return list;
        }

        // 处理 CSS 选择器规则
        let base_rule = strip_css_prefix(base_rule);
        let (selector_str, attr) = if let Some((selector, attr)) = base_rule.rsplit_once('@') {
            (selector, Some(attr.trim()))
        } else if base_rule.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            ("", Some(base_rule))
        } else {
            (base_rule, None)
        };
        // 保留表格条目上下文，否则HTML解析器会丢掉独立的tr/td。
        let tag = html_str.trim_start().strip_prefix('<').unwrap_or("")
            .split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("").to_ascii_lowercase();
        let (wrapped, container) = match tag.as_str() {
            "tr" => (format!(r#"<table><tbody id="__moyu_item__">{html_str}</tbody></table>"#), "#__moyu_item__"),
            "td" | "th" => (format!(r#"<table><tbody><tr id="__moyu_item__">{html_str}</tr></tbody></table>"#), "#__moyu_item__"),
            "tbody" | "thead" | "tfoot" => (format!(r#"<table id="__moyu_item__">{html_str}</table>"#), "#__moyu_item__"),
            _ => (format!(r#"<div id="__moyu_item__">{html_str}</div>"#), "#__moyu_item__"),
        };
        let document = Html::parse_document(&wrapped);
        let selector = Selector::parse(container).expect("固定选择器有效");
        let Some(root) = document.select(&selector).next() else { return Vec::new(); };

        let mut results = Vec::new();
        for element in select_elements(root, selector_str) {
            let mut extracted = match attr {
                Some("text") | None => {
                    let text = element.text().collect::<Vec<_>>().join(" ");
                    text.trim().to_string()
                }
                Some("textNodes") => element.children().filter_map(|node| node.value().as_text())
                    .map(|text| text.trim()).filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n"),
                Some("html") | Some("all") => element.html(),
                Some("innerHtml") => element.inner_html(),
                Some("ownText") => element.children().filter_map(|node| node.value().as_text())
                    .map(|text| text.as_ref()).collect::<Vec<_>>().join(" ").trim().to_string(),
                Some("href") => {
                    let raw = element.value().attr("href").unwrap_or_default().trim();
                    resolve_url(base_url, raw)
                }
                Some("src") => {
                    let raw = element.value().attr("src").unwrap_or_default().trim();
                    resolve_url(base_url, raw)
                }
                Some(other_attr) => {
                    element.value().attr(other_attr).unwrap_or_default().trim().to_string()
                }
            };

            if let Some(reg) = regex_rule {
                extracted = apply_replace_regex(&extracted, reg);
            }

            if !extracted.is_empty() {
                results.push(extracted);
            }
        }

        results
    }

    /// 提取正文内容并进行清洗（换行排版、去除多余标签）
    pub fn extract_content(html_str: &str, content_rule: &str, replace_regex: Option<&str>) -> String {
        let (base_rule, inline_regex) = split_rule_regex(content_rule);
        let values = combined_rule(base_rule, |part| {
            let content = Self::extract_content(html_str, part, None);
            if content.is_empty() { Vec::new() } else { vec![content] }
        });
        let text = if let Some(values) = values { values.join("\n") } else {
            let rule = strip_css_prefix(base_rule);
            let rule = if !rule.contains('@') && !matches!(rule, "text" | "textNodes" | "ownText" | "html" | "all") {
                format!("{rule}@html")
            } else { rule.to_string() };
            Self::extract_list(html_str, &rule, None).join("\n")
        };
        let text = match inline_regex { Some(rule) => apply_replace_regex(&text, rule), None => text };
        Self::format_content(&text, replace_regex)
    }

    pub fn format_content(text: &str, replace_regex: Option<&str>) -> String {
        static UNWANTED: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        static BREAKS: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let unwanted = UNWANTED.get_or_init(|| Regex::new(r"(?is)<script\b[^>]*>.*?</script\s*>|<style\b[^>]*>.*?</style\s*>").unwrap());
        let breaks = BREAKS.get_or_init(|| Regex::new(r"(?i)<br\b[^>]*>|</(?:p|div|li|h[1-6]|section|article)\s*>").unwrap());
        let text = unwanted.replace_all(text, "");
        let text = breaks.replace_all(&text, "\n");
        let fragment = Html::parse_fragment(&text);
        let text = fragment.root_element().text().collect::<String>();
        let content = text.lines().map(str::trim).filter(|s| !s.is_empty())
            .map(|line| format!("    {line}")).collect::<Vec<_>>().join("\n\n");
        match replace_regex { Some(rule) => apply_replace_regex(&content, rule), None => content }
    }

    /// JSONPath 规则提取
    fn extract_jsonpath(json_str: &str, path: &str) -> Vec<String> {
        Self::extract_jsonpath_values(json_str, path).into_iter().map(|node| match node {
            Value::String(s) => s, other => other.to_string(),
        }).collect()
    }

    pub(crate) fn extract_jsonpath_values(json_str: &str, path: &str) -> Vec<Value> {
        let json_val: Value = match serde_json::from_str(json_str) {
            Ok(v) => v,
            Err(_) => return Vec::new(),
        };

        let path = path.trim();
        let path = if path.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("@json:")) { &path[6..] } else { path };
        let path = if path.starts_with('$') { path.to_string() }
            else if path.starts_with('.') || path.starts_with('[') { format!("${path}") }
            else { format!("$.{path}") };
        // 旧JSONPath允许在数组下标前多写一个点，如$.[*]。
        let (mut quote, mut escaped) = (None, false);
        let mut normalized = String::new();
        for (index, character) in path.char_indices() {
            if escaped { escaped = false; normalized.push(character); continue; }
            if character == '\\' { escaped = true; }
            else if let Some(current) = quote { if character == current { quote = None; } }
            else if matches!(character, '\'' | '"') { quote = Some(character); }
            else if character == '.' && path[index..].starts_with(".[") && (index == 0 || path.as_bytes()[index - 1] != b'.') { continue; }
            normalized.push(character);
        }
        let query = match serde_json_path::JsonPath::parse(&normalized) {
            Ok(q) => q,
            Err(_) => return Vec::new(),
        };

        let nodes = query.query(&json_val);
        nodes
            .all()
            .into_iter()
            .flat_map(|node| match node {
                Value::Array(array) => array.iter(),
                other => std::slice::from_ref(other).iter(),
            })
            .cloned()
            .collect()
    }
}

pub(crate) fn is_json_rule(input: &str, rule: &str) -> bool {
    rule.trim_start().starts_with('$')
        || rule.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("@json:"))
        || (!rule.trim_start().starts_with('@') && serde_json::from_str::<Value>(input).is_ok())
}

fn strip_css_prefix(rule: &str) -> &str {
    let rule = if rule.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("@css:")) { &rule[5..] } else { rule };
    rule.trim_start_matches("@@")
}

// 运算符只在规则顶层切分，不破坏属性值、JSONPath过滤器或模板。
pub(crate) fn split_top_level<'a>(rule: &'a str, separator: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0;
    let mut quote = None;
    let mut escaped = false;
    let mut next = 0;
    for (index, character) in rule.char_indices() {
        if index < next { continue; }
        if escaped { escaped = false; continue; }
        if character == '\\' { escaped = true; continue; }
        if let Some(current) = quote {
            if character == current { quote = None; }
            continue;
        }
        if depth == 0 && rule[index..].starts_with(separator) {
            parts.push(rule[start..index].trim());
            start = index + separator.len();
            next = start;
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => (),
        }
    }
    parts.push(rule[start..].trim());
    parts
}

fn combined_rule<T>(rule: &str, mut extract: impl FnMut(&str) -> Vec<T>) -> Option<Vec<T>> {
    for operator in ["||", "&&", "%%"] {
        let parts = split_top_level(rule, operator);
        if parts.len() < 2 { continue; }
        if operator == "||" {
            return Some(parts.into_iter().map(&mut extract).find(|v| !v.is_empty()).unwrap_or_default());
        }
        let lists: Vec<_> = parts.into_iter().map(&mut extract).collect();
        if operator == "&&" { return Some(lists.into_iter().flatten().collect()); }
        let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
        let mut result = Vec::new();
        loop {
            let length = result.len();
            for list in &mut lists { if let Some(value) = list.next() { result.push(value); } }
            if result.len() == length { break; }
        }
        return Some(result);
    }
    None
}

fn selector_indices(step: &str) -> (&str, Option<(&str, bool, bool)>) {
    if let Some((selector, tail)) = step.rsplit_once('[') {
        if let Some(indices) = tail.strip_suffix(']') {
            let (exclude, indices) = indices.strip_prefix('!').map(|s| (true, s)).unwrap_or((false, indices));
            if !indices.is_empty() && indices.chars().all(|c| c.is_ascii_digit() || "-:, ".contains(c)) {
                return (selector, Some((indices, exclude, true)));
            }
        }
    }
    for marker in ['!', '.'] {
        if let Some((selector, indices)) = step.rsplit_once(marker) {
            if indices.split(':').all(|s| s.parse::<isize>().is_ok()) {
                return (selector, Some((indices, marker == '!', false)));
            }
        }
    }
    (step, None)
}

fn apply_indices<T>(items: Vec<T>, indices: &str, exclude: bool, ranges: bool) -> Vec<T> {
    let length = items.len() as isize;
    if length == 0 { return items; }
    let mut positions = Vec::new();
    let mut selected = vec![false; items.len()];
    let mut add = |position: isize| {
        if position >= 0 && position < length && !selected[position as usize] {
            selected[position as usize] = true;
            positions.push(position as usize);
        }
    };
    let normalize = |n: isize| if n < 0 { n + length } else { n };
    for entry in indices.split(if ranges { ',' } else { ':' }) {
        if ranges && entry.contains(':') {
            let fields: Vec<_> = entry.split(':').collect();
            if fields.len() > 3 { continue; }
            let start = fields[0].trim().parse().map(normalize).unwrap_or(0).clamp(0, length - 1);
            let end = fields[1].trim().parse().map(normalize).unwrap_or(length - 1).clamp(0, length - 1);
            let step = fields.get(2).and_then(|s| s.trim().parse::<isize>().ok()).unwrap_or(1);
            let step = if step > 0 { step } else { (length + step).max(1) };
            let direction = if start <= end { 1 } else { -1 };
            let mut position = start;
            loop {
                add(position);
                let Some(next) = position.checked_add(step.saturating_mul(direction)) else { break; };
                if (direction > 0 && next > end) || (direction < 0 && next < end) { break; }
                position = next;
            }
        } else if let Ok(position) = entry.trim().parse::<isize>() { add(normalize(position)); }
    }
    if exclude { return items.into_iter().enumerate().filter_map(|(i, item)| (!selected[i]).then_some(item)).collect(); }
    let mut items: Vec<_> = items.into_iter().map(Some).collect();
    positions.into_iter().filter_map(|i| items[i].take()).collect()
}

// shortcut: XPath和完整Jsoup伪类尚未支持，遇到实际规则时需有明确的兼容实现。
fn select_elements<'a>(root: ElementRef<'a>, rule: &str) -> Vec<ElementRef<'a>> {
    if rule.trim().is_empty() { return root.child_elements().take(1).collect(); }
    if let Some(values) = combined_rule(rule, |part| select_elements(root, part)) { return values; }
    for alternative in [rule] {
        let mut elements = vec![root];
        for step in split_top_level(strip_css_prefix(alternative.trim()), "@") {
            let step = step.trim();
            if step.is_empty() { continue; }
            let (selector_rule, indexed) = selector_indices(step);
            let text = selector_rule.strip_prefix("text.");
            let (selector, _) = RuleEngine::parse_css_rule(if text.is_some() || selector_rule.is_empty() || selector_rule == "children" { "*" } else { selector_rule });
            // Jsoup允许含斜杠的无引号属性值，标准CSS解析器要求加引号。
            let attributes = Regex::new(r#"(\[[\w-]+[*^$|~]?=)([^'"\]\s]+)(\])"#).expect("固定正则有效");
            let selector = attributes.replace_all(&selector, "$1\"$2\"$3");
            let Ok(selector) = Selector::parse(&selector) else { elements.clear(); break; };
            elements = elements.into_iter().flat_map(|element| {
                let matched: Vec<_> = if selector_rule.is_empty() || selector_rule == "children" {
                    element.child_elements().collect()
                } else {
                    element.select(&selector).filter(|element| text.is_none_or(|text|
                        element.children().filter_map(|node| node.value().as_text()).any(|s| s.contains(text)))).collect()
                };
                if let Some((indices, exclude, ranges)) = indexed {
                    apply_indices(matched, indices, exclude, ranges)
                } else { matched }
            }).collect();
        }
        if !elements.is_empty() { return elements; }
    }
    Vec::new()
}

pub(crate) fn split_rule_regex(rule: &str) -> (&str, Option<&str>) {
    let mut templates = 0;
    let (mut quote, mut escaped) = (None, false);
    let mut next = 0;
    for (index, character) in rule.char_indices() {
        if index < next { continue; }
        if escaped { escaped = false; continue; }
        if character == '\\' { escaped = true; continue; }
        if let Some(current) = quote { if character == current { quote = None; } continue; }
        if rule[index..].starts_with("##") && templates == 0 { return (rule[..index].trim(), Some(&rule[index..])); }
        if templates == 0 && rule[index..].starts_with("{{") { templates = 2; next = index + 2; }
        else if templates > 0 && character == '{' { templates += 1; }
        else if templates > 0 && character == '}' { templates -= 1; }
        else if matches!(character, '\'' | '"' | '`') { quote = Some(character); }
    }
    (rule, None)
}

/// 绝对 URL 补全
pub fn resolve_url(base: Option<&str>, rel: &str) -> String {
    if rel.trim().is_empty() { return String::new(); }
    // 请求选项不属于URL路径，不能让URL编码改写JSON或相对地址的基准。
    let Ok((path, options)) = crate::crawler::split_search_url(rel.trim(), None) else { return rel.to_string(); };
    let base = base.and_then(|base| crate::crawler::split_search_url(base, None).ok()).map(|(path, _)| path);
    let url = if path.starts_with("http://") || path.starts_with("https://") { path.to_string() }
        else { base.and_then(|base| Url::parse(base).ok()).and_then(|base| base.join(path).ok())
            .map(|url| url.to_string()).unwrap_or_else(|| path.to_string()) };
    match options { Some(options) => format!("{url},{options}"), None => url }
}

/// 执行 Legado 形式的正则替换: "##pattern##replacement" 或 "##pattern"
pub(crate) fn apply_replace_regex(text: &str, rule: &str) -> String {
    let parts: Vec<&str> = rule.split("##").collect();
    if parts.len() >= 2 {
        let pattern = parts[1];
        let replacement = if parts.len() >= 3 { parts[2] } else { "" };
        if let Ok(re) = Regex::new(pattern) {
            if parts.len() > 3 {
                return re.find(text).map(|found| re.replace(found.as_str(), replacement).to_string()).unwrap_or_default();
            }
            return re.replace_all(text, replacement).to_string();
        }
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_css_rule_parsing() {
        let (sel, attr) = RuleEngine::parse_css_rule("class.title@text");
        assert_eq!(sel, ".title");
        assert_eq!(attr.as_deref(), Some("text"));

        let (sel, attr) = RuleEngine::parse_css_rule("tag.div class.item tag.a@href");
        assert_eq!(sel, "div .item a");
        assert_eq!(attr.as_deref(), Some("href"));

        // Legado 的 class. 简写：多个类名表示同一元素同时含这些 class。
        let (sel, _) = RuleEngine::parse_css_rule("class.Gap_size-4s__F67Nf Gap_direction-x__RsHk8");
        assert_eq!(sel, ".Gap_size-4s__F67Nf.Gap_direction-x__RsHk8");
        let (sel, _) = RuleEngine::parse_css_rule("class.c_row");
        assert_eq!(sel, ".c_row");
    }

    #[test]
    fn test_extract_html() {
        let html = r#"
            <html>
                <body>
                    <div class="book-name">宿命之环</div>
                    <ul class="chapters">
                        <li><a href="/ch1.html">第一章 远方来信</a></li>
                        <li><a href="/ch2.html">第二章 异变</a></li>
                    </ul>
                </body>
            </html>
        "#;

        let title = RuleEngine::extract_single(html, "class.book-name@text", None);
        assert_eq!(title.as_deref(), Some("宿命之环"));

        let chapters = RuleEngine::extract_list(html, "ul.chapters li a@text", None);
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0], "第一章 远方来信");

        let links = RuleEngine::extract_list(html, "ul.chapters li a@href", Some("https://example.com/book/"));
        assert_eq!(links.len(), 2);
        assert_eq!(links[0], "https://example.com/ch1.html");
    }

    #[test]
    fn test_attribute_only_rule_targets_item_itself() {
        let html = r#"<a class="book-name" href="/book/9">三体</a>"#;
        assert_eq!(RuleEngine::extract_single(html, "@text", None).as_deref(), Some("三体"));
        assert_eq!(
            RuleEngine::extract_single(html, "@href", Some("https://x.test/")).as_deref(),
            Some("https://x.test/book/9")
        );
        assert_eq!(RuleEngine::extract_list(html, "a@text", None), vec!["三体"]);
    }

    #[test]
    fn test_legado_chained_selectors_indices_and_fallback() {
        let html = r#"<div class="entry"><h2><a href="/1">三体</a><a href="/other">其它书</a></h2></div>"#;
        assert_eq!(RuleEngine::extract_single(html, "h2@a@href", Some("https://s.test")).as_deref(), Some("https://s.test/1"));
        assert_eq!(RuleEngine::extract_single(html, "a.0@text", None).as_deref(), Some("三体"));
        assert_eq!(RuleEngine::extract_single(html, "a.-1@text", None).as_deref(), Some("其它书"));
        assert_eq!(RuleEngine::extract_single(html, ".missing@text||h2@a.0@text", None).as_deref(), Some("三体"));
    }

    #[test]
    fn test_empty_link_does_not_invent_a_book_url() {
        assert_eq!(RuleEngine::extract_single("<a>无链接</a>", "a@href", Some("https://s.test")), None);
        assert_eq!(resolve_url(Some("https://s.test"), ""), "");
        assert_eq!(RuleEngine::extract_single("<a href='/1'>三体</a>", "href", Some("https://s.test")).as_deref(), Some("https://s.test/1"));
    }

    #[test]
    fn test_text_selector_and_script_element_limit() {
        let html = "<div><a href='/toc'>章节列表</a><a href='/other'>其它链接</a></div>";
        assert_eq!(RuleEngine::extract_single(html, "text.章节列表@href", Some("https://s.test/book")).as_deref(), Some("https://s.test/toc"));
        assert!(RuleEngine::extract_script_elements(html, "*", 20).is_err());
        assert_eq!(RuleEngine::extract_script_elements(html, "a", 1024).unwrap().len(), 2);
    }

    #[test]
    fn test_json_array_and_url_template_rules() {
        let json = r#"{"list":[{"id":42,"name":"三体"},{"id":43,"name":"三体2"}]}"#;
        let items = RuleEngine::extract_list(json, "$.list", None);
        assert_eq!(items.len(), 2);
        assert_eq!(RuleEngine::extract_single(&items[0], "https://s.test/book?id={{$.id}}", None).as_deref(), Some("https://s.test/book?id=42"));
        assert_eq!(RuleEngine::extract_single("{}", "https://s.test/book?id={{$.id}}", None), None);
        assert_eq!(RuleEngine::extract_single("<a href='/book/9.html'>三体</a>", "{{@@a.0@href##\\.html$}}/", Some("https://s.test")).as_deref(), Some("https://s.test/book/9/"));
        assert_eq!(RuleEngine::extract_single("<h1>三体</h1>", "{{baseUrl}}", Some("https://s.test/book/9")).as_deref(), Some("https://s.test/book/9"));
    }

    #[test]
    fn test_content_extraction() {
        let html = r#"
            <div id="content">
                夜幕降临。<br/>
                古老街道上的煤气路灯逐一亮起。<br><br>
                蒸汽机车发出低沉的轰鸣声。
            </div>
        "#;

        let content = RuleEngine::extract_content(html, "#content", None);
        assert!(content.contains("夜幕降临。"));
        assert!(content.contains("蒸汽机车发出低沉的轰鸣声。"));
    }

    #[test]
    fn test_content_selector_chains_fallback_and_inline_cleanup() {
        let html = "<article><p>章节标题</p><p>第一段<br>第二段</p></article><div class='message'>备用正文</div>";
        let content = RuleEngine::extract_content(html, "article@p!0@html||.message@html", None);
        assert!(content.contains("第一段") && content.contains("第二段"));
        assert!(!content.contains("章节标题") && !content.contains("备用正文"));
        let content = RuleEngine::extract_content("<div id='content'><h1>标题</h1>正文</div>", "id.content@html##<h1>.*?</h1>", None);
        assert!(content.contains("正文") && !content.contains("标题"));
    }

    #[test]
    fn test_bare_json_rules_combinations_and_real_text_nodes() {
        let json = r#"{"data":{"books":[{"title":"三体","free":false}]},"labels":["科幻","经典"]}"#;
        assert_eq!(RuleEngine::extract_elements(json, "data.books").len(), 1);
        assert_eq!(RuleEngine::extract_list(json, ".labels", None), vec!["科幻", "经典"]);
        assert_eq!(RuleEngine::extract_list(json, "@JSON:data.books[0].free", None), vec!["false"]);
        let html = "<p>A<span>嵌套</span>B</p><p>C</p><a data-key='a||b'>链接</a>";
        assert_eq!(RuleEngine::extract_list(html, "p.0@textNodes", None), vec!["A\nB"]);
        assert_eq!(RuleEngine::extract_list(html, "p.0@text&&p.1@text", None), vec!["A 嵌套 B", "C"]);
        assert_eq!(RuleEngine::extract_list(html, "p.0@text%%p.1@text", None), vec!["A 嵌套 B", "C"]);
        assert_eq!(RuleEngine::extract_list(html, "a[data-key='a||b']@text||p@text", None), vec!["链接"]);
        assert_eq!(RuleEngine::extract_list("<a data-real='第一章'>隐藏</a>", "@@data-real", None), vec!["第一章"]);
    }

    #[test]
    fn test_legacy_json_array_dot_and_first_match_replacements_preserve_literal_keys() {
        let json = r#"[{"title":"第一章"},{"title":"第二章"}]"#;
        assert_eq!(RuleEngine::extract_elements(json, "$.[*]"), RuleEngine::extract_elements(json, "$[*]"));
        assert_eq!(RuleEngine::extract_list(r#"{"key.[":["正常"]}"#, "$['key.['][*]", None), vec!["正常"]);
        let nested = r#"{"books":[{"title":"三体"}]}"#;
        assert_eq!(RuleEngine::extract_list(nested, "$..[*].title", None), vec!["三体"]);
        assert_eq!(apply_replace_regex("ab12cd34", "##(\\d+)##N$1###"), "N12");
        assert_eq!(apply_replace_regex("ab12cd34", "##(\\d+)##N$1"), "abN12cdN34");
        assert_eq!(apply_replace_regex("abc", "##\\d+##x###"), "");
        assert_eq!(split_rule_regex("a[data-key='##literal']@text##replace"), ("a[data-key='##literal']@text", Some("##replace")));
        assert_eq!(split_rule_regex("{{({nested:{x:'##literal'}}).nested.x}}##replace"), ("{{({nested:{x:'##literal'}}).nested.x}}", Some("##replace")));
    }

    #[test]
    fn test_legado_colon_indices_are_discrete_but_brackets_are_ranges() {
        let html = "<ul><li>A</li><li>B</li><li>C</li><li>D</li><li>E</li></ul>";
        assert_eq!(RuleEngine::extract_list(html, "li!0:-1@text", None), vec!["B", "C", "D"]);
        assert_eq!(RuleEngine::extract_list(html, "li.0:-1:2@text", None), vec!["A", "E", "C"]);
        assert_eq!(RuleEngine::extract_list(html, "li[1:3]@text", None), vec!["B", "C", "D"]);
        assert_eq!(RuleEngine::extract_list(html, "li[-1:0:2]@text", None), vec!["E", "C", "A"]);
        assert_eq!(RuleEngine::extract_list(html, "li[!1:3]@text", None), vec!["A", "E"]);
        assert_eq!(RuleEngine::extract_list(html, "ul@children.1@text", None), vec!["B"]);
        assert!(RuleEngine::extract_list(html, "li[999999999999999999999:0]@text", None).len() <= 5);
    }

    #[test]
    fn test_content_honors_text_nodes_and_discards_scripts_styles() {
        let html = "<article>第一段<BR data-x='1'>第二段<span>广告</span><script>秘密脚本</script><style>样式</style></article>";
        let content = RuleEngine::extract_content(html, "article@html", None);
        assert!(content.contains("第一段") && content.contains("第二段"));
        assert!(!content.contains("秘密脚本") && !content.contains("样式") && !content.contains("<"));
        let content = RuleEngine::extract_content("<article>直接正文<span>嵌套广告</span></article>", "article@textNodes", None);
        assert!(content.contains("直接正文") && !content.contains("嵌套广告"));
    }
}
