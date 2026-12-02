use moyu_reader_lib::{db::Database, legado::{host::Host, transport::Legado}, network::NetworkClient};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use std::sync::{Arc, Mutex};

async fn business(engine: &mut Legado, host: &Host, origin: &str, fault: &Mutex<String>, trace: &Mutex<Vec<String>>) -> Result<Value, String> {
    let source = json!({
        "bookSourceUrl":origin,"bookSourceName":"回环书源",
        "searchUrl":"/search?k={{key}}&page={{page}}",
        "ruleSearch": {
            "bookList":"@put:{\"seed\":\"@js:'seed='\"}@css:.book",
            "name":"@js:java.put('bookToken',java.get('seed')); java.getString('a@text');",
            "author":".author@text", "bookUrl":"a@href"
        },
        "ruleBookInfo": {
            "init":"@put:{\"detailToken\":\"@get:{bookToken}\"}",
            "name":"h1@text","author":".author@text","tocUrl":"a.toc@href"
        },
        "ruleToc": {
            "chapterList":".chapter",
            "chapterName":"@put:{\"chapterToken\":\"@js:java.get('detailToken')+':'+java.getString('a@text');\"}a@text",
            "chapterUrl":"a@href",
            "nextTocUrl":"@js:book.putVariable('tocPages',java.get('tocPages')+'x'); java.getStringList('a.next@href');"
        },
        "ruleContent": {
            "content":"@js:if(String(java.get('chapterToken'))!=='seed=:第一章') throw Error('章节变量丢失: '+java.get('chapterToken')); chapter.putVariable('readPages',java.get('readPages')+'x'); java.getString('#content@html');",
            "nextContentUrl":"a.next@href",
            "replaceRegex":"@js:result+'尾标'+java.get('readPages');"
        }
    });
    let invoke = |op: &str, source: &Value, book: &Value, chapter: &Value| json!({
        "op":op,"source":source,"book":book,"chapter":chapter,"input":"/explore",
        "key":"三体","page":2,"nextChapterUrl":format!("{origin}/chapter2")
    });
    let search = engine.request_with_host(invoke("search", &source, &Value::Null, &Value::Null), |r| host.call(origin, r)).await?;
    assert_eq!(search["result"].as_array().unwrap().len(), 1);
    let item = &search["result"][0];
    assert_eq!(item["name"], "三体");
    assert_eq!(item["author"], "刘慈欣");
    assert_eq!(item["bookUrl"], format!("{origin}/book"));
    assert_eq!(serde_json::from_str::<Value>(item["variable"].as_str().unwrap()).unwrap(), json!({"seed":"seed=","bookToken":"seed="}));
    let mut alias = source.clone();
    for (from, to) in [("ruleSearch","searchRule"),("ruleBookInfo","bookInfoRule"),("ruleToc","tocRule"),("ruleContent","contentRule")] {
        let value = alias.as_object_mut().unwrap().remove(from).unwrap();
        alias[to] = value;
    }
    let explore = engine.request_with_host(invoke("explore", &alias, &Value::Null, &Value::Null), |r| host.call(origin, r)).await?;
    assert_eq!(explore["result"], search["result"]);
    let mut explicit_explore = source.clone();
    explicit_explore["bookUrlPattern"] = json!(format!("{origin}/.*"));
    explicit_explore["ruleExplore"] = source["ruleSearch"].clone();
    let explore = engine.request_with_host(invoke("explore", &explicit_explore, &Value::Null, &Value::Null), |r| host.call(origin, r)).await?;
    assert_eq!(explore["result"], search["result"], "显式发现列表不能被宽泛详情URL模式覆盖");
    let info = engine.request_with_host(invoke("info", &source, item, &Value::Null), |r| host.call(origin, r)).await?;
    let book = &info["book"];
    assert_eq!(book["tocUrl"], format!("{origin}/toc"));
    assert_eq!(serde_json::from_str::<Value>(book["variable"].as_str().unwrap()).unwrap()["detailToken"], "seed=");
    let toc = engine.request_with_host(invoke("toc", &source, book, &Value::Null), |r| host.call(origin, r)).await?;
    let expected: Vec<Value> = ["第一章", "第二章", "第三章"].iter().enumerate().map(|(index,title)| json!({
        "index":index,"title":title,"url":format!("chapter{}",index+1),"bookUrl":format!("{origin}/book"),
        "baseUrl":format!("{origin}/toc{}",if index == 0 { "".into() } else { (index+1).to_string() }),
        "isVolume":false,"tag":"","variable":json!({"chapterToken":format!("seed=:{title}")})
    })).collect();
    let normalized: Vec<_> = toc["result"].as_array().unwrap().iter().map(|c| {
        let mut c = c.clone();
        c["variable"] = serde_json::from_str(c["variable"].as_str().unwrap()).unwrap();
        c
    }).collect();
    assert_eq!(json!(normalized), json!(expected));
    assert_eq!(serde_json::from_str::<Value>(toc["book"]["variable"].as_str().unwrap()).unwrap()["tocPages"], "xxx");
    let chapter = &toc["result"][0];
    // Restart the JVM with serialized state, not an in-process retained object.
    engine.shutdown().await?;
    let content = engine.request_with_host(invoke("content", &alias, &toc["book"], chapter), |r| host.call(origin, r)).await?;
    assert_eq!(content["result"], "　　甲页\n　　乙页\n　　丙页尾标xxx");
    assert_eq!(serde_json::from_str::<Value>(content["chapter"]["variable"].as_str().unwrap()).unwrap()["readPages"], "xxx");
    let seen = trace.lock().unwrap().clone();
    assert_eq!(seen.iter().filter(|url| url.as_str() == "/part2").count(), 1);
    assert!(!seen.iter().any(|url| url == "/chapter2"), "分页不能取下一章");
    for (op, path, empty) in [("toc","/toc2",false),("toc","/toc2",true),("content","/part2",false),("content","/part2",true)] {
        *fault.lock().unwrap() = format!("{path}:{}", if empty { "empty" } else { "http" });
        let request = invoke(op,&source,book,chapter);
        assert!(engine.request_with_host(request.clone(), |r| host.call(origin, r)).await.is_err(), "不能返回部分分页: {op} {path}");
        *fault.lock().unwrap() = String::new();
        assert!(engine.request_with_host(request, |r| host.call(origin, r)).await.is_ok(), "失败后应能重试");
    }
    let mut reversed = source.clone();
    reversed["ruleToc"]["chapterList"] = json!("-.chapter");
    let reverse = engine.request_with_host(invoke("toc",&reversed,book,chapter), |r| host.call(origin, r)).await?;
    assert_eq!(reverse["result"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect::<Vec<_>>(), ["第三章","第二章","第一章"]);
    let mut endless = chapter.clone();
    endless["url"] = json!("/forever/1");
    let error = engine.request_with_host(invoke("content", &source, book, &endless), |r| host.call(origin, r)).await.unwrap_err();
    assert!(error.contains("32页"), "分页预算错误: {error}");
    assert!(engine.request_with_host(invoke("content", &source, book, chapter), |r| host.call(origin, r)).await.is_ok());
    for (op, group) in [("search","ruleSearch"),("info","ruleBookInfo")] {
        let mut broken = source.clone();
        broken[group]["intro"] = json!("@js:throw Error('可选字段错误不能吞掉');");
        let error = engine.request_with_host(invoke(op, &broken, book, chapter), |r| host.call(origin, r)).await.unwrap_err();
        assert!(error.contains("可选字段错误不能吞掉"));
        assert!(engine.request_with_host(invoke(op, &source, book, chapter), |r| host.call(origin, r)).await.is_ok());
    }
    println!("PASS source-built search/explore/info/toc/content: full outputs, aliases, variable priority/restart, sequential multipage, next-chapter stop, reverse, empty/HTTP failures and recovery, page budget");
    Ok(source)
}

async fn persistence(
    source: Value,
    java: &str,
    cp: &str,
    fault: &Mutex<String>,
    trace: &Mutex<Vec<String>>,
    timed_trace: &Mutex<Vec<(String, std::time::Instant)>>,
) -> Result<(), String> {
    use moyu_reader_lib::{legado::crawler::Crawler, types::BookSource};
    let mut source: BookSource = serde_json::from_value(source).map_err(|e| e.to_string())?;
    let db = Database::new_in_memory().map_err(|e| e.to_string())?;
    db.save_book_source(&source).map_err(|e| e.to_string())?;
    let make = || Crawler::new(db.clone(), NetworkClient::new().unwrap(), Legado::new(java, cp.to_string()));
    let core = make()?;
    for raw in [
        "科幻::/explore&&历史::/explore?page={{page}}",
        "分组标题\n科幻::/explore\n历史::/explore?page={{page}}\nnull",
        "[{\"title\":\"科幻\",\"url\":\"/explore\"},{\"title\":\"历史\",\"url\":\"/explore?page={{page}}\"}]",
        "[{'title':'分组','url':null},{'title':'科幻','url':'/explore'},{'title':'历史','url':'/explore?page={{page}}'}]",
        "@js:[{title:'科幻',url:'/explore'},{title:'历史',url:'/explore?page={{page}}'}];",
        "[{\"title\":\"分类\",\"url\":\"\",\"style\":{\"layout_flexGrow\":1}},{\"title\":\"科幻\",\"url\":\"/explore\",\"style\":{\"layout_flexBasisPercent\":0.4}},{\"title\":\"历史\",\"url\":\"/explore?page={{page}}\"}]",
        "@js:[{title:'分类',url:'',style:{layout_flexGrow:1}},{title:'科幻',url:'/explore',style:{layout_flexGrow:1}},{title:'历史',url:'/explore?page={{page}}'}];",
    ] {
        source.explore_url = Some(raw.into());
        db.save_book_source(&source).map_err(|e| e.to_string())?;
        let kinds = core.get_source_explore_kinds(&source.book_source_url).await?;
        assert_eq!(kinds.len(), 2);
        assert_eq!(kinds[1].url, "/explore?page={{page}}", "发现URL模板不能提前展开");
    }
    for raw in ["[{\"title\":{},\"url\":\"/explore\"}]", "[{\"title\":\"科幻\",\"url\":{}}]"] {
        source.explore_url = Some(raw.into());
        db.save_book_source(&source).map_err(|e| e.to_string())?;
        assert!(core.get_source_explore_kinds(&source.book_source_url).await.is_err(), "分类title/url对象不能被转为假URL");
    }
    source.extra.insert("jsLib".into(), json!("function categories() { return JSON.parse(java.ajax('/slow-kinds')); }"));
    source.explore_url = Some("@js:var kinds = categories(); for (var i = 0; i < 10000; i++) {} JSON.stringify(kinds);".into());
    db.save_book_source(&source).map_err(|e| e.to_string())?;
    let kinds = core.get_source_explore_kinds(&source.book_source_url).await?;
    assert_eq!(kinds.len(), 1);
    assert_eq!(kinds[0].title, "科幻");
    assert_eq!(kinds[0].url, "/explore");

    source.extra.remove("jsLib");
    source.explore_url = Some("科幻::/explore".into());
    source.extra.insert("concurrentRate".into(), json!("1"));
    db.save_book_source(&source).map_err(|e| e.to_string())?;
    let mut broken = source.clone();
    broken.header = Some("not-json".into());
    assert!(core.search_single_source(&broken, "三体").await.is_err(), "无效header不能忽略");
    let books = core.search_single_source(&source, "三体").await?;
    let book = db.save_book(&books[0]).map_err(|e| e.to_string())?;
    let url = &book.book_url;
    db.save_book_progress(url, 2, Some("第三章")).map_err(|e| e.to_string())?;
    let list = core.get_chapter_list(url, None).await?;
    assert_eq!(list.len(), 3);
    assert!(list[0].url.ends_with("/chapter1"));
    core.shutdown().await?;
    let core = make()?;
    let count = trace.lock().unwrap().len();
    assert_eq!(core.get_chapter_list(url, None).await?.len(), 3);
    assert_eq!(trace.lock().unwrap().len(), count, "重启目录应命中SQLite");
    *fault.lock().unwrap() = "/part2:http".into();
    assert!(core.get_chapter_content(url, &list[0].url, 0, None).await.is_err());
    assert_eq!(db.get_cached_chapter_content(url, 0).unwrap(), None, "失败不得缓存半章");
    *fault.lock().unwrap() = String::new();
    let content = core.get_chapter_content(url, &list[0].url, 0, None).await?;
    assert_eq!(content, "　　甲页\n　　乙页\n　　丙页尾标xxx");
    core.shutdown().await?;
    let core = make()?;
    let count = trace.lock().unwrap().len();
    assert_eq!(core.get_chapter_content(url, &list[0].url, 0, None).await?, content);
    assert_eq!(trace.lock().unwrap().len(), count, "重启正文应命中SQLite");
    assert!(core.get_chapter_content(url, &list[1].url, 0, None).await.is_err(), "错误章节不能命中已有缓存");
    source.book_source_comment = Some("仅修改注释元数据".into());
    source.enabled = false;
    db.save_book_source(&source).map_err(|e| e.to_string())?;
    assert!(db.get_cached_chapter_list(url).unwrap().is_some(), "非解析元数据变更不应清缓存");
    assert_eq!(db.get_cached_chapter_content(url, 0).unwrap().as_deref(), Some(content.as_str()));

    source.enabled = true;
    source.header = Some(r#"{"X-Probe-Rev":"2"}"#.into());
    source.rule_toc.as_mut().unwrap().extra.insert("isVolume".into(), json!("a@data-vol"));
    db.save_book_source(&source).map_err(|e| e.to_string())?;
    assert!(db.get_cached_chapter_list(url).unwrap().is_none());
    assert_eq!(db.get_cached_chapter_content(url, 0).unwrap(), None);
    assert_eq!(db.get_book(url).unwrap().unwrap().dur_chapter_index, 2, "规则更新不能改阅读进度");
    assert!(core.get_chapter_list(url, None).await.is_ok(), "更新后重新解析仍正常");
    assert_eq!(core.get_chapter_content(url, &list[0].url, 0, None).await?, content, "书籍变量仍可在规则更新后续读");

    // 追更遇到全卷名目录时拒绝覆盖，断网下原目录与正文仍可读
    *fault.lock().unwrap() = "/toc:volumes".into();
    assert!(core.refresh_chapter_list(url, None).await.is_err(), "全卷名目录不得替换已有可读目录");
    assert_eq!(db.get_cached_chapter_list(url).unwrap().unwrap().len(), 3, "被拒刷新必须保留原目录");
    *fault.lock().unwrap() = "/chapter1:http".into();
    assert_eq!(core.get_chapter_content(url, &list[0].url, 0, None).await?, content, "全卷名刷新被拒且断网后仍可读出离线缓存正文");
    *fault.lock().unwrap() = String::new();

    // R1 文件库升级实测：真实生成缓存并还原 v4（无 rule_hash）后，断网可读、同目录刷新保留缓存、改规则后失效
    let upgrade_path = std::env::temp_dir().join(format!(
        "moyu-probe-v4-upgrade-{}-{}.db",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    ));
    let v4_origin = source.book_source_url.clone();
    let mut v4_source: BookSource = serde_json::from_value(json!({
        "bookSourceUrl": format!("{v4_origin}/v4-src"),
        "bookSourceName": "v4升级实测源",
        "enabled": true,
        "ruleBookInfo": { "name": "h1@text", "author": ".author@text", "tocUrl": "a.toc@href" },
        "ruleToc": { "chapterList": ".chapter", "chapterName": "a@text", "chapterUrl": "a@href" },
        "ruleContent": { "content": "#content@text" }
    })).map_err(|e| e.to_string())?;
    let v4_book_url = format!("{v4_origin}/rate-book");
    let v4_db = Database::new(upgrade_path.clone()).map_err(|e| e.to_string())?;
    v4_db.save_book_source(&v4_source).map_err(|e| e.to_string())?;
    v4_db.save_book(&moyu_reader_lib::types::SearchBook {
        book_url: v4_book_url.clone(),
        name: "v4升级测试书".into(),
        author: "作者".into(),
        origin: v4_source.book_source_url.clone(),
        origin_name: Some("v4升级实测源".into()),
        ..Default::default()
    }).map_err(|e| e.to_string())?;
    let v4_core = Crawler::new(v4_db.clone(), NetworkClient::new().unwrap(), Legado::new(java, cp.to_string()))?;
    let v4_chapters = v4_core.get_chapter_list(&v4_book_url, Some(&v4_source.book_source_url)).await?;
    assert_eq!(v4_chapters.len(), 2);
    assert_eq!(
        v4_core.get_chapter_content(&v4_book_url, &v4_chapters[1].url, 1, Some(&v4_source.book_source_url)).await?,
        "第二章并发限速正文"
    );
    v4_db.save_book_progress(&v4_book_url, 1, Some(&v4_chapters[1].title)).map_err(|e| e.to_string())?;
    v4_core.shutdown().await?;
    drop(v4_db);
    let raw_conn = rusqlite::Connection::open(&upgrade_path).map_err(|e| e.to_string())?;
    raw_conn.execute_batch("ALTER TABLE chapter_list_cache DROP COLUMN rule_hash; ALTER TABLE chapter_cache DROP COLUMN rule_hash;").map_err(|e| e.to_string())?;
    drop(raw_conn);

    let upgraded_db = Database::new(upgrade_path.clone()).map_err(|e| e.to_string())?;
    let upgraded_core = Crawler::new(upgraded_db.clone(), NetworkClient::new().unwrap(), Legado::new(java, cp.to_string()))?;
    *fault.lock().unwrap() = "/rate-ch2:http".into();
    let offline_before = trace.lock().unwrap().len();
    assert_eq!(upgraded_core.get_chapter_list(&v4_book_url, Some(&v4_source.book_source_url)).await?.len(), 2);
    assert_eq!(
        upgraded_core.get_chapter_content(&v4_book_url, &v4_chapters[1].url, 1, Some(&v4_source.book_source_url)).await?,
        "第二章并发限速正文"
    );
    assert_eq!(trace.lock().unwrap().len(), offline_before, "v4 升级后断网应零请求直接命中目录与第二章正文");

    *fault.lock().unwrap() = String::new();
    assert_eq!(upgraded_core.refresh_chapter_list(&v4_book_url, Some(&v4_source.book_source_url)).await?.len(), 2);
    *fault.lock().unwrap() = "/rate-ch2:http".into();
    let after_refresh_before = trace.lock().unwrap().len();
    assert_eq!(
        upgraded_core.get_chapter_content(&v4_book_url, &v4_chapters[1].url, 1, Some(&v4_source.book_source_url)).await?,
        "第二章并发限速正文"
    );
    assert_eq!(trace.lock().unwrap().len(), after_refresh_before, "同目录追更后断网仍应直接命中第二章正文缓存");
    *fault.lock().unwrap() = String::new();
    assert_eq!(upgraded_db.get_book(&v4_book_url).unwrap().unwrap().dur_chapter_index, 1);

    v4_source.rule_content.as_mut().unwrap().content = Some("#changed@text".into());
    upgraded_db.save_book_sources(&[v4_source]).map_err(|e| e.to_string())?;
    assert!(upgraded_db.get_cached_chapter_content(&v4_book_url, 1).unwrap().is_none(), "改规则后缓存应失效");

    upgraded_core.shutdown().await?;
    drop(upgraded_db);
    let _ = std::fs::remove_file(&upgrade_path);

    // R2 实测：declared concurrentRate=1000ms 时冷缓存一次取得详情+目录并读到第二章，且不重复请求详情
    let rate_db = Database::new_in_memory().map_err(|e| e.to_string())?;
    let rate_origin = source.book_source_url.clone();
    let mut rate_source: BookSource = serde_json::from_value(json!({
        "bookSourceUrl": format!("{rate_origin}/rate-src"),
        "bookSourceName": "限速测试源",
        "enabled": true,
        "concurrentRate": "1000",
        "ruleBookInfo": { "name": "h1@text", "author": ".author@text", "tocUrl": "a.toc@href" },
        "ruleToc": { "chapterList": ".chapter", "chapterName": "a@text", "chapterUrl": "a@href" },
        "ruleContent": { "content": "#content@text" }
    })).map_err(|e| e.to_string())?;
    rate_source.book_source_group = Some("初始分组".into());
    rate_db.save_book_source(&rate_source).map_err(|e| e.to_string())?;
    let rate_book_url = format!("{rate_origin}/rate-book");
    rate_db.save_book(&moyu_reader_lib::types::SearchBook {
        book_url: rate_book_url.clone(),
        name: "限速测试书".into(),
        author: "作者".into(),
        origin: rate_source.book_source_url.clone(),
        origin_name: Some("限速测试源".into()),
        ..Default::default()
    }).map_err(|e| e.to_string())?;
    let rate_core = Crawler::new(rate_db.clone(), NetworkClient::new().unwrap(), Legado::new(java, cp.to_string()))?;
    let rate_trace_before = trace.lock().unwrap().len();
    let rate_timed_before = timed_trace.lock().unwrap().len();
    let rate_chapters = rate_core.get_chapter_list(&rate_book_url, Some(&rate_source.book_source_url)).await?;
    assert_eq!(rate_chapters.len(), 2);
    let ch2 = rate_core.get_chapter_content(&rate_book_url, &rate_chapters[1].url, 1, Some(&rate_source.book_source_url)).await?;
    assert_eq!(ch2, "第二章并发限速正文");
    let rate_paths: Vec<String> = trace.lock().unwrap()[rate_trace_before..].to_vec();
    assert_eq!(rate_paths.iter().filter(|p| p.as_str() == "/rate-book").count(), 1, "详情请求不得重复: {rate_paths:?}");
    assert_eq!(rate_paths.iter().filter(|p| p.as_str() == "/rate-toc").count(), 1, "目录请求必须完成一次: {rate_paths:?}");
    assert_eq!(rate_paths.iter().filter(|p| p.as_str() == "/rate-ch2").count(), 1);
    let times: Vec<(String, std::time::Instant)> = timed_trace.lock().unwrap()[rate_timed_before..].to_vec();
    let t_book = times.iter().find(|(p, _)| p == "/rate-book").unwrap().1;
    let t_toc = times.iter().find(|(p, _)| p == "/rate-toc").unwrap().1;
    let t_ch2 = times.iter().find(|(p, _)| p == "/rate-ch2").unwrap().1;
    let dt_toc = t_toc.duration_since(t_book);
    let dt_ch2 = t_ch2.duration_since(t_toc);
    assert!(dt_toc >= std::time::Duration::from_millis(950), "详情到目录必须满足限速间隔, 实际={dt_toc:?}, times={times:?}");
    assert!(dt_ch2 >= std::time::Duration::from_millis(950), "目录到正文必须满足限速间隔, 实际={dt_ch2:?}, times={times:?}");
    rate_core.shutdown().await?;

    core.shutdown().await?;
    println!("PASS SQLite core adapter: search→info→toc→content, restart state/cache, no partial cache, wrong chapter rejected, source update invalidation and shelf progress preserved");
    Ok(())
}

async fn call(engine: &mut Legado, host: &Host, origin: &str, op: &str, input: &str) -> Result<Value, String> {
    let request = if op == "url" {
        json!({"op":op,"input":input,"key":"三体","page":2,"baseUrl":origin,"source":{"bookSourceUrl":origin}})
    } else {
        json!({"op":"batch","input":"fixture","source":{"bookSourceUrl":origin},"fields":[{"rule":format!("@js:{input}")}]})
    };
    engine.request_with_host(request, |request| host.call(origin, request)).await
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() < 3 { return Err("用法: legado_host_probe <java.exe> <classpath> [--hold]".into()); }
    let mut engine = Legado::new(&args[1], args[2].clone());
    let db = Database::new_in_memory().map_err(|e| e.to_string())?;
    let host = Host::new(db.clone(), NetworkClient::new().map_err(|e| e.to_string())?)?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
    let origin = format!("http://{}", listener.local_addr().map_err(|e| e.to_string())?);
    let fault = Arc::new(Mutex::new(String::new()));
    let trace = Arc::new(Mutex::new(Vec::new()));
    let timed_trace = Arc::new(Mutex::new(Vec::<(String, std::time::Instant)>::new()));
    let server_fault = fault.clone();
    let server_trace = trace.clone();
    let server_timed_trace = timed_trace.clone();
    let server = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            loop {
                let mut chunk = [0; 4096];
                let size = socket.read(&mut chunk).await.unwrap();
                assert!(size > 0 && request.len() + size <= 16384);
                request.extend_from_slice(&chunk[..size]);
                let text = String::from_utf8_lossy(&request);
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text[..end].lines().find_map(|line| line.to_lowercase().strip_prefix("content-length:").map(|s| s.trim().parse::<usize>().unwrap())).unwrap_or(0);
                    if request.len() >= end + 4 + length { break; }
                }
            }
            let text = String::from_utf8(request).unwrap();
            let path = text.split_whitespace().nth(1).unwrap();
            server_trace.lock().unwrap().push(path.to_string());
            server_timed_trace.lock().unwrap().push((path.to_string(), std::time::Instant::now()));
            let (status, headers, body) = match path {
                "/redirect" => (302, "Location: /get\r\n", ""),
                "/cross" => (302, "Location: https://other.test/private\r\n", ""),
                "/loop" => (302, "Location: /loop\r\n", ""),
                "/error" => (503, "", "不是正文"),
                "/slow-kinds" => {
                    tokio::time::sleep(std::time::Duration::from_millis(2200)).await;
                    (200, "", r#"[{"title":"科幻","url":"/explore"}]"#)
                }
                "/get" => (200, "Set-Cookie: token=abc==; Path=/\r\nX-Result: fixture\r\n", "返回中文"),
                "/post" => {
                    assert!(text.starts_with("POST /post "));
                    assert!(text.to_lowercase().contains("x-fixture: preserved\r\n"));
                    assert_eq!(text.split("\r\n\r\n").nth(1).unwrap(), "三体");
                    (200, "", "POST正确")
                },
                "/search?k=%E4%B8%89%E4%BD%93&page=1" | "/search?k=%E4%B8%89%E4%BD%93&page=2" | "/explore" => (200,"","<div class='book'><a href='/book'>三体</a><span class='author'>刘慈欣</span></div>"),
                "/book" => (200,"","<h1>三体</h1><span class='author'>刘慈欣</span><a class='toc' href='/toc'>目录</a>"),
                "/toc" => (200,"","<div class='chapter'><a href='chapter1'>第一章</a></div><a class='next' href='/toc2'>2</a><a class='next' href='/toc3'>3</a>"),
                "/toc2" => (200,"","<div class='chapter'><a href='chapter2'>第二章</a></div><a class='next' href='/toc3'>3</a>"),
                "/toc3" => (200,"","<div class='chapter'><a href='chapter3'>第三章</a></div><a class='next' href='/toc'>1</a>"),
                "/chapter1" => (200,"","<div id='content'><p>甲页</p></div><a class='next' href='/part2'>2</a><a class='next' href='/part3'>3</a><a class='next' href='/chapter2'>下一章</a>"),
                "/part2" => (200,"","<div id='content'><p>乙页</p></div><a class='next' href='/part3'>3</a>"),
                "/part3" => (200,"","<div id='content'><p>丙页</p></div><a class='next' href='/chapter1'>1</a>"),
                "/rate-book" => (200,"","<h1>限速测试书</h1><span class='author'>作者</span><a class='toc' href='/rate-toc'>目录</a>"),
                "/rate-toc" => (200,"","<div class='chapter'><a href='/rate-ch1'>第1章</a></div><div class='chapter'><a href='/rate-ch2'>第2章</a></div>"),
                "/rate-ch1" => (200,"","<div id='content'>第一章并发限速正文</div>"),
                "/rate-ch2" => (200,"","<div id='content'>第二章并发限速正文</div>"),
                path if path.starts_with("/forever/") => (200,"",""),
                _ => panic!("Unexpected fixture request: {text}"),
            };
            let mut body = body.to_string();
            if let Some(index) = path.strip_prefix("/forever/") {
                body = format!("<div id='content'>仍有下一页</div><a class='next' href='/forever/{}'>下一页</a>", index.parse::<usize>().unwrap()+1);
            }
            let current_fault = server_fault.lock().unwrap().clone();
            let status = if current_fault == format!("{path}:http") { 503 } else { status };
            if current_fault == format!("{path}:empty") { body = "<div>被截断的空页</div>".into(); }
            if current_fault == "/toc:volumes" && path == "/toc" {
                body = "<div class='chapter'><a href='vol1' data-vol='1'>第一卷</a></div><div class='chapter'><a href='vol2' data-vol='1'>第二卷</a></div>".into();
            }
            socket.write_all(format!("HTTP/1.1 {status} Fixture\r\n{headers}Content-Type: text/plain; charset=UTF-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
        }
    });
    let result = call(&mut engine, &host, &origin, "url", "/search?k={{key}}&page={{page}}&token=abc%3D%3D").await?;
    assert_eq!(result["request"]["url"], format!("{origin}/search?k=%E4%B8%89%E4%BD%93&page=2&token=abc%3D%3D"));
    let ajax_url = call(&mut engine, &host, &origin, "url", "@js:java.ajax('/redirect')==='\u{8fd4}\u{56de}\u{4e2d}\u{6587}'?'/search?k='+encodeURIComponent(key):'/bad'").await?;
    assert_eq!(ajax_url["request"]["url"], format!("{origin}/search?k=%E4%B8%89%E4%BD%93"));
    let pid = engine.pid().unwrap();
    if args.get(3).is_some_and(|arg| arg == "--hold") {
        println!("{}", json!({"parent":std::process::id(),"java":pid}));
        std::future::pending::<()>().await;
    }
    let expected_get_url = format!("{origin}/get");
    let cases = [
        (format!("java.get('{origin}/get', {{}}).body();"), "返回中文"),
        (format!("java.post('{origin}/post','三体',{{'Content-Type':'text/plain; charset=UTF-8','X-Fixture':'preserved'}}).body();"), "POST正确"),
        (format!("var r=java.get('{origin}/redirect',{{}}); r.statusCode()+':'+r.header('Location');"), "302:/get"),
        (format!("java.ajax('{origin}/redirect');"), "返回中文"),
        (format!("java.connect('{origin}/get').body();"), "返回中文"),
        (format!("java.connect('{origin}/get').raw().request().url().toString();"), expected_get_url.as_str()),
        (format!("String(java.get('{origin}/redirect',{{}}).headers('Location')[0]);"), "/get"),
        ("source.put('mode','novel'); source.get('mode');".into(), "novel"),
        ("cache.put('token','跨阶段'); cache.get('token');".into(), "跨阶段"),
        ("cache.get('token');".into(), "跨阶段"),
        (format!("java.getCookie('{origin}','token');"), "abc=="),
        (format!("var r=java.get('{origin}/get',{{}}); r.headers().get('X-Result')+':'+r.cookie('token');"), "fixture:abc=="),
    ];
    for (code, expected) in cases {
        assert_eq!(call(&mut engine, &host, &origin, "batch", &code).await?["rows"], json!([[expected]]), "{code}");
        assert_eq!(engine.pid(), Some(pid));
    }
    for code in [
        format!("java.ajax('{origin}/error');"),
        format!("java.ajax('{origin}/cross');"),
        format!("java.ajax('{origin}/loop');"),
        "java.ajax('https://other.test/private');".into(),
        "java.readTxtFile('C:/Windows/win.ini');".into(),
        "java.getClass().forName('java.lang.Runtime');".into(),
        format!("java.get('{origin}/get',{{}}).bodyStream();"),
        format!("org.jsoup.Jsoup.parse(java.get('{origin}/get',{{}}).url(),2000);"),
    ] {
        assert!(call(&mut engine, &host, &origin, "batch", &code).await.is_err(), "Unsafe/error request accepted: {code}");
        assert_eq!(call(&mut engine, &host, &origin, "batch", "'恢复正确';").await?["rows"], json!([["恢复正确"]]));
    }
    let source = business(&mut engine, &host, &origin, &fault, &trace).await?;
    persistence(source, &args[1], &args[2], &fault, &trace, &timed_trace).await?;
    engine.shutdown().await?;
    let restarted = Host::new(db, NetworkClient::new().map_err(|e| e.to_string())?)?;
    assert_eq!(call(&mut engine, &restarted, &origin, "batch", "cache.get('token');").await?["rows"], json!([["跨阶段"]]));
    assert_eq!(call(&mut engine, &restarted, &origin, "batch", &format!("java.getCookie('{origin}','token');")).await?["rows"], json!([["abc=="]]));
    engine.shutdown().await?;
    server.abort();
    println!("PASS source-built JVM ↔ Rust host: URL/GET/POST, redirect restrictions, response API, Cookie/cache restart, error recovery, shutdown");
    Ok(())
}
