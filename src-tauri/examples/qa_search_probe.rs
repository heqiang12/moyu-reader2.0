use moyu_reader_lib::{crawler::Crawler, db::Database, network::NetworkClient, types::{BookSource, SearchBook}};
use serde_json::{json, Value};

// 临时诊断：只读指定书源文件，使用生产爬虫与内存库；完成本次定位后删除。
#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(args.len() >= 3, "需要书源JSON、关键词和明确的书源URL或--all");
    let sources: Vec<BookSource> = serde_json::from_str(
        &std::fs::read_to_string(&args[0]).expect("读取书源文件失败"),
    ).expect("解析书源文件失败");
    let all = args[2..].iter().any(|arg| arg == "--all");
    let selected: Vec<_> = sources.into_iter().enumerate()
        .filter(|(_, source)| all || args[2..].contains(&source.book_source_url)).collect();
    assert!(if all { selected.len() == 232 } else { !selected.is_empty() && selected.len() <= 8 },
        "--all仅探测原始232源；否则只诊断明确选定的最多8源");
    let mut tasks = tokio::task::JoinSet::new();
    for (index, source) in selected {
        while tasks.len() >= 4 { println!("{}", tasks.join_next().await.unwrap().unwrap()); }
        let args = args.clone();
        tasks.spawn(async move { probe(index, source, args, all).await });
    }
    while let Some(result) = tasks.join_next().await { println!("{}", result.unwrap()); }
}

fn exact_three_body(book: &SearchBook) -> bool {
    book.name.trim().trim_matches(['《', '》']) == "三体"
        && book.author.trim().trim_start_matches("作者").trim_start_matches(['：', ':', ' '])
            .trim_end_matches('著').trim() == "刘慈欣"
}

fn failure(error: String) -> Value {
    let category = if error.contains("尚未支持") || error.contains("仅支持") { "unsupported" }
        else if error.contains("仅允许") || error.contains("只允许") || error.contains("安全大小限制") || error.contains("安全限制") { "safety_limit" }
        else if error.contains("反爬") || error.contains("防护质询") { "blocked" }
        else if error.contains("超时") || error.contains("时间限制") || error.contains("timed out") { "timeout" }
        else if error.contains("HTTP 状态") { "http_status" }
        else if error.contains("HTTP 请求失败") { "network" }
        else if error.contains("JavaScript") { "script" }
        else if error.contains("规则") || error.contains("结果为空") { "parse" }
        else { "other" };
    json!({"status":"failed", "category":category, "error":error})
}

async fn probe(index: usize, source: BookSource, args: Vec<String>, all: bool) -> Value {
    let started = std::time::Instant::now();
    let db = Database::new_in_memory().unwrap();
    let client = NetworkClient::new().unwrap();
    let crawler = Crawler::new(client.clone(), db.clone());
        db.save_book_source(&source).unwrap();
        let result = tokio::time::timeout(std::time::Duration::from_secs(35),
            crawler.search_single_source(&source, &args[1])).await;
        let mut value = match result {
            Ok(Ok(books)) => {
                let mut reading = serde_json::Value::Null;
                if args.iter().any(|arg| arg == "--read") {
                    let target = books.iter().find(|book| if args[1] == "三体" { exact_three_body(book) } else { book.name.trim() == args[1] })
                        .or_else(|| if all || args.iter().any(|arg| arg == "--compat-sample") { books.first() } else { None });
                    if let Some(book) = target {
                        reading = match tokio::time::timeout(std::time::Duration::from_secs(125),
                            crawler.get_chapter_list(&book.book_url, Some(&source.book_source_url))).await {
                            Ok(Ok(chapters)) => {
                                let evidence = args.windows(2).find(|pair| pair[0] == "--save-reading").map(|pair| std::path::PathBuf::from(&pair[1]));
                                if let Some(directory) = &evidence {
                                    std::fs::create_dir_all(directory).unwrap();
                                    std::fs::write(directory.join(format!("source-{index}-catalogue.json")), serde_json::to_string_pretty(&chapters).unwrap()).unwrap();
                                }
                                let mut bodies = Vec::new();
                                for chapter in chapters.iter().take(if all { 1 } else { 2 }) {
                                    let body = tokio::time::timeout(std::time::Duration::from_secs(125),
                                        crawler.get_chapter_content(&book.book_url, &chapter.url, chapter.index, Some(&source.book_source_url))).await;
                                    bodies.push(match body {
                                        Ok(Ok(content)) => {
                                            if let Some(directory) = &evidence { std::fs::write(directory.join(format!("source-{index}-chapter-{}.txt", chapter.index)), &content).unwrap(); }
                                            serde_json::json!({"status":"ok", "title": chapter.title, "url": chapter.url, "chars": content.chars().count(), "sample": content.chars().take(120).collect::<String>()})
                                        },
                                        Ok(Err(error)) => { let mut value = failure(error); value["title"] = json!(chapter.title); value["url"] = json!(chapter.url); value },
                                        Err(_) => failure("正文探测125秒超时".into()),
                                    });
                                }
                                serde_json::json!({"status":"ok", "count": chapters.len(), "chapters": chapters.iter().take(5).map(|c| serde_json::json!({"title": c.title, "url": c.url})).collect::<Vec<_>>(), "bodies": bodies})
                            },
                            Ok(Err(error)) => {
                                let mut context = serde_json::Value::Null;
                                if args.iter().any(|arg| arg == "--inspect-toc") {
                                    if let Ok(info) = client.get_html(&book.book_url, None).await {
                                        let rule = source.get_rule_book_info().and_then(|r| r.toc_url.as_deref()).unwrap_or("");
                                        let target = moyu_reader_lib::engine::RuleEngine::extract_single(&info, rule, Some(&book.book_url)).unwrap_or(book.book_url.clone());
                                        if let Ok(html) = client.get_html(&target, None).await {
                                            context = serde_json::json!({"url": target,
                                                "title": moyu_reader_lib::engine::RuleEngine::extract_single(&html, "title@text", None),
                                                "callback": regex::Regex::new(r#"var callback='([^']+)"#).unwrap().is_match(&html),
                                                "loadMore": regex::Regex::new(r#""load_more\('([^']+)"#).unwrap().is_match(&html),
                                                "scripts": moyu_reader_lib::engine::RuleEngine::extract_list(&html, "script@html", None).join("\n").chars().take(3000).collect::<String>(),
                                                "staticChapters": moyu_reader_lib::engine::RuleEngine::extract_elements(&html, ".list3 li a").len()});
                                        }
                                    }
                                }
                                let mut value = failure(error); value["context"] = context; value
                            },
                            Err(_) => failure("目录探测125秒超时".into()),
                        };
                        reading["book"] = json!({"name":book.name,"author":book.author,"url":book.book_url,"exactThreeBody":exact_three_body(book)});
                    }
                }
                serde_json::json!({"status":if books.is_empty() { "zero_results" } else { "ok" },
                    "count": books.len(), "books": books.iter().take(15).map(|b| serde_json::json!({"name": b.name, "author": b.author, "url": b.book_url})).collect::<Vec<_>>(), "reading": reading})
            },
            Ok(Err(error)) => failure(error),
            Err(_) => failure("搜索探测35秒超时".into()),
        };
        value["source"] = json!(source.book_source_name);
        value["origin"] = json!(source.book_source_url);
        value["inputIndex"] = json!(index);
        value["keyword"] = json!(args[1]);
        value["elapsedMs"] = json!(started.elapsed().as_millis());
        value
}

#[test]
fn exact_book_and_failure_labels_do_not_claim_fanfiction_or_network_success() {
    let book = |name: &str, author: &str| SearchBook { name:name.into(), author:author.into(), ..Default::default() };
    assert!(exact_three_body(&book("《三体》", "作者：刘慈欣著")));
    assert!(!exact_three_body(&book("三体", "同人作者")));
    assert!(!exact_three_body(&book("三体唐诗", "刘慈欣")));
    assert_eq!(failure("HTTP 状态异常 (500)".into())["category"], "http_status");
    assert_eq!(failure("书源需要尚未支持的XPath规则".into())["category"], "unsupported");
}
