// Real-network source compatibility probe. Uses an isolated database and never edits the source JSON.
use moyu_reader_lib::{
    db::Database,
    legado::{crawler::Crawler, transport::Legado},
    network::NetworkClient,
    types::BookSource,
};
use serde_json::{json, Value};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::PathBuf,
    time::{Duration, Instant},
};

fn log_line(out: &mut BufWriter<File>, value: Value) {
    writeln!(out, "{value}").unwrap();
    out.flush().unwrap();
}

fn short_error(error: &str) -> String {
    error.chars().take(4000).collect()
}

fn transient(error: &str) -> bool {
    error.contains("HTTP 请求失败") || error.contains("error sending request") || error.contains("超时")
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 7 {
        return Err("用法: legado_sources_probe <java.exe> <classpath> <isolated.db> <bookSource.json> <keyword> <out.jsonl> [content-limit|all]".into());
    }
    let keyword = &args[5];
    let content_limit = match args.get(7).map(String::as_str) {
        None | Some("0") => 0,
        Some("all") => usize::MAX,
        Some(value) => value.parse::<usize>().map_err(|_| "content-limit 必须是数字或 all")?,
    };

    let db = Database::new(PathBuf::from(&args[3])).map_err(|e| e.to_string())?;
    let raw: Vec<Value> = serde_json::from_slice(&std::fs::read(&args[4]).map_err(|e| e.to_string())?)
        .map_err(|e| format!("书源文件不是JSON数组: {e}"))?;
    let mut sources = Vec::new();
    let mut invalid = Vec::new();
    for (index, value) in raw.into_iter().enumerate() {
        match serde_json::from_value::<BookSource>(value) {
            Ok(mut source) => {
                // The probe intentionally exercises every usable source, not the user's toggles.
                source.enabled = true;
                source.enabled_explore = true;
                sources.push(source);
            }
            Err(error) => invalid.push(json!({"index": index, "error": error.to_string()})),
        }
    }
    db.save_book_sources(&sources).map_err(|e| e.to_string())?;
    let sources = db.get_enabled_book_sources().map_err(|e| e.to_string())?;
    println!("sources={} invalid={}", sources.len(), invalid.len());

    let out = File::create(&args[6]).map_err(|e| e.to_string())?;
    let mut out = BufWriter::new(out);
    for item in &invalid {
        log_line(&mut out, json!({"phase": "import", "error": item["error"], "index": item["index"]}));
    }

    let crawler = Crawler::new(db.clone(), NetworkClient::new().map_err(|e| e.to_string())?, Legado::new(&args[1], args[2].clone()))?;

    let mut hits = Vec::new();
    for (position, source) in sources.iter().enumerate() {
        let started = Instant::now();
        let mut attempts = 1;
        let mut result = crawler.search_single_source(source, keyword).await;
        if result.as_ref().is_err_and(|error| transient(error)) && started.elapsed().as_secs() < 8 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            result = crawler.search_single_source(source, keyword).await;
            attempts = 2;
        }
        let elapsed = started.elapsed().as_millis() as u64;
        let (count, names, matched) = match &result {
            Ok(books) => {
                let matched = books.iter().position(|book| book.name.trim() == keyword.trim())
                    .or_else(|| books.iter().position(|book| book.name.contains(keyword.trim())));
                if let Some(index) = matched {
                    hits.push((source.clone(), books[index].clone()));
                }
                (books.len(), books.iter().take(6).map(|book| book.name.clone()).collect::<Vec<_>>(), matched.map(|index| books[index].book_url.clone()))
            }
            Err(_) => (0, Vec::new(), None),
        };
        log_line(&mut out, json!({
            "phase": "search", "position": position, "source": source.book_source_name,
            "url": source.book_source_url, "ms": elapsed, "attempts": attempts, "count": count,
            "names": names, "matchedUrl": matched, "error": result.err().map(|e| short_error(&e)),
        }));
        println!("[{}/{}] {} {} {}ms", position + 1, sources.len(), source.book_source_name, count, elapsed);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    println!("hits={} of {}", hits.len(), sources.len());
    for (position, (source, book)) in hits.iter().take(content_limit).enumerate() {
        let started = Instant::now();
        let mut toc_attempts = 1;
        let mut toc = crawler.get_chapter_list(&book.book_url, Some(&source.book_source_url)).await;
        if toc.as_ref().is_err_and(|error| transient(error)) {
            tokio::time::sleep(Duration::from_millis(500)).await;
            toc = crawler.get_chapter_list(&book.book_url, Some(&source.book_source_url)).await;
            toc_attempts = 2;
        }
        let toc_ms = started.elapsed().as_millis() as u64;
        let chapter_count = toc.as_ref().map(|list| list.len()).unwrap_or(0);
        log_line(&mut out, json!({
            "phase": "toc", "position": position, "source": source.book_source_name,
            "book": book.name, "url": book.book_url, "ms": toc_ms, "attempts": toc_attempts,
            "chapters": chapter_count, "error": toc.as_ref().err().map(|e| short_error(e)),
        }));
        let Ok(list) = toc else { continue };
        if list.is_empty() { continue }
        let indices = if list.len() > 3 { vec![0, 3] } else { vec![0] };
        for index in indices {
            let chapter = &list[index];
            let started = Instant::now();
            let mut attempts = 1;
            let mut content = crawler.get_chapter_content(&book.book_url, &chapter.url, chapter.index, Some(&source.book_source_url)).await;
            if content.as_ref().is_err_and(|error| transient(error)) {
                tokio::time::sleep(Duration::from_millis(500)).await;
                content = crawler.get_chapter_content(&book.book_url, &chapter.url, chapter.index, Some(&source.book_source_url)).await;
                attempts = 2;
            }
            let content_ms = started.elapsed().as_millis() as u64;
            let (chars, preview) = match &content {
                Ok(text) => (text.chars().count(), text.chars().take(80).collect::<String>()),
                Err(_) => (0, String::new()),
            };
            log_line(&mut out, json!({
                "phase": "content", "position": position, "source": source.book_source_name,
                "book": book.name, "chapterIndex": chapter.index, "chapter": chapter.title,
                "ms": content_ms, "attempts": attempts, "chars": chars, "preview": preview,
                "error": content.err().map(|e| short_error(&e)),
            }));
            println!("content [{}/{}] {} 第{}章 {} chars", position + 1, hits.len().min(content_limit), source.book_source_name, index + 1, chars);
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    crawler.shutdown().await?;
    println!("DONE");
    Ok(())
}
