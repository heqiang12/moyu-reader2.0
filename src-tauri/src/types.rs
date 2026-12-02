use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub book_url: String,
    pub name: String,
    pub author: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_cover_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intro: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_intro: Option<String>,
    pub origin: String,
    pub origin_name: String,
    pub dur_chapter_index: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dur_chapter_title: Option<String>,
    pub total_chapter_num: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_chapter_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_chapter_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_count: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_update: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dur_chapter_time: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<SearchBook>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BookChapter {
    pub url: String,
    pub title: String,
    pub index: i32,
    pub book_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_volume: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variables: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchBook {
    pub book_url: String,
    pub name: String,
    pub author: String,
    pub origin: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toc_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_chapter_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intro: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_count: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<SearchBook>>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub(crate) struct RuleContext {
    #[serde(default)]
    pub variables: BTreeMap<String, String>,
    pub book: Option<SearchBook>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchBatch {
    pub request_id: String,
    pub books: Vec<SearchBook>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchProgress {
    pub request_id: String,
    pub completed_sources: usize,
    pub total_sources: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchEnd {
    pub request_id: String,
    pub total_sources: usize,
    pub failed_sources: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreKind {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuleSearch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub book_list: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intro: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub book_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_chapter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_count: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuleBookInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub init: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intro: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_chapter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toc_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub word_count: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuleToc {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_list: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_toc_url: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RuleContent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_content_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replace_regex: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BookSource {
    pub book_source_name: String,
    pub book_source_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub book_source_group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub book_source_type: Option<i32>,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub enabled_explore: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explore_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_order: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<i32>,
    #[serde(
        default,
        deserialize_with = "deserialize_source_update_time",
        skip_serializing_if = "Option::is_none"
    )]
    pub last_update_time: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub book_source_comment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    #[serde(alias = "bookSourceVariable", skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,

    // 详细规则（兼容新旧 Legado 同时存在 ruleX 与 xRule 的情况）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_search: Option<RuleSearch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_rule: Option<RuleSearch>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_explore: Option<RuleSearch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explore_rule: Option<RuleSearch>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_book_info: Option<RuleBookInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub book_info_rule: Option<RuleBookInfo>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_toc: Option<RuleToc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toc_rule: Option<RuleToc>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_content: Option<RuleContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_rule: Option<RuleContent>,
    // 未支持的Legado字段仍原样保留，启停或重新保存不能删掉它们。
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn deserialize_source_update_time<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Timestamp {
        Number(i64),
        Text(String),
    }

    let timestamp = Option::<Timestamp>::deserialize(deserializer)
        .map_err(|_| serde::de::Error::custom("lastUpdateTime 必须是整数或整数字符串"))?;
    match timestamp {
        Some(Timestamp::Number(value)) => Ok(Some(value)),
        Some(Timestamp::Text(value)) => value
            .trim()
            .parse::<i64>()
            .map(Some)
            .map_err(|_| serde::de::Error::custom("lastUpdateTime 不是有效的整数")),
        None => Ok(None),
    }
}

impl BookSource {
    pub fn get_rule_search(&self) -> Option<&RuleSearch> {
        self.rule_search.as_ref().or(self.search_rule.as_ref())
    }

    pub fn get_rule_explore(&self) -> Option<&RuleSearch> {
        // Legado 在发现规则 bookList 为空时回退到搜索规则。
        [self.rule_explore.as_ref(), self.explore_rule.as_ref()]
            .into_iter()
            .flatten()
            .find(|rule| rule.book_list.as_deref().is_some_and(|list| !list.trim().is_empty()))
            .or(self.get_rule_search())
    }

    pub fn get_rule_toc(&self) -> Option<&RuleToc> {
        self.rule_toc.as_ref().or(self.toc_rule.as_ref())
    }

    pub fn get_rule_content(&self) -> Option<&RuleContent> {
        self.rule_content.as_ref().or(self.content_rule.as_ref())
    }

    pub fn get_rule_book_info(&self) -> Option<&RuleBookInfo> {
        self.rule_book_info.as_ref().or(self.book_info_rule.as_ref())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceHealthResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    pub book_source_url: String,
    pub is_alive: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_code: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookUpdateResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    pub book_url: String,
    pub name: String,
    pub has_update: bool,
    pub old_total: i32,
    pub new_total: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_chapter_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WarehouseCollectionItem {
    pub id: String,
    pub title: String,
    pub json_url: String,
    pub time_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WarehouseSyncOptions {
    pub request_id: String,
    pub mode: String,
    pub source_url: Option<String>,
    pub keyword: Option<String>,
    pub target_count: Option<usize>,
    pub max_scan: Option<usize>,
    pub timeout_secs: Option<u64>,
    pub verify_toc: Option<bool>,
    pub use_blacklist: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WarehouseLogItem {
    pub name: String,
    pub url: String,
    /// "saved" | "skipped" | "failed"
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WarehouseSyncProgress {
    pub request_id: String,
    /// "fetching_list" | "probing" | "done" | "cancelled"
    pub stage: String,
    pub scanned: usize,
    pub max_scan: usize,
    pub saved: usize,
    pub target_count: usize,
    pub skipped: usize,
    pub failed: usize,
    pub elapsed_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_item: Option<WarehouseLogItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

// ---- 全局快捷键配置 ----

fn default_boss_shortcut() -> String {
    "Alt+Q".to_string()
}

fn default_boss_alt_shortcut() -> String {
    "Control+Alt+M".to_string()
}

fn default_next_line_shortcut() -> String {
    "Control+Alt+Right".to_string()
}

fn default_prev_line_shortcut() -> String {
    "Control+Alt+Left".to_string()
}

fn default_opacity_up_shortcut() -> String {
    "Control+Alt+Up".to_string()
}

fn default_opacity_down_shortcut() -> String {
    "Control+Alt+Down".to_string()
}

/// 全局快捷键配置；空字符串表示停用该动作
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutConfig {
    #[serde(default = "default_boss_shortcut")]
    pub boss: String,
    #[serde(default = "default_boss_alt_shortcut")]
    pub boss_alt: String,
    #[serde(default = "default_next_line_shortcut")]
    pub next_line: String,
    #[serde(default = "default_prev_line_shortcut")]
    pub prev_line: String,
    #[serde(default = "default_opacity_up_shortcut")]
    pub opacity_up: String,
    #[serde(default = "default_opacity_down_shortcut")]
    pub opacity_down: String,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            boss: default_boss_shortcut(),
            boss_alt: default_boss_alt_shortcut(),
            next_line: default_next_line_shortcut(),
            prev_line: default_prev_line_shortcut(),
            opacity_up: default_opacity_up_shortcut(),
            opacity_down: default_opacity_down_shortcut(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutFailure {
    /// 动作标识：boss / bossAlt / nextLine / prevLine / opacityUp / opacityDown / config
    pub action: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutSaveResult {
    pub config: ShortcutConfig,
    pub failures: Vec<ShortcutFailure>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_batch_matches_frontend_fields() {
        let batch = SearchBatch { request_id: "request-1".into(), books: vec![] };
        assert_eq!(serde_json::to_value(batch).unwrap(), serde_json::json!({
            "requestId": "request-1", "books": []
        }));
        let end = SearchEnd { request_id: "request-1".into(), total_sources: 2, failed_sources: 1, error: Some("书源请求失败".into()) };
        assert_eq!(serde_json::to_value(end).unwrap(), serde_json::json!({
            "requestId": "request-1", "totalSources": 2, "failedSources": 1, "error": "书源请求失败"
        }));
        let progress = SearchProgress { request_id: "request-1".into(), completed_sources: 1, total_sources: 2 };
        assert_eq!(serde_json::to_value(progress).unwrap(), serde_json::json!({
            "requestId": "request-1", "completedSources": 1, "totalSources": 2
        }));
    }

    #[test]
    fn source_health_result_matches_frontend_fields() {
        let healthy = SourceHealthResult {
            request_id: None,
            book_source_url: "https://example.com".into(),
            is_alive: true,
            latency_ms: Some(150),
            status_code: Some(200),
            error: None,
        };
        assert_eq!(serde_json::to_value(healthy).unwrap(), serde_json::json!({
            "bookSourceUrl": "https://example.com",
            "isAlive": true,
            "latencyMs": 150,
            "statusCode": 200,
        }));

        let failed = SourceHealthResult {
            request_id: Some("probe-1".into()),
            book_source_url: "https://dead.com".into(),
            is_alive: false,
            latency_ms: None,
            status_code: None,
            error: Some("连接超时".into()),
        };
        assert_eq!(serde_json::to_value(failed).unwrap(), serde_json::json!({
            "requestId": "probe-1",
            "bookSourceUrl": "https://dead.com",
            "isAlive": false,
            "error": "连接超时",
        }));
    }

    #[test]
    fn shortcut_config_uses_camel_case_and_defaults() {
        let config = ShortcutConfig::default();
        assert_eq!(serde_json::to_value(&config).unwrap(), serde_json::json!({
            "boss": "Alt+Q",
            "bossAlt": "Control+Alt+M",
            "nextLine": "Control+Alt+Right",
            "prevLine": "Control+Alt+Left",
            "opacityUp": "Control+Alt+Up",
            "opacityDown": "Control+Alt+Down",
        }));

        // 旧版/缺字段配置应回退默认值，空字符串保留为“停用”
        let partial: ShortcutConfig = serde_json::from_value(serde_json::json!({
            "boss": "",
        })).unwrap();
        assert_eq!(partial.boss, "");
        assert_eq!(partial.boss_alt, "Control+Alt+M");
        assert_eq!(partial.opacity_down, "Control+Alt+Down");
    }
}
