use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use rusqlite::{params, Connection, OptionalExtension, Result};
use crate::types::{Book, BookChapter, BookSource, RuleContext, SearchBook};

#[cfg(not(feature = "legado-core"))]
const PARSER_VERSION: i32 = 3;
#[cfg(feature = "legado-core")]
const PARSER_VERSION: i32 = 4;

fn source_parsing_fingerprint(raw: &str) -> Option<serde_json::Value> {
    let mut value: serde_json::Value = serde_json::from_str(raw).ok()?;
    if let Some(map) = value.as_object_mut() {
        for metadata_key in [
            "enabled",
            "enabledExplore",
            "customOrder",
            "weight",
            "bookSourceGroup",
            "bookSourceName",
            "bookSourceComment",
            "lastUpdateTime",
            "respondTime",
            "bookSourceGrade",
        ] {
            map.remove(metadata_key);
        }
    }
    Some(value)
}

pub(crate) fn source_rule_hash(raw: &str) -> String {
    let canonical = source_parsing_fingerprint(raw)
        .and_then(|v| serde_json::to_string(&v).ok())
        .unwrap_or_else(|| raw.to_string());
    let digest = ring::digest::digest(&ring::digest::SHA256, canonical.as_bytes());
    let mut hex = String::with_capacity(digest.as_ref().len() * 2);
    for byte in digest.as_ref() {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

pub(crate) fn source_parsing_rule_hash(source: &BookSource) -> Result<String> {
    let raw = serde_json::to_string(source)
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    Ok(source_rule_hash(&raw))
}

fn chapter_key(title: &str) -> String {
    static PREFIX: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let prefix = PREFIX.get_or_init(|| regex::Regex::new(r"^\s*(?:第\s*[0-9零〇一二三四五六七八九十百千万两]+\s*[章节回]\s*|[0-9]+[.．、:：\s]+)").unwrap());
    let name: String = prefix.replace(title, "").chars().filter(|c| c.is_alphanumeric()).collect();
    if name.is_empty() { title.chars().filter(|c| c.is_alphanumeric()).collect() } else { name }
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

/// 单个书源的搜索健康度，只由搜索结果更新。
#[derive(Clone, Copy, Debug, Default)]
pub struct SourceHealth {
    pub ok_count: i64,
    pub fail_count: i64,
    pub fail_streak: i64,
    pub avg_ms: i64,
    pub last_fail_at: i64,
}

impl SourceHealth {
    /// 0=A 健康，1=B 新源/数据不足，2=C 较差，3=D 连续失败本次跳过。
    pub fn tier(&self, now: i64) -> u8 {
        if self.ok_count + self.fail_count == 0 { return 1; }
        // 连续失败 5 次且最近 7 天内仍在失败才算死源，超期给一次重试机会。
        if self.fail_streak >= 5 && now - self.last_fail_at < 7 * 86_400 { return 3; }
        if self.fail_streak >= 3 { return 2; }
        // 一次都没成功过的源不再给满额超时，避免每次搜索都白等它。
        if self.ok_count == 0 { return 2; }
        let total = self.ok_count + self.fail_count;
        if self.ok_count > 0 && self.fail_count * 10 < total * 3 { return 0; }
        if self.fail_count >= 3 && self.ok_count * 10 <= total * 7 { return 2; }
        1
    }
}

impl Database {
    pub fn new(path: PathBuf) -> Result<Self> {
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_tables()?;
        Ok(db)
    }

    pub fn new_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_tables()?;
        Ok(db)
    }

    fn init_tables(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS books (
                book_url TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                author TEXT NOT NULL,
                kind TEXT,
                cover_url TEXT,
                custom_cover_url TEXT,
                intro TEXT,
                custom_intro TEXT,
                origin TEXT NOT NULL,
                origin_name TEXT NOT NULL,
                dur_chapter_index INTEGER DEFAULT 0,
                dur_chapter_title TEXT,
                total_chapter_num INTEGER DEFAULT 0,
                latest_chapter_title TEXT,
                latest_chapter_time TEXT,
                group_id INTEGER,
                word_count TEXT,
                can_update INTEGER DEFAULT 1,
                custom_order INTEGER DEFAULT 0,
                dur_chapter_time INTEGER DEFAULT 0,
                sources_json TEXT
            );

            CREATE TABLE IF NOT EXISTS book_sources (
                book_source_url TEXT PRIMARY KEY,
                book_source_name TEXT NOT NULL,
                book_source_group TEXT,
                book_source_type INTEGER DEFAULT 0,
                enabled INTEGER DEFAULT 1,
                enabled_explore INTEGER DEFAULT 0,
                explore_url TEXT,
                search_url TEXT,
                custom_order INTEGER DEFAULT 0,
                weight INTEGER DEFAULT 0,
                last_update_time INTEGER DEFAULT 0,
                raw_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS chapter_cache (
                book_url TEXT NOT NULL,
                chapter_index INTEGER NOT NULL,
                chapter_url TEXT NOT NULL,
                title TEXT,
                content TEXT,
                PRIMARY KEY (book_url, chapter_index)
            );

            CREATE TABLE IF NOT EXISTS chapter_list_cache (
                book_url TEXT PRIMARY KEY,
                chapters_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS rule_context (
                source_url TEXT NOT NULL,
                book_url TEXT NOT NULL,
                chapter_url TEXT NOT NULL,
                raw_json TEXT NOT NULL,
                PRIMARY KEY (source_url, book_url, chapter_url)
            );
            CREATE TABLE IF NOT EXISTS script_host_cache (
                source_url TEXT NOT NULL,
                cache_key TEXT NOT NULL,
                kind TEXT NOT NULL,
                value TEXT NOT NULL,
                expires_at INTEGER NOT NULL,
                PRIMARY KEY (source_url, cache_key, kind)
            );
            CREATE TABLE IF NOT EXISTS failed_source_blacklist (
                book_source_url TEXT PRIMARY KEY,
                reason TEXT NOT NULL,
                expires_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS source_health (
                book_source_url TEXT PRIMARY KEY,
                ok_count INTEGER NOT NULL DEFAULT 0,
                fail_count INTEGER NOT NULL DEFAULT 0,
                fail_streak INTEGER NOT NULL DEFAULT 0,
                avg_ms INTEGER NOT NULL DEFAULT 0,
                last_ok_at INTEGER NOT NULL DEFAULT 0,
                last_fail_at INTEGER NOT NULL DEFAULT 0
            );
            ",
        )?;
        let _ = conn.execute("ALTER TABLE books ADD COLUMN sources_json TEXT", []);
        for table in ["chapter_cache", "chapter_list_cache"] {
            let columns = conn.prepare(&format!("PRAGMA table_info({table})"))?
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>>>()?;
            let adding_rule_hash = !columns.iter().any(|column| column == "rule_hash");
            for (name, definition) in [
                ("parser_version", "INTEGER NOT NULL DEFAULT 0"),
                ("source_url", "TEXT NOT NULL DEFAULT ''"),
                ("rule_hash", "TEXT NOT NULL DEFAULT ''"),
            ] {
                if !columns.iter().any(|column| column == name) {
                    conn.execute(&format!("ALTER TABLE {table} ADD COLUMN {name} {definition}"), [])?;
                }
            }
            if adding_rule_hash {
                // 从无 rule_hash 的 v4 旧库升级时，按当前 book_sources 为可确认归属的旧缓存补齐规则指纹；
                // 无法确认归属（缺少 source_url 或源已不在库中）的缓存保持空指纹，仅作离线副本保留。
                let source_hashes: Vec<(String, String)> = {
                    let mut stmt = conn.prepare("SELECT book_source_url, raw_json FROM book_sources")?;
                    let rows = stmt
                        .query_map([], |row| {
                            let url: String = row.get(0)?;
                            let raw: String = row.get(1)?;
                            Ok((url, source_rule_hash(&raw)))
                        })?
                        .collect::<Result<Vec<_>>>()?;
                    rows
                };
                for (src_url, hash) in source_hashes {
                    conn.execute(
                        &format!(
                            "UPDATE {table} SET rule_hash = ?1 WHERE source_url = ?2 AND parser_version = ?3 AND rule_hash = ''"
                        ),
                        params![hash, src_url, PARSER_VERSION],
                    )?;
                }
            }
        }
        drop(conn);
        // 兼容旧记录：已缓存目录但入架总章数为零，只补齐元数据。
        for book in self.get_bookshelf()?.into_iter().filter(|book| book.total_chapter_num == 0) {
            self.get_cached_chapter_list(&book.book_url)?;
        }
        Ok(())
    }

    // --- 书架操作 ---
    pub fn get_bookshelf(&self) -> Result<Vec<Book>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT book_url, name, author, kind, cover_url, custom_cover_url,
                    intro, custom_intro, origin, origin_name, dur_chapter_index,
                    dur_chapter_title, total_chapter_num, latest_chapter_title,
                    latest_chapter_time, group_id, word_count, can_update,
                    custom_order, dur_chapter_time, sources_json
             FROM books ORDER BY dur_chapter_time DESC, custom_order ASC",
        )?;

        let rows = stmt.query_map([], |row| {
            let sources_str: Option<String> = row.get(20)?;
            let sources = sources_str.and_then(|s| serde_json::from_str::<Vec<SearchBook>>(&s).ok());
            Ok(Book {
                book_url: row.get(0)?,
                name: row.get(1)?,
                author: row.get(2)?,
                kind: row.get(3)?,
                cover_url: row.get(4)?,
                custom_cover_url: row.get(5)?,
                intro: row.get(6)?,
                custom_intro: row.get(7)?,
                origin: row.get(8)?,
                origin_name: row.get(9)?,
                dur_chapter_index: row.get(10)?,
                dur_chapter_title: row.get(11)?,
                total_chapter_num: row.get(12)?,
                latest_chapter_title: row.get(13)?,
                latest_chapter_time: row.get(14)?,
                group: row.get(15)?,
                word_count: row.get(16)?,
                can_update: row.get::<_, Option<i32>>(17)?.map(|v| v != 0),
                order: row.get(18)?,
                dur_chapter_time: row.get(19)?,
                sources,
            })
        })?;

        let mut books = Vec::new();
        for r in rows {
            books.push(r?);
        }
        Ok(books)
    }

    pub fn get_book(&self, book_url: &str) -> Result<Option<Book>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT book_url, name, author, kind, cover_url, custom_cover_url,
                    intro, custom_intro, origin, origin_name, dur_chapter_index,
                    dur_chapter_title, total_chapter_num, latest_chapter_title,
                    latest_chapter_time, group_id, word_count, can_update,
                    custom_order, dur_chapter_time, sources_json
             FROM books WHERE book_url = ?1",
        )?;

        let mut rows = stmt.query_map([book_url], |row| {
            let sources_str: Option<String> = row.get(20)?;
            let sources = sources_str.and_then(|s| serde_json::from_str::<Vec<SearchBook>>(&s).ok());
            Ok(Book {
                book_url: row.get(0)?,
                name: row.get(1)?,
                author: row.get(2)?,
                kind: row.get(3)?,
                cover_url: row.get(4)?,
                custom_cover_url: row.get(5)?,
                intro: row.get(6)?,
                custom_intro: row.get(7)?,
                origin: row.get(8)?,
                origin_name: row.get(9)?,
                dur_chapter_index: row.get(10)?,
                dur_chapter_title: row.get(11)?,
                total_chapter_num: row.get(12)?,
                latest_chapter_title: row.get(13)?,
                latest_chapter_time: row.get(14)?,
                group: row.get(15)?,
                word_count: row.get(16)?,
                can_update: row.get::<_, Option<i32>>(17)?.map(|v| v != 0),
                order: row.get(18)?,
                dur_chapter_time: row.get(19)?,
                sources,
            })
        })?;

        if let Some(r) = rows.next() {
            Ok(Some(r?))
        } else {
            Ok(None)
        }
    }

    pub fn save_book(&self, book: &SearchBook) -> Result<Book> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        let sources_json = book.sources.as_ref().and_then(|s| serde_json::to_string(s).ok());
        conn.execute(
            "INSERT INTO books (
                book_url, name, author, kind, cover_url, intro, origin, origin_name,
                dur_chapter_index, total_chapter_num, latest_chapter_title, dur_chapter_time, sources_json
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0, 0, ?9, ?10, ?11)
            ON CONFLICT(book_url) DO UPDATE SET
                name = excluded.name,
                author = excluded.author,
                cover_url = COALESCE(books.cover_url, excluded.cover_url),
                intro = COALESCE(books.intro, excluded.intro),
                latest_chapter_title = COALESCE(excluded.latest_chapter_title, books.latest_chapter_title),
                sources_json = COALESCE(excluded.sources_json, books.sources_json)",
            params![
                book.book_url,
                book.name,
                book.author,
                book.kind,
                book.cover_url,
                book.intro,
                book.origin,
                book.origin_name.as_deref().unwrap_or(&book.origin),
                book.latest_chapter_title,
                now,
                sources_json,
            ],
        )?;

        drop(conn);
        self.get_cached_chapter_list(&book.book_url)?;
        self.get_book(&book.book_url)?.ok_or(rusqlite::Error::QueryReturnedNoRows)
    }

    pub fn change_book_source(
        &self,
        old_book_url: &str,
        new_book_url: &str,
        new_origin: &str,
        new_origin_name: &str,
    ) -> Result<Option<Book>> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let position: Option<(i32, Option<String>)> = tx.query_row(
            "SELECT dur_chapter_index, dur_chapter_title FROM books WHERE book_url = ?1",
            params![old_book_url], |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional()?;
        let Some((index, title)) = position else { return Ok(None); };
        let raw: Option<String> = tx.query_row(
            "SELECT chapters_json FROM chapter_list_cache WHERE book_url = ?1 AND parser_version = ?2 AND source_url = ?3",
            params![new_book_url, PARSER_VERSION, new_origin], |row| row.get(0),
        ).optional()?;
        let chapters: Vec<BookChapter> = raw.and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default();
        let title = match title.filter(|title| !title.trim().is_empty()) {
            Some(title) => title,
            None => {
                let raw: Option<String> = tx.query_row("SELECT chapters_json FROM chapter_list_cache WHERE book_url = ?1",
                    params![old_book_url], |row| row.get(0)).optional()?;
                let chapters: Vec<BookChapter> = raw.and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default();
                chapters.into_iter().find(|chapter| chapter.index == index).map(|chapter| chapter.title)
                    .ok_or(rusqlite::Error::QueryReturnedNoRows)?
            },
        };
        let key = chapter_key(&title);
        // shortcut: 只自动匹配唯一规范化标题；不同编辑版本的标题需显式人工确认时再扩展。
        let mut matches = chapters.iter().enumerate().filter(|(position, chapter)| {
            !key.is_empty() && chapter_key(&chapter.title) == key && chapter.is_volume != Some(true)
                && !chapter.url.trim().is_empty() && chapter.book_url == new_book_url && chapter.index == *position as i32
        });
        let (_, chapter) = matches.next().ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        if matches.next().is_some() { return Err(rusqlite::Error::QueryReturnedNoRows); }
        tx.execute(
            "UPDATE books SET book_url = ?1, origin = ?2, origin_name = ?3,
                    total_chapter_num = ?5, dur_chapter_title = ?6, dur_chapter_index = ?7 WHERE book_url = ?4",
            params![new_book_url, new_origin, new_origin_name, old_book_url, chapters.len() as i32, chapter.title, chapter.index],
        )?;
        if old_book_url != new_book_url {
            tx.execute("DELETE FROM chapter_list_cache WHERE book_url = ?1", params![old_book_url])?;
            tx.execute("DELETE FROM rule_context WHERE book_url = ?1", params![old_book_url])?;
        }
        tx.execute("DELETE FROM chapter_cache WHERE book_url = ?1", params![old_book_url])?;
        tx.commit()?;
        drop(conn);
        self.get_book(new_book_url)
    }

    pub fn delete_book(&self, book_url: &str) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM books WHERE book_url = ?1", params![book_url])?;
        tx.execute("DELETE FROM chapter_cache WHERE book_url = ?1", params![book_url])?;
        tx.execute("DELETE FROM chapter_list_cache WHERE book_url = ?1", params![book_url])?;
        tx.execute("DELETE FROM rule_context WHERE book_url = ?1", params![book_url])?;
        tx.commit()?;
        Ok(())
    }

    pub fn save_book_progress(&self, book_url: &str, dur_chapter_index: i32, dur_chapter_title: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE books SET dur_chapter_index = ?1, dur_chapter_title = COALESCE(?2, dur_chapter_title), dur_chapter_time = ?3 WHERE book_url = ?4",
            params![dur_chapter_index, dur_chapter_title, now, book_url],
        )?;
        Ok(())
    }

    pub fn update_book_latest(&self, book_url: &str, total_chapter_num: i32, latest_chapter_title: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE books SET total_chapter_num = ?1, latest_chapter_title = COALESCE(?2, latest_chapter_title) WHERE book_url = ?3",
            params![total_chapter_num, latest_chapter_title, book_url],
        )?;
        Ok(())
    }

    pub fn invalidate_chapter_list_cache(&self, book_url: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM chapter_list_cache WHERE book_url = ?1",
            params![book_url],
        )?;
        Ok(())
    }

    pub fn update_book_group(&self, book_url: &str, group_id: Option<i32>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE books SET group_id = ?1 WHERE book_url = ?2",
            params![group_id, book_url],
        )?;
        Ok(())
    }

    pub fn import_local_txt(&self, name: &str, author: Option<&str>, content: &str) -> Result<Book> {
        let clean_name = if name.trim().is_empty() { "未命名本地书籍" } else { name.trim() };
        let clean_author = author.map(|s| s.trim()).filter(|s| !s.is_empty()).unwrap_or("本地导入");
        let now = chrono::Utc::now().timestamp_millis();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(now as u128);
        let book_url = format!("local://{:x}", nanos);

        let re = regex::Regex::new(
            r"(?m)^\s*(第[0-9一二三四五六七八九十百千两]+[章回节卷集幕部篇][^\r\n]{0,45}|Chapter\s+[0-9]+[^\r\n]{0,45}|Section\s+[0-9]+[^\r\n]{0,45}|(?:引子|序言|序章|前言|楔子|尾声|后记|番外(?:篇)?)[^\r\n]{0,45})\s*$"
        ).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;

        let mut matches: Vec<(usize, usize, String)> = Vec::new();
        for mat in re.find_iter(content) {
            let title = mat.as_str().trim().to_string();
            matches.push((mat.start(), mat.end(), title));
        }

        let mut chapters: Vec<BookChapter> = Vec::new();
        let mut chapter_contents: Vec<String> = Vec::new();

        if matches.is_empty() {
            let title = "全一章".to_string();
            let chapter_url = format!("{}/0", book_url);
            chapters.push(BookChapter {
                url: chapter_url,
                title,
                index: 0,
                book_url: book_url.clone(),
                ..Default::default()
            });
            chapter_contents.push(content.to_string());
        } else {
            let mut curr_idx = 0;
            if matches[0].0 > 0 {
                let intro_text = content[..matches[0].0].trim();
                if !intro_text.is_empty() {
                    let title = "序章 / 前言".to_string();
                    let chapter_url = format!("{}/{}", book_url, curr_idx);
                    chapters.push(BookChapter {
                        url: chapter_url,
                        title,
                        index: curr_idx,
                        book_url: book_url.clone(),
                        ..Default::default()
                    });
                    chapter_contents.push(intro_text.to_string());
                    curr_idx += 1;
                }
            }

            for i in 0..matches.len() {
                let content_start = matches[i].1;
                let end = if i + 1 < matches.len() { matches[i + 1].0 } else { content.len() };
                let ch_title = matches[i].2.clone();
                let ch_content = content[content_start..end].trim().to_string();
                let chapter_url = format!("{}/{}", book_url, curr_idx);
                chapters.push(BookChapter {
                    url: chapter_url,
                    title: ch_title,
                    index: curr_idx,
                    book_url: book_url.clone(),
                    ..Default::default()
                });
                chapter_contents.push(ch_content);
                curr_idx += 1;
            }
        }

        let total_num = chapters.len() as i32;
        let latest_title = chapters.last().map(|c| c.title.clone());

        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;

        tx.execute(
            "INSERT INTO books (
                book_url, name, author, kind, intro, origin, origin_name,
                dur_chapter_index, total_chapter_num, latest_chapter_title, dur_chapter_time, can_update
            ) VALUES (?1, ?2, ?3, '本地书籍', '本地导入文本', 'local', '本地书籍', 0, ?4, ?5, ?6, 0)",
            params![book_url, clean_name, clean_author, total_num, latest_title, now],
        )?;

        let json_str = serde_json::to_string(&chapters).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        tx.execute(
            "INSERT INTO chapter_list_cache (book_url, chapters_json, updated_at, parser_version, source_url)
             VALUES (?1, ?2, ?3, ?4, 'local')",
            params![book_url, json_str, now, PARSER_VERSION],
        )?;

        for (ch, text) in chapters.iter().zip(chapter_contents.iter()) {
            tx.execute(
                "INSERT INTO chapter_cache (book_url, chapter_index, chapter_url, title, content, parser_version, source_url)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'local')",
                params![book_url, ch.index, ch.url, ch.title, text, PARSER_VERSION],
            )?;
        }

        tx.commit()?;
        drop(conn);

        self.get_book(&book_url)?.ok_or(rusqlite::Error::QueryReturnedNoRows)
    }

    // --- 书源操作 ---
    pub fn get_book_sources(&self) -> Result<Vec<BookSource>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT raw_json FROM book_sources ORDER BY custom_order ASC, weight DESC")?;
        let rows = stmt.query_map([], |row| {
            let json_str: String = row.get(0)?;
            Ok(json_str)
        })?;

        let mut sources = Vec::new();
        for r in rows {
            if let Ok(json_str) = r {
                if let Ok(src) = serde_json::from_str::<BookSource>(&json_str) {
                    sources.push(src);
                }
            }
        }
        Ok(sources)
    }

    pub fn get_enabled_book_sources(&self) -> Result<Vec<BookSource>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT raw_json FROM book_sources WHERE enabled = 1 ORDER BY custom_order ASC, weight DESC")?;
        let rows = stmt.query_map([], |row| {
            let json_str: String = row.get(0)?;
            Ok(json_str)
        })?;

        let mut sources = Vec::new();
        for r in rows {
            if let Ok(json_str) = r {
                if let Ok(src) = serde_json::from_str::<BookSource>(&json_str) {
                    sources.push(src);
                }
            }
        }
        Ok(sources)
    }

    pub fn get_book_source(&self, url: &str) -> Result<Option<BookSource>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT raw_json FROM book_sources WHERE book_source_url = ?1")?;
        let mut rows = stmt.query_map([url], |row| {
            let json_str: String = row.get(0)?;
            Ok(json_str)
        })?;

        if let Some(r) = rows.next() {
            if let Ok(json_str) = r {
                if let Ok(src) = serde_json::from_str::<BookSource>(&json_str) {
                    return Ok(Some(src));
                }
            }
        }
        Ok(None)
    }

    pub fn save_book_source(&self, source: &BookSource) -> Result<()> {
        self.save_book_sources(&[source.clone()])
    }

    pub fn save_book_sources(&self, sources: &[BookSource]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let now = chrono::Utc::now().timestamp_millis();
        {
            let mut stmt = tx.prepare(
                "INSERT INTO book_sources (
                    book_source_url, book_source_name, book_source_group, book_source_type,
                    enabled, enabled_explore, explore_url, search_url, custom_order, weight,
                    last_update_time, raw_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                ON CONFLICT(book_source_url) DO UPDATE SET
                    book_source_name = excluded.book_source_name,
                    book_source_group = excluded.book_source_group,
                    book_source_type = excluded.book_source_type,
                    enabled = excluded.enabled,
                    enabled_explore = excluded.enabled_explore,
                    explore_url = excluded.explore_url,
                    search_url = excluded.search_url,
                    custom_order = excluded.custom_order,
                    weight = excluded.weight,
                    last_update_time = excluded.last_update_time,
                    raw_json = excluded.raw_json",
            )?;

            for source in sources {
                let raw_json = serde_json::to_string(source).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
                let new_hash = source_rule_hash(&raw_json);
                let previous: Option<String> = tx.query_row("SELECT raw_json FROM book_sources WHERE book_source_url = ?1", [&source.book_source_url], |row| row.get(0)).optional()?;
                let old_hash = previous.as_deref().map(source_rule_hash);
                let rule_changed = old_hash.as_deref() != Some(new_hash.as_str());
                if rule_changed {
                    // 仅在解析或请求规则变化（含删源后以不同规则同URL重导）时失效旧规则指纹下的目录与正文缓存；
                    // 启停/排序/名称/注释变更保留全部缓存，书架阅读进度始终保留。
                    tx.execute(
                        "DELETE FROM chapter_list_cache WHERE source_url = ?1 AND rule_hash != ?2",
                        params![&source.book_source_url, &new_hash],
                    )?;
                    tx.execute(
                        "DELETE FROM chapter_cache WHERE source_url = ?1 AND rule_hash != ?2",
                        params![&source.book_source_url, &new_hash],
                    )?;
                    if previous.is_some() {
                        tx.execute("DELETE FROM rule_context WHERE source_url = ?1 AND chapter_url != ''", [&source.book_source_url])?;
                        let book_contexts: Vec<(String, String)> = {
                            let mut ctx_stmt = tx.prepare(
                                "SELECT book_url, raw_json FROM rule_context WHERE source_url = ?1 AND book_url != '' AND chapter_url = ''",
                            )?;
                            let rows = ctx_stmt
                                .query_map([&source.book_source_url], |row| Ok((row.get(0)?, row.get(1)?)))?
                                .collect::<Result<Vec<_>>>()?;
                            rows
                        };
                        for (ctx_book_url, ctx_raw) in book_contexts {
                            if let Ok(mut ctx) = serde_json::from_str::<RuleContext>(&ctx_raw) {
                                if let Some(ref mut book) = ctx.book {
                                    // 清除由旧规则派生的 tocUrl 及详情字段，同时保留书籍变量以便下次按新规则重取目录。
                                    book.toc_url = None;
                                    book.latest_chapter_title = None;
                                    book.intro = None;
                                    book.word_count = None;
                                    book.kind = None;
                                    book.cover_url = None;
                                    let updated_raw = serde_json::to_string(&ctx)
                                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
                                    tx.execute(
                                        "UPDATE rule_context SET raw_json = ?1 WHERE source_url = ?2 AND book_url = ?3 AND chapter_url = ''",
                                        params![updated_raw, &source.book_source_url, ctx_book_url],
                                    )?;
                                }
                            }
                        }
                    }
                }
                stmt.execute(params![
                    source.book_source_url,
                    source.book_source_name,
                    source.book_source_group,
                    source.book_source_type.unwrap_or(0),
                    if source.enabled { 1 } else { 0 },
                    if source.enabled_explore { 1 } else { 0 },
                    source.explore_url,
                    source.search_url,
                    source.custom_order.unwrap_or(0),
                    source.weight.unwrap_or(0),
                    now,
                    raw_json,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_book_source(&self, url: &str) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM book_sources WHERE book_source_url = ?1", params![url])?;
        tx.execute("DELETE FROM rule_context WHERE source_url = ?1", params![url])?;
        tx.execute("DELETE FROM script_host_cache WHERE source_url = ?1", params![url])?;
        tx.execute("DELETE FROM source_health WHERE book_source_url = ?1", params![url])?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_all_book_sources(&self) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM book_sources", [])?;
        tx.execute("DELETE FROM rule_context", [])?;
        tx.execute("DELETE FROM script_host_cache WHERE source_url != ''", [])?;
        tx.execute("DELETE FROM source_health", [])?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn get_rule_context(&self, source_url: &str, book_url: &str, chapter_url: &str) -> Result<RuleContext> {
        let raw: Option<String> = self.conn.lock().unwrap().query_row(
            "SELECT raw_json FROM rule_context WHERE source_url = ?1 AND book_url = ?2 AND chapter_url = ?3",
            params![source_url, book_url, chapter_url], |row| row.get(0),
        ).optional()?;
        match raw {
            Some(raw) => serde_json::from_str(&raw).map_err(|e|
                rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))),
            None => Ok(RuleContext::default()),
        }
    }

    pub(crate) fn get_host_cache(&self, source: &str, key: &str, kind: &str) -> Result<Option<String>> {
        self.conn.lock().unwrap().query_row(
            "SELECT value FROM script_host_cache WHERE source_url = ?1 AND cache_key = ?2 AND kind = ?3 AND (expires_at = 0 OR expires_at > ?4)",
            params![source, key, kind, chrono::Utc::now().timestamp()], |row| row.get(0),
        ).optional()
    }

    pub(crate) fn put_host_cache(&self, source: &str, key: &str, kind: &str, value: &str, seconds: u32) -> Result<(), String> {
        if key.is_empty() || key.len() > 256 || value.len() > 3 * 1024 * 1024 { return Err("核心缓存键或内容超过安全限制".into()); }
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let now = chrono::Utc::now().timestamp();
        tx.execute("DELETE FROM script_host_cache WHERE expires_at != 0 AND expires_at <= ?1", [now]).map_err(|e| e.to_string())?;
        let (source_size, total_size, entries): (i64, i64, i64) = tx.query_row(
            "SELECT COALESCE(SUM(CASE WHEN source_url = ?1 THEN length(CAST(value AS BLOB)) ELSE 0 END), 0),
                    COALESCE(SUM(length(CAST(value AS BLOB))), 0), COUNT(CASE WHEN source_url = ?1 THEN 1 END)
             FROM script_host_cache WHERE NOT (source_url = ?1 AND cache_key = ?2 AND kind = ?3)",
            params![source, key, kind], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|e| e.to_string())?;
        if source_size + value.len() as i64 > 8 * 1024 * 1024 || total_size + value.len() as i64 > 64 * 1024 * 1024 || entries >= 2048 {
            return Err("核心缓存超过容量限制，原缓存未覆盖".into());
        }
        tx.execute(
            "INSERT INTO script_host_cache VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(source_url, cache_key, kind) DO UPDATE SET value = excluded.value, expires_at = excluded.expires_at",
            params![source, key, kind, value, if seconds == 0 { 0 } else { now + i64::from(seconds) }],
        ).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    pub(crate) fn delete_host_cache(&self, source: &str, key: &str) -> Result<()> {
        self.conn.lock().unwrap().execute("DELETE FROM script_host_cache WHERE source_url = ?1 AND cache_key = ?2", params![source, key])?;
        Ok(())
    }

    pub fn is_source_blacklisted(&self, source_url: &str) -> Result<Option<String>> {
        let now = chrono::Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();
        let row: Option<(String, i64)> = conn.query_row(
            "SELECT reason, expires_at FROM failed_source_blacklist WHERE book_source_url = ?1",
            [source_url],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ).optional()?;
        match row {
            Some((reason, expires_at)) if expires_at > now => Ok(Some(reason)),
            Some(_) => {
                let _ = conn.execute("DELETE FROM failed_source_blacklist WHERE book_source_url = ?1", [source_url]);
                Ok(None)
            }
            None => Ok(None),
        }
    }

    pub fn mark_source_blacklisted(&self, source_url: &str, reason: &str, ttl_secs: i64) -> Result<()> {
        let now = chrono::Utc::now().timestamp();
        let expires_at = now.saturating_add(ttl_secs.max(1));
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute("DELETE FROM failed_source_blacklist WHERE expires_at <= ?1", [now]);
        conn.execute(
            "INSERT INTO failed_source_blacklist (book_source_url, reason, expires_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(book_source_url) DO UPDATE SET reason = excluded.reason, expires_at = excluded.expires_at",
            params![source_url, reason, expires_at],
        )?;
        Ok(())
    }

    pub fn get_blacklist_count(&self) -> Result<usize> {
        let now = chrono::Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute("DELETE FROM failed_source_blacklist WHERE expires_at <= ?1", [now]);
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM failed_source_blacklist", [], |r| r.get(0))?;
        Ok(count.max(0) as usize)
    }

    pub fn clear_source_blacklist(&self) -> Result<usize> {
        let conn = self.conn.lock().unwrap();
        let removed = conn.execute("DELETE FROM failed_source_blacklist", [])?;
        Ok(removed)
    }

    pub fn get_source_health(&self) -> Result<std::collections::HashMap<String, SourceHealth>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT book_source_url, ok_count, fail_count, fail_streak, avg_ms, last_fail_at FROM source_health",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, SourceHealth {
                ok_count: r.get(1)?,
                fail_count: r.get(2)?,
                fail_streak: r.get(3)?,
                avg_ms: r.get(4)?,
                last_fail_at: r.get(5)?,
            }))
        })?;
        let mut health = std::collections::HashMap::new();
        for row in rows { let (url, value) = row?; health.insert(url, value); }
        Ok(health)
    }

    /// 记录一次搜索成败，耗时按 7:3 平滑更新，避免单次抖动影响排序。
    pub fn record_source_result(&self, source_url: &str, ok: bool, elapsed_ms: i64) -> Result<()> {
        let now = chrono::Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();
        if ok {
            conn.execute(
                "INSERT INTO source_health (book_source_url, ok_count, avg_ms, last_ok_at)
                 VALUES (?1, 1, ?2, ?3)
                 ON CONFLICT(book_source_url) DO UPDATE SET
                   ok_count = ok_count + 1,
                   fail_streak = 0,
                   avg_ms = CASE WHEN avg_ms = 0 THEN ?2 ELSE (avg_ms * 7 + ?2 * 3) / 10 END,
                   last_ok_at = ?3",
                params![source_url, elapsed_ms.max(0), now],
            )?;
        } else {
            conn.execute(
                "INSERT INTO source_health (book_source_url, fail_count, fail_streak, last_fail_at)
                 VALUES (?1, 1, 1, ?2)
                 ON CONFLICT(book_source_url) DO UPDATE SET
                   fail_count = fail_count + 1,
                   fail_streak = fail_streak + 1,
                   last_fail_at = ?2",
                params![source_url, now],
            )?;
        }
        Ok(())
    }

    pub(crate) fn save_rule_context(&self, source_url: &str, book_url: &str, chapter_url: &str, context: &RuleContext) -> Result<()> {
        Self::write_rule_context(&self.conn.lock().unwrap(), source_url, book_url, chapter_url, context)
    }

    fn write_rule_context(conn: &Connection, source_url: &str, book_url: &str, chapter_url: &str, context: &RuleContext) -> Result<()> {
        let raw = serde_json::to_string(context).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        conn.execute(
            "INSERT INTO rule_context (source_url, book_url, chapter_url, raw_json) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(source_url, book_url, chapter_url) DO UPDATE SET raw_json = excluded.raw_json",
            params![source_url, book_url, chapter_url, raw],
        )?;
        Ok(())
    }

    // --- 章节与缓存操作 ---
    pub fn save_chapter_list(&self, book_url: &str, source_url: &str, chapters: &[BookChapter]) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        Self::write_chapter_list(&tx, book_url, source_url, chapters)?;
        tx.commit()
    }

    fn lookup_source_rule_hash(conn: &Connection, source_url: &str) -> Result<String> {
        let raw: Option<String> = conn.query_row(
            "SELECT raw_json FROM book_sources WHERE book_source_url = ?1",
            [source_url],
            |row| row.get(0),
        ).optional()?;
        Ok(raw.as_deref().map(source_rule_hash).unwrap_or_default())
    }

    fn write_chapter_list(conn: &Connection, book_url: &str, source_url: &str, chapters: &[BookChapter]) -> Result<()> {
        let json_str = serde_json::to_string(chapters).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        let now = chrono::Utc::now().timestamp_millis();
        let rule_hash = Self::lookup_source_rule_hash(conn, source_url)?;
        let previous: Option<(String, i32, String, String)> = conn.query_row(
            "SELECT chapters_json, parser_version, source_url, rule_hash FROM chapter_list_cache WHERE book_url = ?1",
            params![book_url],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).optional()?;

        if let Some((old_json, old_version, old_source, old_rule_hash)) = previous {
            if old_version != PARSER_VERSION || old_source != source_url || old_rule_hash != rule_hash {
                conn.execute("DELETE FROM chapter_cache WHERE book_url = ?1", [book_url])?;
                conn.execute("DELETE FROM rule_context WHERE book_url = ?1 AND chapter_url != ''", [book_url])?;
            } else if old_json != json_str {
                if let Ok(old_chapters) = serde_json::from_str::<Vec<BookChapter>>(&old_json) {
                    let old_by_idx: std::collections::HashMap<i32, &BookChapter> =
                        old_chapters.iter().map(|ch| (ch.index, ch)).collect();
                    let mut preserved_indices = std::collections::HashSet::new();
                    let mut preserved_urls = std::collections::HashSet::new();
                    for ch in chapters {
                        if ch.is_volume != Some(true)
                            && old_by_idx.get(&ch.index).is_some_and(|old_ch| *old_ch == ch)
                        {
                            preserved_indices.insert(ch.index);
                            if !ch.url.is_empty() {
                                preserved_urls.insert(ch.url.as_str());
                            }
                        }
                    }

                    // 逐章比对身份与解析条件：只清理发生变更、被移除或新增覆盖的章号，保留其余无关章节正文与上下文。
                    let existing_indices: Vec<i32> = {
                        let mut stmt = conn.prepare("SELECT chapter_index FROM chapter_cache WHERE book_url = ?1")?;
                        let rows = stmt
                            .query_map([book_url], |row| row.get(0))?
                            .collect::<Result<Vec<i32>>>()?;
                        rows
                    };
                    for cached_idx in existing_indices {
                        if !preserved_indices.contains(&cached_idx) {
                            conn.execute(
                                "DELETE FROM chapter_cache WHERE book_url = ?1 AND chapter_index = ?2",
                                params![book_url, cached_idx],
                            )?;
                        }
                    }

                    let mut stale_urls = std::collections::HashSet::new();
                    for chapter in &old_chapters {
                        if !chapter.url.is_empty()
                            && !preserved_urls.contains(chapter.url.as_str())
                            && stale_urls.insert(chapter.url.as_str())
                        {
                            conn.execute(
                                "DELETE FROM rule_context WHERE source_url = ?1 AND book_url = ?2 AND chapter_url = ?3",
                                params![source_url, book_url, chapter.url],
                            )?;
                        }
                    }
                } else {
                    conn.execute("DELETE FROM chapter_cache WHERE book_url = ?1", [book_url])?;
                    conn.execute("DELETE FROM rule_context WHERE book_url = ?1 AND chapter_url != ''", [book_url])?;
                }
            }
        }
        conn.execute(
            "INSERT INTO chapter_list_cache (book_url, chapters_json, updated_at, parser_version, source_url, rule_hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(book_url) DO UPDATE SET chapters_json = excluded.chapters_json, updated_at = excluded.updated_at,
                 parser_version = excluded.parser_version, source_url = excluded.source_url, rule_hash = excluded.rule_hash",
            params![book_url, json_str, now, PARSER_VERSION, source_url, rule_hash],
        )?;
        // 更新书本的总章节数
        conn.execute(
            "UPDATE books SET total_chapter_num = ?1 WHERE book_url = ?2",
            params![chapters.len() as i32, book_url],
        )?;
        Ok(())
    }

    pub(crate) fn has_current_chapter_list(&self, book_url: &str, source_url: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let rule_hash = Self::lookup_source_rule_hash(&conn, source_url)?;
        if source_url != "local" && rule_hash.is_empty() {
            return Ok(false);
        }
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM chapter_list_cache WHERE book_url = ?1 AND parser_version = ?2 AND source_url = ?3 AND rule_hash = ?4)",
            params![book_url, PARSER_VERSION, source_url, rule_hash], |row| row.get(0),
        )
    }

    pub fn get_cached_chapter_list(&self, book_url: &str) -> Result<Option<Vec<BookChapter>>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT chapters_json FROM chapter_list_cache WHERE book_url = ?1")?;
        let mut rows = stmt.query_map([book_url], |row| {
            let json_str: String = row.get(0)?;
            Ok(json_str)
        })?;

        if let Some(r) = rows.next() {
            if let Ok(json_str) = r {
                if let Ok(chapters) = serde_json::from_str::<Vec<BookChapter>>(&json_str) {
                    // 目录可能先于入架被缓存；命中缓存也需补齐书籍总章数。
                    conn.execute(
                        "UPDATE books SET total_chapter_num = ?1 WHERE book_url = ?2 AND total_chapter_num = 0 AND ?1 > 0",
                        params![chapters.len() as i32, book_url],
                    )?;
                    return Ok(Some(chapters));
                }
            }
        }
        Ok(None)
    }

    pub fn save_chapter_content(&self, book_url: &str, source_url: &str, chapter_index: i32, chapter_url: &str, title: &str, content: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        Self::write_chapter_content(&conn, book_url, source_url, chapter_index, chapter_url, title, content)
    }

    fn write_chapter_content(conn: &Connection, book_url: &str, source_url: &str, chapter_index: i32, chapter_url: &str, title: &str, content: &str) -> Result<()> {
        let rule_hash = Self::lookup_source_rule_hash(conn, source_url)?;
        conn.execute(
            "INSERT INTO chapter_cache (book_url, chapter_index, chapter_url, title, content, parser_version, source_url, rule_hash)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(book_url, chapter_index) DO UPDATE SET content = excluded.content, title = excluded.title,
                 chapter_url = excluded.chapter_url, parser_version = excluded.parser_version, source_url = excluded.source_url,
                 rule_hash = excluded.rule_hash",
            params![book_url, chapter_index, chapter_url, title, content, PARSER_VERSION, source_url, rule_hash],
        )?;
        Ok(())
    }

    pub(crate) fn save_core_result(&self, source: &BookSource, contexts: &[(String, String, RuleContext)],
        chapters: Option<(&str, &[BookChapter])>, content: Option<(&BookChapter, &str)>) -> Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let current: Option<String> = tx.query_row("SELECT raw_json FROM book_sources WHERE book_source_url = ?1", [&source.book_source_url], |row| row.get(0)).optional()?;
        let expected_hash = source_parsing_rule_hash(source)?;
        if current.as_deref().map(source_rule_hash).as_deref() != Some(expected_hash.as_str()) {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        for (book_url, chapter_url, context) in contexts {
            Self::write_rule_context(&tx, &source.book_source_url, book_url, chapter_url, context)?;
        }
        if let Some((url, list)) = chapters { Self::write_chapter_list(&tx, url, &source.book_source_url, list)?; }
        if let Some((chapter, text)) = content {
            Self::write_chapter_content(&tx, &chapter.book_url, &source.book_source_url, chapter.index, &chapter.url, &chapter.title, text)?;
        }
        tx.commit()
    }

    pub(crate) fn get_current_chapter_content(&self, book_url: &str, source_url: &str, chapter_index: i32, chapter_url: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let rule_hash = Self::lookup_source_rule_hash(&conn, source_url)?;
        if source_url != "local" && rule_hash.is_empty() {
            return Ok(None);
        }
        conn.query_row(
            "SELECT content FROM chapter_cache WHERE book_url = ?1 AND chapter_index = ?2 AND chapter_url = ?3 AND parser_version = ?4 AND source_url = ?5 AND rule_hash = ?6",
            params![book_url, chapter_index, chapter_url, PARSER_VERSION, source_url, rule_hash], |row| row.get(0),
        ).optional()
    }

    pub fn get_cached_chapter_content(&self, book_url: &str, chapter_index: i32) -> Result<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT content FROM chapter_cache WHERE book_url = ?1 AND chapter_index = ?2")?;
        let mut rows = stmt.query_map(params![book_url, chapter_index], |row| {
            let content: String = row.get(0)?;
            Ok(content)
        })?;

        if let Some(r) = rows.next() {
            return Ok(Some(r?));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn core_result_is_atomic_and_rejects_changed_or_deleted_source() {
        let db = Database::new_in_memory().unwrap();
        let (book, chapters) = book_with_chapters();
        let source = BookSource { book_source_url: book.origin.clone(), book_source_name: "夹具源".into(), ..Default::default() };
        db.save_book_source(&source).unwrap();
        db.save_book(&book).unwrap();
        db.save_book_progress(&book.book_url, 1, Some(&chapters[1].title)).unwrap();
        let contexts = vec![(book.book_url.clone(), String::new(), RuleContext { book: Some(book.clone()), variables: BTreeMap::from([("id".into(), "new".into())]) })];
        db.conn.lock().unwrap().execute_batch("CREATE TRIGGER reject_core_cache BEFORE INSERT ON chapter_cache BEGIN SELECT RAISE(ABORT, 'fixture database failure'); END;").unwrap();
        assert!(db.save_core_result(&source, &contexts, Some((&book.book_url, &chapters)), Some((&chapters[0], "完整正文"))).is_err());
        assert!(db.get_rule_context(&book.origin, &book.book_url, "").unwrap().variables.is_empty());
        assert!(db.get_cached_chapter_list(&book.book_url).unwrap().is_none());
        assert!(db.get_cached_chapter_content(&book.book_url, 0).unwrap().is_none());
        assert_eq!(db.get_book(&book.book_url).unwrap().unwrap().dur_chapter_index, 1);
        db.conn.lock().unwrap().execute_batch("DROP TRIGGER reject_core_cache;").unwrap();
        db.save_core_result(&source, &contexts, Some((&book.book_url, &chapters)), Some((&chapters[0], "完整正文"))).unwrap();
        let mut changed = source.clone();
        changed.search_url = Some("/new-search".into());
        db.save_book_source(&changed).unwrap();
        assert!(db.save_core_result(&source, &contexts, Some((&book.book_url, &chapters)), None).is_err());
        assert!(db.get_cached_chapter_list(&book.book_url).unwrap().is_none());
        db.delete_book_source(&book.origin).unwrap();
        assert!(db.save_core_result(&changed, &contexts, None, None).is_err());
        assert!(db.get_rule_context(&book.origin, &book.book_url, "").unwrap().variables.is_empty());
    }

    #[test]
    fn test_host_cache_expiry_quota_and_failed_replace_preserve_values() {
        let db = Database::new_in_memory().unwrap();
        db.put_host_cache("source", "expired", "text", "old", 1).unwrap();
        db.conn.lock().unwrap().execute("UPDATE script_host_cache SET expires_at = 1", []).unwrap();
        assert_eq!(db.get_host_cache("source", "expired", "text").unwrap(), None);
        db.put_host_cache("source", "token", "text", "原值", 0).unwrap();
        assert!(db.put_host_cache("source", "token", "text", &"x".repeat(3 * 1024 * 1024 + 1), 0).is_err());
        assert_eq!(db.get_host_cache("source", "token", "text").unwrap().as_deref(), Some("原值"));
        let large = "x".repeat(3 * 1024 * 1024);
        db.put_host_cache("source", "large1", "text", &large, 0).unwrap();
        db.put_host_cache("source", "large2", "text", &large, 0).unwrap();
        assert!(db.put_host_cache("source", "large3", "text", &large, 0).is_err());
        db.put_host_cache("source", "large1", "text", &large, 0).unwrap();
        assert_eq!(db.get_host_cache("source", "token", "text").unwrap().as_deref(), Some("原值"));
        db.delete_all_book_sources().unwrap();
        assert_eq!(db.get_host_cache("source", "token", "text").unwrap(), None);
    }

    fn book_with_chapters() -> (SearchBook, Vec<BookChapter>) {
        let book: SearchBook = serde_json::from_value(serde_json::json!({
            "bookUrl": "https://novel.test/book/2",
            "name": "目录预览书",
            "author": "测试作者",
            "origin": "https://novel.test"
        })).unwrap();
        let chapters = (0..2).map(|index| BookChapter {
            url: format!("{}/chapter/{}", book.book_url, index),
            title: format!("第 {} 章", index + 1),
            index,
            book_url: book.book_url.clone(),
            is_volume: None,
            base_url: None,
            variables: Default::default(),
        }).collect();
        (book, chapters)
    }

    #[test]
    fn test_previewed_chapter_count_survives_adding_book() {
        let db = Database::new_in_memory().unwrap();
        let (book, chapters) = book_with_chapters();
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        assert!(db.get_book(&book.book_url).unwrap().is_none());
        assert_eq!(db.save_book(&book).unwrap().total_chapter_num, 2);

        db.save_book_progress(&book.book_url, 1, Some(&chapters[1].title)).unwrap();
        let before = db.get_book(&book.book_url).unwrap().unwrap();
        let saved_again = db.save_book(&book).unwrap();
        assert_eq!(serde_json::to_value(saved_again).unwrap(), serde_json::to_value(before).unwrap());
        let shelf = db.get_bookshelf().unwrap();
        assert_eq!(shelf[0].dur_chapter_index, 1);
        assert_eq!(shelf[0].total_chapter_num, 2);
    }

    #[test]
    fn test_import_local_txt_and_update_group() {
        let db = Database::new_in_memory().unwrap();
        let sample = "作品简介：一本精彩的小说。\n\n第1章 异界苏醒\n正文第一章内容。\n\n第2章 魔法初窥\n正文第二章内容。";
        let book = db.import_local_txt("我的异界之旅", Some("测试笔名"), sample).unwrap();
        assert_eq!(book.name, "我的异界之旅");
        assert_eq!(book.author, "测试笔名");
        assert_eq!(book.origin, "local");
        assert_eq!(book.total_chapter_num, 3);

        let chapters = db.get_cached_chapter_list(&book.book_url).unwrap().unwrap();
        assert_eq!(chapters.len(), 3);
        assert_eq!(chapters[0].title, "序章 / 前言");
        assert_eq!(chapters[1].title, "第1章 异界苏醒");

        let c0 = db.get_cached_chapter_content(&book.book_url, 0).unwrap().unwrap();
        assert!(c0.contains("作品简介"));
        let c1 = db.get_cached_chapter_content(&book.book_url, 1).unwrap().unwrap();
        assert!(c1.contains("正文第一章内容"));

        db.update_book_group(&book.book_url, Some(3)).unwrap();
        let updated = db.get_book(&book.book_url).unwrap().unwrap();
        assert_eq!(updated.group, Some(3));
    }

    #[test]
    fn test_legacy_chapter_count_backfill_preserves_progress_and_cache() {
        let db = Database::new_in_memory().unwrap();
        let (book, chapters) = book_with_chapters();
        db.save_book_source(&BookSource { book_source_url: book.origin.clone(), book_source_name: "测试源".into(), enabled: true, ..Default::default() }).unwrap();
        db.save_book(&book).unwrap();
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        assert_eq!(db.get_book(&book.book_url).unwrap().unwrap().total_chapter_num, 2);
        db.save_book_progress(&book.book_url, 1, Some(&chapters[1].title)).unwrap();
        let cache_before: (String, i64) = {
            let conn = db.conn.lock().unwrap();
            conn.execute("UPDATE books SET total_chapter_num = 0", []).unwrap();
            conn.query_row("SELECT chapters_json, updated_at FROM chapter_list_cache", [],
                |row| Ok((row.get(0)?, row.get(1)?))).unwrap()
        };
        let mut expected = serde_json::to_value(db.get_book(&book.book_url).unwrap().unwrap()).unwrap();
        expected["totalChapterNum"] = serde_json::json!(2);

        // 重演已有数据库再次初始化；只修复缺失总章数，不刷新目录或覆盖定位。
        db.init_tables().unwrap();
        assert_eq!(serde_json::to_value(db.get_book(&book.book_url).unwrap().unwrap()).unwrap(), expected);
        let cache_after: (String, i64) = db.conn.lock().unwrap()
            .query_row("SELECT chapters_json, updated_at FROM chapter_list_cache", [],
                |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
        assert_eq!(cache_after, cache_before);
        db.init_tables().unwrap();
        assert_eq!(db.get_bookshelf().unwrap()[0].total_chapter_num, 2);
    }

    #[test]
    fn test_invalid_or_empty_cached_directory_does_not_invent_chapters() {
        for cached in ["[{}]", "not-json", "[]"] {
            let db = Database::new_in_memory().unwrap();
            let (book, _) = book_with_chapters();
            db.save_book(&book).unwrap();
            db.conn.lock().unwrap().execute(
                "INSERT INTO chapter_list_cache (book_url, chapters_json, updated_at) VALUES (?1, ?2, 1)",
                params![book.book_url, cached],
            ).unwrap();
            db.init_tables().unwrap();
            assert_eq!(db.get_bookshelf().unwrap()[0].total_chapter_num, 0);
        }
    }

    #[test]
    fn test_change_source_requires_directory_and_preserves_position() {
        let db = Database::new_in_memory().unwrap();
        let (book, old_chapters) = book_with_chapters();
        db.save_book(&book).unwrap();
        db.save_chapter_list(&book.book_url, &book.origin, &old_chapters).unwrap();
        db.save_book_progress(&book.book_url, 1, Some(&old_chapters[1].title)).unwrap();
        db.save_chapter_content(&book.book_url, &book.origin, 1, &old_chapters[1].url, &old_chapters[1].title, "原正文").unwrap();
        let before = serde_json::to_value(db.get_book(&book.book_url).unwrap()).unwrap();
        let new_url = "https://second.test/book/2";
        let new_chapters: Vec<_> = (0..3).map(|index| BookChapter {
            book_url: new_url.to_string(),
            url: format!("{new_url}/chapter/{index}"),
            index,
            title: format!("第{}章", index + 1),
            base_url: Some(new_url.to_string()),
            ..old_chapters[0].clone()
        }).collect();

        for cached in [None, Some(Vec::new()), Some(vec![new_chapters[0].clone()])] {
            if let Some(chapters) = cached { db.save_chapter_list(new_url, "https://second.test", &chapters).unwrap(); }
            assert!(db.change_book_source(&book.book_url, new_url, "https://second.test", "第二源").is_err());
            assert_eq!(serde_json::to_value(db.get_book(&book.book_url).unwrap()).unwrap(), before);
            assert_eq!(db.get_cached_chapter_list(&book.book_url).unwrap().unwrap().len(), 2);
            assert_eq!(db.get_cached_chapter_content(&book.book_url, 1).unwrap().as_deref(), Some("原正文"));
        }

        db.save_chapter_list(new_url, "https://second.test", &new_chapters).unwrap();
        let updated = db.change_book_source(&book.book_url, new_url, "https://second.test", "第二源").unwrap().unwrap();
        assert_eq!(updated.book_url, new_url);
        assert_eq!(updated.origin_name, "第二源");
        assert_eq!(updated.dur_chapter_index, 1);
        assert_eq!(updated.dur_chapter_title.as_deref(), Some("第2章"));
        assert_eq!(updated.total_chapter_num, 3);
        assert!(db.get_book(&book.book_url).unwrap().is_none());
        assert!(db.get_cached_chapter_list(&book.book_url).unwrap().is_none());
        assert!(db.get_cached_chapter_content(&book.book_url, 1).unwrap().is_none());
        assert_eq!(db.get_cached_chapter_list(new_url).unwrap().unwrap().len(), 3);
        assert!(db.change_book_source(&book.book_url, new_url, "https://second.test", "第二源").unwrap().is_none());
        db.change_book_source(new_url, new_url, "https://second.test", "第二源").unwrap().unwrap();
        assert_eq!(db.get_cached_chapter_list(new_url).unwrap().unwrap().len(), 3);
    }

    #[test]
    fn test_change_source_conflict_preserves_both_books_and_cache() {
        let db = Database::new_in_memory().unwrap();
        let (first, chapters) = book_with_chapters();
        let second = SearchBook {
            book_url: "https://second.test/book/2".to_string(),
            origin: "https://second.test".to_string(),
            ..first.clone()
        };
        for book in [&first, &second] {
            let chapters: Vec<_> = chapters.iter().map(|chapter| BookChapter {
                book_url: book.book_url.clone(),
                url: format!("{}/chapter/{}", book.book_url, chapter.index),
                base_url: Some(book.book_url.clone()),
                ..chapter.clone()
            }).collect();
            db.save_book(book).unwrap();
            db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
            db.save_chapter_content(&book.book_url, &book.origin, 0, &chapters[0].url, "第一章", &book.book_url).unwrap();
        }
        let before = serde_json::to_value(db.get_bookshelf().unwrap()).unwrap();
        assert!(db.change_book_source(&first.book_url, &second.book_url, "https://second.test", "第二源").is_err());
        assert_eq!(serde_json::to_value(db.get_bookshelf().unwrap()).unwrap(), before);
        for book in [&first, &second] {
            assert_eq!(db.get_cached_chapter_list(&book.book_url).unwrap().unwrap().len(), 2);
            assert_eq!(db.get_cached_chapter_content(&book.book_url, 0).unwrap().as_deref(), Some(book.book_url.as_str()));
        }
    }

    #[test]
    fn test_change_source_matches_unique_titles_across_reordered_shorter_catalogues() {
        assert_eq!(chapter_key("第十三章 射手和农场主"), chapter_key("13. 射手和农场主"));
        assert_ne!(chapter_key("第1章"), chapter_key("第2章"));
        let db = Database::new_in_memory().unwrap();
        let (book, seed) = book_with_chapters();
        let old: Vec<_> = ["第一章 起点", "第二章 夜访", "第三章 终局"].into_iter().enumerate().map(|(index, title)| BookChapter {
            index:index as i32, title:title.into(), url:format!("{}/chapter/{index}", book.book_url), ..seed[0].clone()
        }).collect();
        db.save_book(&book).unwrap();
        db.save_chapter_list(&book.book_url, &book.origin, &old).unwrap();
        db.save_book_progress(&book.book_url, 2, Some("第三章 终局")).unwrap();
        db.save_chapter_content(&book.book_url, &book.origin, 2, &old[2].url, &old[2].title, "旧源终局正文").unwrap();
        let before = serde_json::to_value(db.get_book(&book.book_url).unwrap()).unwrap();
        let new_url = "https://second.test/book";
        let new = |titles: &[&str]| titles.iter().enumerate().map(|(index, title)| BookChapter {
            book_url:new_url.into(), url:format!("{new_url}/{index}"), index:index as i32, title:(*title).into(), ..seed[0].clone()
        }).collect::<Vec<_>>();
        for titles in [&["1. 其它作品", "2. 夜访", "3. 其它章"][..], &["8. 终局", "9. 终局"][..]] {
            db.save_chapter_list(new_url, "https://second.test", &new(titles)).unwrap();
            assert!(db.change_book_source(&book.book_url, new_url, "https://second.test", "第二源").is_err());
            assert_eq!(serde_json::to_value(db.get_book(&book.book_url).unwrap()).unwrap(), before);
            assert_eq!(db.get_cached_chapter_content(&book.book_url, 2).unwrap().as_deref(), Some("旧源终局正文"));
        }
        db.save_chapter_list(new_url, "https://wrong.test", &new(&["8. 终局"])).unwrap();
        assert!(db.change_book_source(&book.book_url, new_url, "https://second.test", "第二源").is_err());
        db.save_chapter_list(new_url, "https://second.test", &new(&["8. 终局"])).unwrap();
        let updated = db.change_book_source(&book.book_url, new_url, "https://second.test", "第二源").unwrap().unwrap();
        assert_eq!(updated.dur_chapter_index, 0);
        assert_eq!(updated.dur_chapter_title.as_deref(), Some("8. 终局"));
        assert_eq!(updated.total_chapter_num, 1);
        assert!(db.get_book(&book.book_url).unwrap().is_none());
        assert!(db.get_cached_chapter_content(&book.book_url, 2).unwrap().is_none());
    }

    #[test]
    fn test_bookshelf_crud() {
        let db = Database::new_in_memory().unwrap();
        let book = SearchBook {
            book_url: "https://novel.test/book/1".to_string(),
            name: "诡秘之主".to_string(),
            author: "爱潜水的乌贼".to_string(),
            origin: "https://novel.test".to_string(),
            origin_name: Some("测试源".to_string()),
            cover_url: Some("https://novel.test/cover.jpg".to_string()),
            toc_url: None,
            latest_chapter_title: Some("第一章 绯红".to_string()),
            intro: Some("蒸汽朋克与克苏鲁".to_string()),
            word_count: Some("400万字".to_string()),
            kind: Some("奇幻".to_string()),
            sources: None,
        };

        let saved = db.save_book(&book).unwrap();
        assert_eq!(saved.name, "诡秘之主");

        let list = db.get_bookshelf().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].author, "爱潜水的乌贼");

        db.save_book_progress("https://novel.test/book/1", 5, Some("第六章 占卜家")).unwrap();
        let updated = db.get_book("https://novel.test/book/1").unwrap().unwrap();
        assert_eq!(updated.dur_chapter_index, 5);
        assert_eq!(updated.dur_chapter_title.as_deref(), Some("第六章 占卜家"));

        db.delete_book("https://novel.test/book/1").unwrap();
        assert_eq!(db.get_bookshelf().unwrap().len(), 0);
    }

    #[test]
    fn test_batch_sources_and_delete_transaction() {
        let db = Database::new_in_memory().unwrap();
        let s1 = BookSource {
            book_source_name: "源1".to_string(),
            book_source_url: "https://source1.com".to_string(),
            enabled: true,
            ..Default::default()
        };
        let s2 = BookSource {
            book_source_name: "源2".to_string(),
            book_source_url: "https://source2.com".to_string(),
            enabled: true,
            ..Default::default()
        };

        db.save_book_sources(&[s1, s2]).unwrap();
        let sources = db.get_book_sources().unwrap();
        assert_eq!(sources.len(), 2);
    }

    #[test]
    fn test_source_updates_preserve_unknown_top_level_and_nested_rules() {
        let raw = serde_json::json!({
            "bookSourceName": "原样源", "bookSourceUrl": "https://source.test", "enabled": true,
            "loginUrl": "/login", "jsLib": "function helper(){}", "future": {"value": null, "list": [false, 0]},
            "ruleSearch": {"bookList": "data.books", "futureRule": {"nested": true}},
            "searchRule": {"bookList": "items", "checkKeyWord": "三体"},
            "ruleBookInfo": {"tocUrl": "$.toc", "canReName": "true"},
            "bookInfoRule": {"init": "$.data", "extraInfo": null},
            "ruleToc": {"chapterList": "a", "isVolume": "$.volume", "preUpdateJs": "java.put('id','1')"},
            "tocRule": {"chapterList": "li", "updateTime": "$.time"},
            "ruleContent": {"content": "#content", "webJs": "document.body.innerText"},
            "contentRule": {"content": "$.text", "imageStyle": "full"},
            "ruleExplore": {"bookList": "a", "extraExplore": [1, 2]},
            "exploreRule": {"bookList": "li", "next": null}
        });
        let source: BookSource = serde_json::from_value(raw.clone()).unwrap();
        let db = Database::new_in_memory().unwrap();
        db.save_book_sources(&[source]).unwrap();
        let mut saved = db.get_book_source("https://source.test").unwrap().unwrap();
        saved.enabled = false;
        db.save_book_source(&saved).unwrap();
        let stored = serde_json::to_value(&db.get_book_sources().unwrap()[0]).unwrap();
        for (key, value) in raw.as_object().unwrap() {
            if key != "enabled" { assert_eq!(&stored[key], value, "保存书源丢失了字段 {key}"); }
        }
        assert_eq!(stored["enabled"], false);
        assert!(!db.get_enabled_book_sources().unwrap().iter().any(|s| s.book_source_url == "https://source.test"));
        assert_eq!(serde_json::to_value(&db.get_book_sources().unwrap()[0]).unwrap()["future"]["value"], serde_json::Value::Null);
    }

    #[test]
    fn test_rule_context_restart_and_legacy_cache_migration_preserve_progress() {
        let path = std::env::temp_dir().join("opencode").join(format!("moyu-context-{}-{}.db", std::process::id(), chrono::Utc::now().timestamp_nanos_opt().unwrap()));
        let db = Database::new(path.clone()).unwrap();
        let (book, chapters) = book_with_chapters();
        db.save_book_source(&BookSource { book_source_url: book.origin.clone(), book_source_name: "测试源".into(), enabled: true, ..Default::default() }).unwrap();
        db.save_book(&book).unwrap();
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        db.save_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url, &chapters[1].title, "旧版正文").unwrap();
        db.save_book_progress(&book.book_url, 1, Some(&chapters[1].title)).unwrap();
        let before = serde_json::to_value(db.get_book(&book.book_url).unwrap()).unwrap();
        let context = |value: &str| RuleContext { variables: BTreeMap::from([("id".into(), value.into())]), book: Some(book.clone()) };
        db.save_rule_context(&book.origin, "", "", &context("源")).unwrap();
        db.save_rule_context(&book.origin, &book.book_url, "", &context("书")).unwrap();
        db.save_rule_context(&book.origin, &book.book_url, &chapters[1].url, &context("章")).unwrap();
        db.save_rule_context("https://other.test", &book.book_url, "", &context("其它源")).unwrap();
        db.conn.lock().unwrap().execute_batch(
            "ALTER TABLE chapter_list_cache DROP COLUMN parser_version;
             ALTER TABLE chapter_list_cache DROP COLUMN source_url;
             ALTER TABLE chapter_cache DROP COLUMN parser_version;
             ALTER TABLE chapter_cache DROP COLUMN source_url;"
        ).unwrap();
        drop(db);
        let db = Database::new(path.clone()).unwrap();
        assert_eq!(serde_json::to_value(db.get_book(&book.book_url).unwrap()).unwrap(), before);
        assert_eq!(db.get_cached_chapter_list(&book.book_url).unwrap().unwrap().len(), 2);
        assert_eq!(db.get_cached_chapter_content(&book.book_url, 1).unwrap().as_deref(), Some("旧版正文"));
        assert!(!db.has_current_chapter_list(&book.book_url, &book.origin).unwrap());
        assert!(db.get_current_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url).unwrap().is_none());
        for (source, url, chapter, value) in [
            (book.origin.as_str(), "", "", "源"),
            (book.origin.as_str(), book.book_url.as_str(), "", "书"),
            (book.origin.as_str(), book.book_url.as_str(), chapters[1].url.as_str(), "章"),
            ("https://other.test", book.book_url.as_str(), "", "其它源"),
        ] { assert_eq!(db.get_rule_context(source, url, chapter).unwrap().variables["id"], value); }
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        assert!(db.has_current_chapter_list(&book.book_url, &book.origin).unwrap());
        assert!(!db.has_current_chapter_list(&book.book_url, "https://other.test").unwrap());
        db.save_chapter_content(&book.book_url, &book.origin, 1, "https://novel.test/new-url", "新标题", "完整正文").unwrap();
        assert!(db.get_current_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url).unwrap().is_none());
        assert!(db.get_current_chapter_content(&book.book_url, "https://other.test", 1, "https://novel.test/new-url").unwrap().is_none());
        assert_eq!(db.get_current_chapter_content(&book.book_url, &book.origin, 1, "https://novel.test/new-url").unwrap().as_deref(), Some("完整正文"));
        db.delete_book(&book.book_url).unwrap();
        assert!(db.get_rule_context(&book.origin, &book.book_url, "").unwrap().variables.is_empty());
        assert_eq!(db.get_rule_context(&book.origin, "", "").unwrap().variables["id"], "源");
        db.delete_book_source(&book.origin).unwrap();
        assert!(db.get_rule_context(&book.origin, "", "").unwrap().variables.is_empty());
        drop(db);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn test_failed_source_blacklist_lifecycle() {
        let db = Database::new_in_memory().unwrap();
        assert_eq!(db.get_blacklist_count().unwrap(), 0);
        assert_eq!(db.is_source_blacklisted("https://bad.test").unwrap(), None);

        db.mark_source_blacklisted("https://bad.test", "连接超时", 86400).unwrap();
        assert_eq!(db.get_blacklist_count().unwrap(), 1);
        assert_eq!(db.is_source_blacklisted("https://bad.test").unwrap().as_deref(), Some("连接超时"));

        // 过期条目自动失效并清理
        db.conn.lock().unwrap().execute("UPDATE failed_source_blacklist SET expires_at = 1", []).unwrap();
        assert_eq!(db.is_source_blacklisted("https://bad.test").unwrap(), None);
        assert_eq!(db.get_blacklist_count().unwrap(), 0);

        db.mark_source_blacklisted("https://bad2.test", "规则失效", 86400).unwrap();
        assert_eq!(db.clear_source_blacklist().unwrap(), 1);
        assert_eq!(db.get_blacklist_count().unwrap(), 0);
    }

    #[test]
    fn test_source_health_tiers_and_recording() {
        let db = Database::new_in_memory().unwrap();
        let url = "https://health.test";
        let now = chrono::Utc::now().timestamp();
        // 没记录过算新源，给一次机会
        assert_eq!(db.get_source_health().unwrap().get(url).map_or(1, |h| h.tier(now)), 1);

        for _ in 0..3 { db.record_source_result(url, false, 0).unwrap(); }
        let health = db.get_source_health().unwrap()[url];
        assert_eq!((health.fail_count, health.fail_streak), (3, 3));
        assert_eq!(health.tier(now), 2);
        // 一次都没成功过的源第一次失败就降到 C 档，不再给满额超时
        db.record_source_result("https://never-ok.test", false, 0).unwrap();
        assert_eq!(db.get_source_health().unwrap()["https://never-ok.test"].tier(now), 2);

        for _ in 0..2 { db.record_source_result(url, false, 0).unwrap(); }
        assert_eq!(db.get_source_health().unwrap()[url].tier(now), 3);
        // 超过 7 天没再失败，降回 C 档给一次重试
        assert_eq!(db.get_source_health().unwrap()[url].tier(now + 8 * 86_400), 2);

        db.record_source_result(url, true, 1200).unwrap();
        let health = db.get_source_health().unwrap()[url];
        assert_eq!((health.ok_count, health.fail_streak, health.avg_ms), (1, 0, 1200));
        assert_eq!(health.tier(now), 2);

        db.record_source_result(url, true, 800).unwrap();
        assert_eq!(db.get_source_health().unwrap()[url].avg_ms, 1080);
    }

    #[test]
    fn save_book_sources_preserves_cache_on_metadata_edits_and_invalidates_on_rule_change() {
        let db = Database::new_in_memory().unwrap();
        let (book, chapters) = book_with_chapters();
        let mut source = BookSource {
            book_source_url: book.origin.clone(),
            book_source_name: "原书源名".into(),
            enabled: true,
            enabled_explore: true,
            rule_toc: Some(crate::types::RuleToc {
                chapter_list: Some(".chapter li".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        db.save_book_source(&source).unwrap();
        db.save_book(&book).unwrap();
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        db.save_chapter_content(&book.book_url, &book.origin, 0, &chapters[0].url, &chapters[0].title, "第一章缓存正文").unwrap();
        db.save_rule_context(&book.origin, &book.book_url, &chapters[0].url, &RuleContext {
            variables: BTreeMap::from([("k".into(), "v".into())]),
            book: None,
        }).unwrap();

        // 仅变更启停、发现开关、分组、排序、权重、名称、备注等非解析元数据，不应清空缓存
        source.enabled = false;
        source.enabled_explore = false;
        source.custom_order = Some(99);
        source.weight = Some(500);
        source.book_source_group = Some("新分组".into());
        source.book_source_name = "改名书源".into();
        source.book_source_comment = Some("仅改备注".into());
        db.save_book_sources(&[source.clone()]).unwrap();

        assert!(db.has_current_chapter_list(&book.book_url, &book.origin).unwrap());
        assert_eq!(
            db.get_current_chapter_content(&book.book_url, &book.origin, 0, &chapters[0].url).unwrap().as_deref(),
            Some("第一章缓存正文")
        );
        assert_eq!(db.get_rule_context(&book.origin, &book.book_url, &chapters[0].url).unwrap().variables["k"], "v");

        // 修改解析规则或请求字段后，必须失效相关目录与正文缓存
        source.rule_toc = Some(crate::types::RuleToc {
            chapter_list: Some(".chapter-v2 li".into()),
            ..Default::default()
        });
        db.save_book_sources(&[source]).unwrap();

        assert!(!db.has_current_chapter_list(&book.book_url, &book.origin).unwrap());
        assert!(db.get_cached_chapter_content(&book.book_url, 0).unwrap().is_none());
        assert!(db.get_rule_context(&book.origin, &book.book_url, &chapters[0].url).unwrap().variables.is_empty());
    }

    #[test]
    fn write_chapter_list_preserves_prefix_cache_on_tail_append() {
        let db = Database::new_in_memory().unwrap();
        let (book, mut chapters) = book_with_chapters();
        db.save_book_source(&BookSource { book_source_url: book.origin.clone(), book_source_name: "测试源".into(), enabled: true, ..Default::default() }).unwrap();
        db.save_book(&book).unwrap();
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        db.save_chapter_content(&book.book_url, &book.origin, 0, &chapters[0].url, &chapters[0].title, "第1章正文").unwrap();
        db.save_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url, &chapters[1].title, "第2章正文").unwrap();
        db.save_rule_context(&book.origin, &book.book_url, &chapters[1].url, &RuleContext {
            variables: BTreeMap::from([("v".into(), "keep".into())]),
            book: None,
        }).unwrap();

        // 尾部追加第3章，前2章内容与上下文应完好保留
        chapters.push(BookChapter {
            url: "https://novel.test/c3".into(),
            title: "第三章 尾追".into(),
            index: 2,
            book_url: book.book_url.clone(),
            ..Default::default()
        });
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        assert_eq!(db.get_current_chapter_content(&book.book_url, &book.origin, 0, &chapters[0].url).unwrap().as_deref(), Some("第1章正文"));
        assert_eq!(db.get_current_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url).unwrap().as_deref(), Some("第2章正文"));
        assert_eq!(db.get_rule_context(&book.origin, &book.book_url, &chapters[1].url).unwrap().variables["v"], "keep");

        // 中途修改第2章地址，仅保留第1章，清理第2章及之后的失效缓存与上下文
        let old_ch2_url = chapters[1].url.clone();
        chapters[1].url = "https://novel.test/c2-v2".into();
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        assert_eq!(db.get_current_chapter_content(&book.book_url, &book.origin, 0, &chapters[0].url).unwrap().as_deref(), Some("第1章正文"));
        assert!(db.get_cached_chapter_content(&book.book_url, 1).unwrap().is_none());
        assert!(db.get_rule_context(&book.origin, &book.book_url, &old_ch2_url).unwrap().variables.is_empty());
    }

    #[test]
    fn write_chapter_list_preserves_later_chapters_when_earlier_title_changes_and_invalidates_replaced_chapter() {
        let db = Database::new_in_memory().unwrap();
        let (book, _) = book_with_chapters();
        db.save_book_source(&BookSource { book_source_url: book.origin.clone(), book_source_name: "测试源".into(), enabled: true, ..Default::default() }).unwrap();
        let make_ch = |index: i32, url: &str, title: &str| BookChapter {
            url: url.into(),
            title: title.into(),
            index,
            book_url: book.book_url.clone(),
            ..Default::default()
        };
        let mut chapters = vec![
            make_ch(0, "https://novel.test/c0", "第1章 原标题"),
            make_ch(1, "https://novel.test/c1", "第2章 未改名"),
            make_ch(2, "https://novel.test/c2", "第3章 不变正文"),
        ];
        db.save_book(&book).unwrap();
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        for ch in &chapters {
            db.save_chapter_content(&book.book_url, &book.origin, ch.index, &ch.url, &ch.title, &format!("正文-{}", ch.index)).unwrap();
            db.save_rule_context(&book.origin, &book.book_url, &ch.url, &RuleContext {
                variables: BTreeMap::from([("ch".into(), ch.index.to_string())]),
                book: None,
            }).unwrap();
        }

        // 前章改名、后章不动：第 1 章标题勘误只清第 1 章，第 2、3 章正文及上下文保留
        chapters[0].title = "第1章 勘误标题".into();
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        assert!(db.get_cached_chapter_content(&book.book_url, 0).unwrap().is_none());
        assert!(db.get_rule_context(&book.origin, &book.book_url, "https://novel.test/c0").unwrap().variables.is_empty());
        assert_eq!(db.get_current_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url).unwrap().as_deref(), Some("正文-1"));
        assert_eq!(db.get_current_chapter_content(&book.book_url, &book.origin, 2, &chapters[2].url).unwrap().as_deref(), Some("正文-2"));
        assert_eq!(db.get_rule_context(&book.origin, &book.book_url, &chapters[2].url).unwrap().variables["ch"], "2");

        // 同索引真正换了章节：第 2 章（index=1）换新 url，只清 index=1，第 3 章（index=2）继续保留
        chapters[1] = make_ch(1, "https://novel.test/c1-replaced", "第2章 新换章节");
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        assert!(db.get_cached_chapter_content(&book.book_url, 1).unwrap().is_none());
        assert!(db.get_rule_context(&book.origin, &book.book_url, "https://novel.test/c1").unwrap().variables.is_empty());
        assert_eq!(db.get_current_chapter_content(&book.book_url, &book.origin, 2, &chapters[2].url).unwrap().as_deref(), Some("正文-2"));
        assert_eq!(db.get_rule_context(&book.origin, &book.book_url, &chapters[2].url).unwrap().variables["ch"], "2");
    }

    #[test]
    fn rule_update_clears_derived_toc_url_while_preserving_variables_and_reimport_checks_fingerprint() {
        let db = Database::new_in_memory().unwrap();
        let (mut book, chapters) = book_with_chapters();
        book.toc_url = Some("https://novel.test/toc-one".into());
        let mut source = BookSource {
            book_source_url: book.origin.clone(),
            book_source_name: "测试源".into(),
            enabled: true,
            rule_book_info: Some(crate::types::RuleBookInfo {
                toc_url: Some("a.toc-one@href".into()),
                ..Default::default()
            }),
            rule_content: Some(crate::types::RuleContent {
                content: Some("#body@text".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        db.save_book_source(&source).unwrap();
        db.save_book(&book).unwrap();
        db.save_book_progress(&book.book_url, 1, Some(&chapters[1].title)).unwrap();
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        db.save_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url, &chapters[1].title, "旧规则正文").unwrap();
        db.save_rule_context(&book.origin, &book.book_url, "", &RuleContext {
            variables: BTreeMap::from([("bookVar".into(), "kept".into())]),
            book: Some(book.clone()),
        }).unwrap();

        // 变更详情规则的 tocUrl 提取表达式，必须清除缓存与派生的书级 tocUrl，保留书籍变量和进度
        source.rule_book_info.as_mut().unwrap().toc_url = Some("a.toc-two@href".into());
        db.save_book_sources(&[source.clone()]).unwrap();
        assert!(!db.has_current_chapter_list(&book.book_url, &book.origin).unwrap());
        assert!(db.get_cached_chapter_content(&book.book_url, 1).unwrap().is_none());
        let ctx = db.get_rule_context(&book.origin, &book.book_url, "").unwrap();
        assert_eq!(ctx.variables["bookVar"], "kept");
        assert_eq!(ctx.book.as_ref().and_then(|b| b.toc_url.as_deref()), None);
        assert_eq!(db.get_book(&book.book_url).unwrap().unwrap().dur_chapter_index, 1);

        // 写入新规则缓存后再删源，并以同 URL、不同正文规则重导：旧规则缓存不得继续命中
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        db.save_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url, &chapters[1].title, "二版缓存").unwrap();
        assert!(db.has_current_chapter_list(&book.book_url, &book.origin).unwrap());

        db.delete_book_source(&book.origin).unwrap();
        source.rule_content.as_mut().unwrap().content = Some("#article-v3@html".into());
        db.save_book_sources(&[source]).unwrap();
        assert!(!db.has_current_chapter_list(&book.book_url, &book.origin).unwrap());
        assert!(db.get_current_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url).unwrap().is_none());
        assert!(db.get_cached_chapter_content(&book.book_url, 1).unwrap().is_none());
        assert_eq!(db.get_book(&book.book_url).unwrap().unwrap().dur_chapter_index, 1);
    }

    #[test]
    fn import_local_txt_strips_duplicate_heading_from_body() {
        let db = Database::new_in_memory().unwrap();
        let book = db.import_local_txt(
            "雾港校对册",
            Some("作者"),
            "第1章 雾港钟声\n清晨薄雾漫过栈桥。\n第2章 暗门之后\n长廊尽头亮着一盏灯。",
        ).unwrap();
        let ch1 = db.get_cached_chapter_content(&book.book_url, 0).unwrap().unwrap();
        let ch2 = db.get_cached_chapter_content(&book.book_url, 1).unwrap().unwrap();
        assert_eq!(ch1, "清晨薄雾漫过栈桥。");
        assert_eq!(ch2, "长廊尽头亮着一盏灯。");
        assert!(!ch1.contains("第1章"));
        assert!(!ch2.contains("第2章"));
    }

    #[test]
    fn upgrade_from_v4_without_rule_hash_preserves_offline_chapters_and_handles_missing_sources() {
        let path = std::env::temp_dir().join(format!(
            "moyu-v4-upgrade-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let db = Database::new(path.clone()).unwrap();
        let (book, chapters) = book_with_chapters();
        let mut source = BookSource {
            book_source_url: book.origin.clone(),
            book_source_name: "v4测试源".into(),
            enabled: true,
            rule_content: Some(crate::types::RuleContent {
                content: Some("#v4-body@text".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        db.save_book_source(&source).unwrap();
        db.save_book(&book).unwrap();
        db.save_book_progress(&book.book_url, 1, Some(&chapters[1].title)).unwrap();
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        db.save_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url, &chapters[1].title, "v4离线第二章").unwrap();

        // 再存一本“升级前已删源”的孤立离线书（无主缓存）
        let orphan_source = BookSource {
            book_source_url: "https://deleted-before-upgrade.test".into(),
            book_source_name: "已删旧源".into(),
            enabled: true,
            rule_content: Some(crate::types::RuleContent {
                content: Some("#old@text".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        db.save_book_source(&orphan_source).unwrap();
        let mut orphan_book = book.clone();
        orphan_book.book_url = "https://deleted-before-upgrade.test/book".into();
        orphan_book.origin = orphan_source.book_source_url.clone();
        let orphan_chapters = vec![BookChapter {
            url: "https://deleted-before-upgrade.test/c1".into(),
            title: "孤立第1章".into(),
            index: 0,
            book_url: orphan_book.book_url.clone(),
            ..Default::default()
        }];
        db.save_book(&orphan_book).unwrap();
        db.save_chapter_list(&orphan_book.book_url, &orphan_book.origin, &orphan_chapters).unwrap();
        db.save_chapter_content(&orphan_book.book_url, &orphan_book.origin, 0, &orphan_chapters[0].url, "孤立第1章", "无主离线副本").unwrap();
        db.delete_book_source(&orphan_source.book_source_url).unwrap();

        // 还原上一版 v4 结构：保留 parser_version = 4 与 source_url，移除新加的两列 rule_hash
        db.conn.lock().unwrap().execute_batch(
            "ALTER TABLE chapter_list_cache DROP COLUMN rule_hash;
             ALTER TABLE chapter_cache DROP COLUMN rule_hash;"
        ).unwrap();
        drop(db);

        // 升级打开后：有归属的书必须直接可离线读，不需网络；同目录追更后仍保留缓存；真实改规则才失效
        let upgraded = Database::new(path.clone()).unwrap();
        assert!(upgraded.has_current_chapter_list(&book.book_url, &book.origin).unwrap(), "有归属 v4 旧库升级后应直接命中目录缓存");
        assert_eq!(
            upgraded.get_current_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url).unwrap().as_deref(),
            Some("v4离线第二章")
        );
        upgraded.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();
        assert_eq!(
            upgraded.get_current_chapter_content(&book.book_url, &book.origin, 1, &chapters[1].url).unwrap().as_deref(),
            Some("v4离线第二章")
        );
        assert_eq!(upgraded.get_book(&book.book_url).unwrap().unwrap().dur_chapter_index, 1);

        // 真实修改正文规则后旧缓存必须失效
        source.rule_content.as_mut().unwrap().content = Some("#v5-body@text".into());
        upgraded.save_book_sources(&[source]).unwrap();
        assert!(!upgraded.has_current_chapter_list(&book.book_url, &book.origin).unwrap());
        assert!(upgraded.get_cached_chapter_content(&book.book_url, 1).unwrap().is_none());

        // 归属不明（已删源）保留离线副本可读，但不能冒充现行规则缓存；重导同 URL 源后被清掉
        assert_eq!(upgraded.get_cached_chapter_content(&orphan_book.book_url, 0).unwrap().as_deref(), Some("无主离线副本"));
        assert!(!upgraded.has_current_chapter_list(&orphan_book.book_url, &orphan_book.origin).unwrap());
        assert!(upgraded.get_current_chapter_content(&orphan_book.book_url, &orphan_book.origin, 0, &orphan_chapters[0].url).unwrap().is_none());

        upgraded.save_book_sources(&[orphan_source]).unwrap();
        assert!(upgraded.get_cached_chapter_content(&orphan_book.book_url, 0).unwrap().is_none());

        drop(upgraded);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn save_core_result_accepts_metadata_edits_and_rejects_rule_edits() {
        let db = Database::new_in_memory().unwrap();
        let (book, chapters) = book_with_chapters();
        let mut in_flight_source = BookSource {
            book_source_url: book.origin.clone(),
            book_source_name: "原子源".into(),
            book_source_group: Some("旧分组".into()),
            enabled: true,
            rule_content: Some(crate::types::RuleContent {
                content: Some("#body@text".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        db.save_book_source(&in_flight_source).unwrap();
        db.save_chapter_list(&book.book_url, &book.origin, &chapters).unwrap();

        // 请求期间只修改书源分组（非解析字段）：提交应成功且保留新分组
        let mut group_edited = in_flight_source.clone();
        group_edited.book_source_group = Some("新分组".into());
        db.save_book_source(&group_edited).unwrap();
        db.save_core_result(
            &in_flight_source,
            &[(book.book_url.clone(), chapters[0].url.clone(), RuleContext {
                variables: BTreeMap::from([("ok".into(), "1".into())]),
                book: None,
            })],
            None,
            Some((&chapters[0], "分组变更期间合法正文")),
        ).unwrap();
        assert_eq!(db.get_book_source(&book.origin).unwrap().unwrap().book_source_group.as_deref(), Some("新分组"));
        assert_eq!(db.get_current_chapter_content(&book.book_url, &book.origin, 0, &chapters[0].url).unwrap().as_deref(), Some("分组变更期间合法正文"));

        // 请求期间修改正文解析规则：旧请求回写必须整笔拒绝，不得污染缓存与上下文
        in_flight_source.rule_content.as_mut().unwrap().content = Some("#new@text".into());
        db.save_book_sources(&[in_flight_source.clone()]).unwrap();
        in_flight_source.rule_content.as_mut().unwrap().content = Some("#body@text".into());
        assert!(db.save_core_result(
            &in_flight_source,
            &[(book.book_url.clone(), chapters[1].url.clone(), RuleContext {
                variables: BTreeMap::from([("stale".into(), "bad".into())]),
                book: None,
            })],
            None,
            Some((&chapters[1], "过期规则正文")),
        ).is_err());
        assert!(db.get_cached_chapter_content(&book.book_url, 1).unwrap().is_none());
        assert!(db.get_rule_context(&book.origin, &book.book_url, &chapters[1].url).unwrap().variables.is_empty());
    }
}
