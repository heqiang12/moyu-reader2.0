use crate::{db::Database, network::NetworkClient};
use base64::Engine;
use serde_json::{json, Value};

#[derive(Clone)]
pub struct Host {
    db: Database,
    client: NetworkClient,
}

impl Host {
    pub fn new(db: Database, client: NetworkClient) -> Result<Self, String> {
        if let Some(saved) = db.get_host_cache("", "cookies", "cookies").map_err(|e| e.to_string())? {
            client.restore_cookies(&saved)?;
        }
        Ok(Self { db, client })
    }

    #[cfg(test)]
    pub(crate) fn client(&self) -> &NetworkClient {
        &self.client
    }

    fn save_cookies(&self) -> Result<(), String> {
        self.db.put_host_cache("", "cookies", "cookies", &self.client.export_cookies()?, 0)
    }

    pub async fn call(&self, source: &str, request: Value) -> Result<Value, String> {
        let method = request.get("method").and_then(Value::as_str).ok_or("核心宿主方法无效")?;
        let args = request.get("args").ok_or("核心宿主参数缺失")?;
        if method == "http" {
            let target = args.get("url").and_then(Value::as_str).ok_or("核心HTTP地址无效")?;
            let source_url = normalize_source_base(source)?;
            let target = crate::network::validate_core_target(&source_url, target)?;
            let headers = crate::crawler::json_headers(args.get("headers"))?;
            let method = args.get("method").and_then(Value::as_str).ok_or("核心HTTP方法无效")?;
            let raw_body = args.get("bodyBase64").map(|value| value.as_str().ok_or("核心HTTP body必须是Base64字符串")).transpose()?;
            if raw_body.is_some_and(|body| body.len() > 176 * 1024) { return Err("核心HTTP body超过128KiB限制".into()); }
            let body = match method {
                "GET" if raw_body.is_none() => None,
                "POST" => Some(base64::engine::general_purpose::STANDARD.decode(raw_body.unwrap_or("")).map_err(|e| format!("核心HTTP body无效: {e}"))?),
                _ => return Err("核心HTTP仅支持GET或POST，GET不能携带body".into()),
            };
            if body.as_ref().is_some_and(|body| body.len() > 128 * 1024) { return Err("核心HTTP body超过128KiB限制".into()); }
            let follow_redirects = args.get("followRedirects").map(|value| value.as_bool().ok_or("核心重定向参数必须是布尔值")).transpose()?.unwrap_or(true);
            let result = self.client.request_core(target.as_str(), body, &headers, follow_redirects).await;
            self.save_cookies()?;
            return result.map_err(|e| e.to_string());
        }
        let args = args.as_array().ok_or("核心状态参数必须是数组")?;
        let key = args.first().and_then(Value::as_str).filter(|key| !key.is_empty() && key.len() <= 128 * 1024).ok_or("核心状态键无效")?;
        if method.starts_with("cache_") && key.len() > 256 { return Err("核心缓存键超过256字节限制".into()); }
        match method {
            "cache_get" | "cache_get_bytes" if args.len() == 1 => {
                let kind = if method == "cache_get" { "text" } else { "bytes" };
                self.db.get_host_cache(source, key, kind).map(|value| json!(value)).map_err(|e| e.to_string())
            }
            "cache_put" | "cache_put_bytes" if args.len() == 3 => {
                let value = args[1].as_str().ok_or("核心缓存内容必须是字符串")?;
                let seconds = args[2].as_u64().filter(|seconds| *seconds <= i32::MAX as u64).ok_or("核心缓存期限无效")?;
                let kind = if method == "cache_put" { "text" } else { "bytes" };
                if kind == "bytes" {
                    if value.len() > 3 * 1024 * 1024 { return Err("核心字节缓存超过安全限制".into()); }
                    let bytes = base64::engine::general_purpose::STANDARD.decode(value).map_err(|e| e.to_string())?;
                    if bytes.len() > 2 * 1024 * 1024 { return Err("核心字节缓存超过2MiB限制".into()); }
                }
                self.db.put_host_cache(source, key, kind, value, seconds as u32)?;
                Ok(Value::Null)
            }
            "cache_delete" if args.len() == 1 => {
                self.db.delete_host_cache(source, key).map_err(|e| e.to_string())?;
                Ok(Value::Null)
            }
            "cookie_get" | "cookie_remove" | "cookie_set" => {
                let expected = if method == "cookie_set" { 2 } else { 1 };
                if args.len() != expected { return Err("核心Cookie参数数量无效".into()); }
                let url = validate_cookie_url(source, key)?;
                if method == "cookie_get" { return Ok(json!(self.client.get_cookie(&url))); }
                if method == "cookie_remove" { self.client.remove_cookie(&url); }
                else { self.client.set_cookie(&url, args[1].as_str().ok_or("核心Cookie必须是字符串")?)?; }
                self.save_cookies()?;
                Ok(Value::Null)
            }
            _ => Err("核心宿主方法未许可或参数数量无效".into()),
        }
    }
}

fn normalize_source_base(source: &str) -> Result<url::Url, String> {
    let trimmed = source.trim().split('#').next().unwrap_or(source).trim();
    if trimmed.is_empty() { return Err("核心书源地址为空".into()); }
    if trimmed.contains("://") {
        url::Url::parse(trimmed).map_err(|e| e.to_string())
    } else if trimmed.starts_with('/') {
        Err("relative URL without a base".into())
    } else {
        url::Url::parse(&format!("http://{trimmed}")).map_err(|e| e.to_string())
    }
}

fn validate_cookie_url(source: &str, target: &str) -> Result<url::Url, String> {
    if target.len() > 128 * 1024 { return Err("核心宿主地址过长".into()); }
    let source = normalize_source_base(source)?;
    let trimmed_target = target.trim();
    let target = if !trimmed_target.contains("://") && !trimmed_target.starts_with('/') && source.host_str() == Some(trimmed_target.split(['/', '#', '?']).next().unwrap_or("")) {
        source.clone()
    } else {
        source.join(trimmed_target).map_err(|e| e.to_string())?
    };
    if !matches!(target.scheme(), "http" | "https") || !target.username().is_empty() || target.password().is_some() || target.origin() != source.origin() {
        return Err("核心Cookie只允许无凭据的同源HTTP/HTTPS地址".into());
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn callback(method: &str, args: Value) -> Value { json!({"method":method,"args":args}) }

    #[test]
    fn core_http_allows_public_cross_origin_but_not_private_hosts() {
        let source = url::Url::parse("https://source.test").unwrap();
        assert!(crate::network::validate_core_target(&source, "https://api.example.com/search").is_ok());
        assert!(crate::network::validate_core_target(&source, "http://source.test/search").is_ok());
        assert!(crate::network::validate_core_target(&source, "http://127.0.0.1:8080/").is_err());
        assert!(crate::network::validate_core_target(&source, "https://user:pass@source.test/").is_err());
        assert!(crate::network::validate_core_target(&source, "file:///C:/private").is_err());
        let local = url::Url::parse("http://127.0.0.1:8080").unwrap();
        assert!(crate::network::validate_core_target(&local, "http://127.0.0.1:8080/search").is_ok());
    }

    #[test]
    fn cookie_url_resolves_relative_paths_and_stays_same_origin() {
        assert!(validate_cookie_url("https://source.test/a/b", "../x").is_ok());
        assert!(validate_cookie_url("https://source.test", "https://other.test/x").is_err());
        assert!(validate_cookie_url("www.xbiquge.la", "www.xbiquge.la").is_ok());
        assert!(validate_cookie_url("https://www.jiumodiary.com#乃星", "https://www.jiumodiary.com").is_ok());
        assert!(validate_cookie_url("www.xbiquge.la", "https://other.test").is_err());
    }

    #[tokio::test]
    async fn state_is_scoped_persistent_typed_and_validated() {
        let db = Database::new_in_memory().unwrap();
        let host = Host::new(db.clone(), NetworkClient::new().unwrap()).unwrap();
        let source = "https://source.test";
        host.call(source, callback("cache_put", json!(["token","中文",0]))).await.unwrap();
        host.call(source, callback("cache_put_bytes", json!(["token","AAEC",0]))).await.unwrap();
        assert_eq!(host.call(source, callback("cache_get", json!(["token"]))).await.unwrap(), "中文");
        assert_eq!(host.call(source, callback("cache_get_bytes", json!(["token"]))).await.unwrap(), "AAEC");
        assert_eq!(host.call("https://other.test", callback("cache_get", json!(["token"]))).await.unwrap(), Value::Null);
        host.call(source, callback("cookie_set", json!([source,"token=abc==; another=value"]))).await.unwrap();
        let restarted = Host::new(db.clone(), NetworkClient::new().unwrap()).unwrap();
        assert_eq!(restarted.call(source, callback("cache_get", json!(["token"]))).await.unwrap(), "中文");
        assert!(restarted.call(source, callback("cookie_get", json!([source]))).await.unwrap().as_str().unwrap().contains("token=abc=="));
        for (method, args) in [("cache_put",json!(["key","value",-1])), ("cache_put_bytes",json!(["key","!",0])), ("cookie_get",json!(["https://other.test"])), ("cookie_get",json!(["https://user:pass@source.test"])), ("cookie_remove",json!([source,"extra"])), ("system",json!(["key"]))] {
            assert!(host.call(source, callback(method,args)).await.is_err());
        }
        restarted.call(source, callback("cache_delete", json!(["token"]))).await.unwrap();
        assert_eq!(db.get_host_cache(source,"token","bytes").unwrap(), None);
        db.delete_book_source(source).unwrap();
        assert_eq!(db.get_host_cache(source,"token","text").unwrap(), None);
    }
}
