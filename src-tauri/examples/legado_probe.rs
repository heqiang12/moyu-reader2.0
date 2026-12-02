#[path = "../legado/transport.rs"]
mod transport;

use serde_json::json;
use std::time::Instant;
use std::time::Duration;
use transport::Legado;

#[tokio::main]
async fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 3 { return Err("用法: legado_probe <java.exe> <classpath>".into()); }
    let mut engine = Legado::new(&args[1], args[2].clone());
    let request = |rule: &str| json!({"op":"batch", "input":"<h1>星空</h1>", "fields":[{"rule":rule}]});
    let start = Instant::now();
    let result = engine.request(request("@XPath://h1/text()")).await?;
    assert_eq!(result["rows"], json!([["星空"]]));
    let startup_ms = start.elapsed().as_secs_f64() * 1000.0;
    let pid = engine.pid().ok_or("核心进程没有PID")?;
    let start = Instant::now();
    for _ in 0..100 {
        assert_eq!(engine.request(request("tag.h1@text")).await?["rows"], json!([["星空"]]));
        assert_eq!(engine.pid(), Some(pid));
    }
    let roundtrip_ms = start.elapsed().as_secs_f64() * 10.0;
    assert!(engine.request(request("@js:while(true){}")).await.unwrap_err().contains("2秒"));
    assert_eq!(engine.pid(), Some(pid));
    assert_eq!(engine.request(request("@js:'after-error';")).await?["rows"], json!([["after-error"]]));
    let mut expensive = request("@js:new java.lang.String(result).replaceAll('a+a+a+a+a+b', 'x');");
    expensive["input"] = json!("a".repeat(10000));
    assert!(tokio::time::timeout(Duration::from_millis(100), engine.request(expensive.clone())).await.is_err());
    assert_eq!(engine.pid(), None);
    assert_eq!(engine.request(request("tag.h1@text")).await?["rows"], json!([["星空"]]));
    assert_ne!(engine.pid(), Some(pid));
    assert!(engine.request(expensive).await.unwrap_err().contains("15秒"));
    assert_eq!(engine.pid(), None);
    assert_eq!(engine.request(request("tag.h1@text")).await?["rows"], json!([["星空"]]));
    let restarted_pid = engine.pid().ok_or("核心没有重启")?;
    assert_ne!(pid, restarted_pid);
    let oom = engine.request(request("@js:Array(10000000).join('xxxxxxxxxxxx');")).await.unwrap_err();
    assert!(oom.contains("OutOfMemoryError"), "Expected a real isolated JVM OOM exit, got: {oom}");
    assert_eq!(engine.pid(), None);
    assert_eq!(engine.request(request("tag.h1@text")).await?["rows"], json!([["星空"]]));
    engine.shutdown().await?;
    assert_eq!(engine.pid(), None);
    println!("{}", json!({"verified":true, "core":"reader-2.5.4", "startupMs":startup_ms, "warmTinyPageRoundtripMs":roundtrip_ms,
        "pid":pid, "restartedPid":restarted_pid, "cancellationRecovery":true, "hardTimeoutRecovery":true, "oomRecovery":true, "normalExit":true, "scope":"离线Rust/Java桥，不是Tauri业务验收"}));
    Ok(())
}
