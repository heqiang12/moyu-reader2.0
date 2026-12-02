// Both engines use the same frozen inputs and validate every complete output; no network or database.
#![allow(dead_code)]
use moyu_reader_lib::legado::transport::Legado;
#[path = "../src/engine.rs"] mod engine;
#[path = "../src/network.rs"] mod network;
#[path = "../src/types.rs"] mod types;
#[path = "../src/crawler.rs"] mod crawler;
#[path = "../src/db.rs"] mod db;
#[path = "../src/script.rs"]
mod script;
use serde_json::{json, Value};
use std::{io::{self, BufRead, Write}, time::{Duration, Instant}};

fn native(f: &Value, source: &types::BookSource, client: &network::NetworkClient) -> String {
    let rules = script::SourceRules::new(source, client, "https://bench.invalid/");
    let input = f["input"].as_str().unwrap();
    let fields = f["fields"].as_array().unwrap();
    let list = f["listRule"].as_str().unwrap();
    if list.is_empty() { return rules.single(input, fields[0]["rule"].as_str().unwrap()).unwrap().unwrap_or_default(); }
    let mut output = Vec::new();
    for item in rules.elements(input, list).unwrap() {
        for field in fields {
            let rule = field["rule"].as_str().unwrap();
            let value = if field["isUrl"].as_bool().unwrap_or(false) { rules.first(&item, rule) } else { rules.single(&item, rule) };
            output.push(value.unwrap().unwrap_or_default());
        }
    }
    output.join("\n")
}

async fn parse(engine: &mut Option<Legado>, f: &Value, source: &types::BookSource, client: &network::NetworkClient) -> String {
    if let Some(engine) = engine {
        let request = json!({"op":"batch","input":f["input"],"listRule":f["listRule"],"fields":f["fields"]});
        let response = engine.request(request).await.unwrap();
        response["rows"].as_array().unwrap().iter().flat_map(|row| row.as_array().unwrap()).map(|v| v.as_str().unwrap()).collect::<Vec<_>>().join("\n")
    } else { native(f, source, client) }
}

#[tokio::main]
async fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert!(args.len() == 4, "legado_bench <native|core> <fixture.json> <runtime>");
    assert!(args[1] == "native" || args[1] == "core");
    let f: Value = serde_json::from_slice(&std::fs::read(&args[2]).unwrap()).unwrap();
    let source = serde_json::from_value(json!({"bookSourceUrl":"https://bench.invalid/","bookSourceName":"benchmark"})).unwrap();
    let client = network::NetworkClient::new().unwrap();
    let mut engine = if args[1] == "core" { Some(Legado::from_runtime(std::path::Path::new(&args[3])).unwrap()) } else { None };
    let actual = parse(&mut engine, &f, &source, &client).await;
    assert_eq!(actual, f["expected"].as_str().unwrap(), "complete first output");
    println!("READY\t{}", json!({"javaPid":engine.as_ref().and_then(Legado::pid),"complete":true,"units":f["units"]}));
    io::stdout().flush().unwrap();
    for line in io::stdin().lock().lines() {
        let command = line.unwrap();
        if command == "QUIT" { break; }
        assert!(command == "WARM" || command == "MEASURE");
        let started = Instant::now();
        let mut count = 0;
        loop {
            assert_eq!(parse(&mut engine, &f, &source, &client).await, f["expected"].as_str().unwrap(), "complete hot output");
            count += 1;
            if started.elapsed() >= Duration::from_millis(1000) { break; }
        }
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        println!("{command}\t{}", json!({"operations":count,"elapsedMs":ms,"meanPageMs":ms / count as f64,"pagesPerSecond":count as f64 * 1000.0 / ms}));
        io::stdout().flush().unwrap();
    }
    if let Some(engine) = &mut engine { engine.shutdown().await.unwrap(); }
}
