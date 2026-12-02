use std::time::Duration;
use std::sync::{Arc, Mutex};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, USER_AGENT};
use reqwest::Client;
use thiserror::Error;

pub(crate) const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36 Edg/130.0.0.0";

#[derive(Default)]
struct Cookies(Mutex<cookie_store::CookieStore>);

impl reqwest::cookie::CookieStore for Cookies {
    fn set_cookies(&self, headers: &mut dyn Iterator<Item = &HeaderValue>, url: &url::Url) {
        let mut store = self.0.lock().unwrap();
        remove_cookies(&mut store, |cookie| cookie.is_expired());
        for header in headers.take(256) {
            if header.as_bytes().len() > 8192 { continue; }
            let Some(cookie) = header.to_str().ok().and_then(|text| cookie_store::Cookie::parse(text, url).ok()) else { continue; };
            if store.iter_any().count() >= 4096 && store.get(&String::from(&cookie.domain), &cookie.path, cookie.name()).is_none() { continue; }
            let _ = store.insert(cookie.into_owned(), url);
        }
    }

    fn cookies(&self, url: &url::Url) -> Option<HeaderValue> {
        let text = self.0.lock().unwrap().get_request_values(url).map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>().join("; ");
        if text.is_empty() { None } else { HeaderValue::from_str(&text).ok() }
    }
}

fn remove_cookies(store: &mut cookie_store::CookieStore, matches: impl Fn(&cookie_store::Cookie<'_>) -> bool) {
    let keys: Vec<_> = store.iter_any().filter(|cookie| matches(cookie))
        .map(|cookie| (String::from(&cookie.domain), cookie.path.to_string(), cookie.name().to_string())).collect();
    for (domain, path, name) in keys { store.remove(&domain, &path, &name); }
}

#[derive(Error, Debug)]
pub enum NetworkError {
    #[error("HTTP 请求失败: {0}")]
    ReqwestError(#[from] reqwest::Error),
    #[error("URL 格式错误: {0}")]
    UrlParseError(#[from] url::ParseError),
    #[error("遭遇网站反爬拦截 (Cloudflare / 503 盾 / 验证码): {0}")]
    AntiBotBlocked(String),
    #[error("HTTP 状态异常 ({0}): {1}")]
    HttpStatus(u16, String),
    #[error("响应解码失败")]
    DecodeError,
    #[error("请求响应超过安全大小限制")]
    ResponseTooLarge,
    #[error("请求响应超时")]
    Timeout,
    #[error("核心请求被安全策略拒绝: {0}")]
    UnsafeRedirect(String),
}

fn is_private_v4(ip: std::net::Ipv4Addr) -> bool {
    let octets = ip.octets();
    // 198.18.0.0/15 是 RFC 2544 基准测试段，但 Clash 等本机代理的 fake-ip 默认占用该段，
    // 直连由 TUN 接管；若按保留段拦截，开启代理后所有公开书源导入都会失败。
    ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified()
        || ip.is_broadcast() || ip.is_documentation() || ip.is_multicast()
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
        || octets[0] == 0 || octets[0] >= 240
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0)
}

pub(crate) fn is_private_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => is_private_v4(v4),
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback() || v6.is_unspecified() || v6.is_multicast()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
                || v6.to_ipv4_mapped().is_some_and(is_private_v4)
        }
    }
}

pub(crate) fn is_private_target(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Ipv4(ip)) => is_private_ip(std::net::IpAddr::V4(ip)),
        Some(url::Host::Ipv6(ip)) => is_private_ip(std::net::IpAddr::V6(ip)),
        Some(url::Host::Domain(domain)) => {
            let domain = domain.trim_end_matches('.').to_ascii_lowercase();
            domain == "localhost" || domain.ends_with(".localhost")
                || domain.ends_with(".local") || domain.ends_with(".internal")
                || domain == "home.arpa" || domain.ends_with(".home.arpa")
        }
        None => true,
    }
}

pub(crate) fn validate_public_url(url: &url::Url) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err("仅支持 HTTP/HTTPS 公开地址".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("安全策略拦截：禁止请求携带内嵌凭据的地址".into());
    }
    if is_private_target(url) {
        return Err("安全策略拦截：禁止访问本地或内网地址".into());
    }
    Ok(())
}

pub(crate) fn check_public_redirect(next: &url::Url, previous: &[url::Url]) -> Result<(), String> {
    if let Some(prev) = previous.last() {
        if prev.scheme() == "https" && next.scheme() == "http" {
            return Err("安全策略拦截：禁止从 HTTPS 降级跳转到 HTTP 地址".into());
        }
    }
    validate_public_url(next)
}

pub(crate) fn no_https_downgrade_redirect_policy(max_redirects: usize) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= max_redirects {
            return attempt.error(std::io::Error::other("重定向次数超过安全限制"));
        }
        if let Some(prev) = attempt.previous().last() {
            if prev.scheme() == "https" && attempt.url().scheme() == "http" {
                return attempt.error(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "安全策略拦截：禁止从 HTTPS 降级跳转到 HTTP 地址",
                ));
            }
        }
        attempt.follow()
    })
}

pub(crate) fn public_redirect_policy(max_redirects: usize) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= max_redirects {
            return attempt.error(std::io::Error::other("重定向次数超过安全限制"));
        }
        if let Err(reason) = check_public_redirect(attempt.url(), attempt.previous()) {
            return attempt.error(std::io::Error::new(std::io::ErrorKind::PermissionDenied, reason));
        }
        attempt.follow()
    })
}

pub(crate) fn filter_public_addrs<I>(addrs: I) -> Result<Vec<std::net::SocketAddr>, std::io::Error>
where
    I: IntoIterator<Item = std::net::SocketAddr>,
{
    let mut public_addrs = Vec::new();
    for addr in addrs {
        if is_private_ip(addr.ip()) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("安全策略拦截：目标域名解析到内网或保留地址 ({})", addr.ip()),
            ));
        }
        public_addrs.push(addr);
    }
    if public_addrs.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "目标域名未解析到可用公网 IP 地址",
        ));
    }
    Ok(public_addrs)
}

type AsyncLookupFn = Arc<
    dyn Fn(String) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<Vec<std::net::SocketAddr>, std::io::Error>> + Send>,
        > + Send
        + Sync,
>;

pub(crate) struct PublicOnlyDnsResolver {
    lookup: AsyncLookupFn,
}

impl PublicOnlyDnsResolver {
    pub(crate) fn system() -> Self {
        Self {
            lookup: Arc::new(|host| {
                Box::pin(async move {
                    let addrs = tokio::net::lookup_host((host.as_str(), 0)).await?;
                    Ok(addrs.collect())
                })
            }),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_lookup<F, Fut>(lookup: F) -> Self
    where
        F: Fn(String) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<Vec<std::net::SocketAddr>, std::io::Error>> + Send + 'static,
    {
        Self {
            lookup: Arc::new(move |host| Box::pin(lookup(host))),
        }
    }
}

impl reqwest::dns::Resolve for PublicOnlyDnsResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        let lookup = self.lookup.clone();
        Box::pin(async move {
            let resolved = lookup(host).await?;
            let public_addrs = filter_public_addrs(resolved)?;
            let iter: reqwest::dns::Addrs = Box::new(public_addrs.into_iter());
            Ok(iter)
        })
    }
}

pub(crate) fn build_public_client(timeout: Duration, http1_only: bool) -> Result<Client, NetworkError> {
    build_public_client_with_resolver(timeout, http1_only, Arc::new(PublicOnlyDnsResolver::system()))
}

fn build_public_client_with_resolver(
    timeout: Duration,
    http1_only: bool,
    resolver: Arc<PublicOnlyDnsResolver>,
) -> Result<Client, NetworkError> {
    let mut builder = Client::builder()
        .timeout(timeout)
        .connect_timeout(Duration::from_secs(5))
        .redirect(public_redirect_policy(5))
        .dns_resolver(resolver)
        .gzip(true);
    if http1_only {
        builder = builder.http1_only().pool_max_idle_per_host(0);
    }
    builder.build().map_err(NetworkError::from)
}

/// 核心脚本请求允许跨来源的公开 HTTP/HTTPS，但本机/内网目标仍必须与书源同源。
/// shortcut: 只校验目标字面地址，域名解析到内网的情况尚未拦截，升级时补自定义 DNS 过滤器。
pub(crate) fn validate_core_target(source: &url::Url, target: &str) -> Result<url::Url, String> {
    if target.len() > 128 * 1024 { return Err("核心请求地址过长".into()); }
    let target = url::Url::parse(target).map_err(|e| format!("核心请求地址无效: {e}"))?;
    if !matches!(target.scheme(), "http" | "https") || !target.username().is_empty() || target.password().is_some() {
        return Err("核心脚本请求只允许无凭据的HTTP/HTTPS地址".into());
    }
    if is_private_target(&target) && target.origin() != source.origin() {
        return Err("核心脚本请求不允许跨来源访问本机或内网地址".into());
    }
    Ok(target)
}

#[derive(Clone)]
pub struct NetworkClient {
    client: Client,
    script_client: Client,
    cookies: Arc<Cookies>,
    public_only: bool,
}

impl NetworkClient {
    pub fn new() -> Result<Self, NetworkError> {
        Self::build_with_policy(false, None)
    }

    pub fn new_public_only() -> Result<Self, NetworkError> {
        Self::build_with_policy(true, Some(Arc::new(PublicOnlyDnsResolver::system())))
    }

    #[cfg(test)]
    pub(crate) fn new_public_only_with_resolver(resolver: Arc<PublicOnlyDnsResolver>) -> Result<Self, NetworkError> {
        Self::build_with_policy(true, Some(resolver))
    }

    #[cfg(test)]
    pub(crate) fn new_with_resolver(public_only: bool, resolver: Arc<PublicOnlyDnsResolver>) -> Result<Self, NetworkError> {
        Self::build_with_policy(public_only, Some(resolver))
    }

    #[cfg(test)]
    pub(crate) fn is_public_only(&self) -> bool {
        self.public_only
    }

    fn build_with_policy(
        public_only: bool,
        resolver: Option<Arc<PublicOnlyDnsResolver>>,
    ) -> Result<Self, NetworkError> {
        let mut headers = HeaderMap::new();
        // 抓取器声明的桌面UA，不等同于实际WebView2指纹。
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static(DEFAULT_USER_AGENT),
        );
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7"),
        );
        headers.insert(
            ACCEPT_LANGUAGE,
            HeaderValue::from_static("zh-CN,zh;q=0.9,en;q=0.8,en-GB;q=0.7,en-US;q=0.6"),
        );
        headers.insert(
            "sec-ch-ua",
            HeaderValue::from_static("\"Chromium\";v=\"130\", \"Microsoft Edge\";v=\"130\", \"Not?A_Brand\";v=\"99\""),
        );
        headers.insert("sec-ch-ua-mobile", HeaderValue::from_static("?0"));
        headers.insert("sec-ch-ua-platform", HeaderValue::from_static("\"Windows\""));
        headers.insert("sec-fetch-dest", HeaderValue::from_static("document"));
        headers.insert("sec-fetch-mode", HeaderValue::from_static("navigate"));
        headers.insert("sec-fetch-site", HeaderValue::from_static("none"));
        headers.insert("sec-fetch-user", HeaderValue::from_static("?1"));
        headers.insert("upgrade-insecure-requests", HeaderValue::from_static("1"));

        let mut script_defaults = HeaderMap::new();
        script_defaults.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_USER_AGENT));
        script_defaults.insert(
            ACCEPT,
            HeaderValue::from_static("text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7"),
        );
        script_defaults.insert(
            ACCEPT_LANGUAGE,
            HeaderValue::from_static("zh-CN,zh;q=0.9,en;q=0.8,en-GB;q=0.7,en-US;q=0.6"),
        );

        let cookies = Arc::new(Cookies::default());
        // 脚本请求不跟随重定向，不能借同源地址跳转到未授权站点。
        // 不预置浏览器 sec-ch-ua* 默认头，避免书源自定义非桌面UA时出现指纹矛盾。
        let mut script_builder = Client::builder()
            .default_headers(script_defaults)
            .connect_timeout(Duration::from_secs(5))
            .cookie_provider(cookies.clone())
            .gzip(true)
            .redirect(reqwest::redirect::Policy::none());
        let mut client_builder = Client::builder()
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(30))
            .cookie_provider(cookies.clone())
            .gzip(true)
            .redirect(if public_only {
                public_redirect_policy(10)
            } else {
                no_https_downgrade_redirect_policy(10)
            });
        if let Some(res) = resolver {
            script_builder = script_builder.dns_resolver(res.clone());
            client_builder = client_builder.dns_resolver(res);
        }

        let script_client = script_builder.build()?;
        let client = client_builder.build()?;

        Ok(Self { client, script_client, cookies, public_only })
    }

    pub(crate) fn get_cookie(&self, url: &url::Url) -> String {
        use reqwest::cookie::CookieStore;
        self.cookies.cookies(url).and_then(|value| value.to_str().ok().map(str::to_string)).unwrap_or_default()
    }

    pub(crate) fn remove_cookie(&self, url: &url::Url) {
        remove_cookies(&mut self.cookies.0.lock().unwrap(), |cookie| cookie.domain.matches(url));
    }

    pub(crate) fn set_cookie(&self, url: &url::Url, text: &str) -> Result<(), String> {
        if text.len() > 8192 { return Err("脚本Cookie超过8KB安全大小限制".into()); }
        HeaderValue::from_str(text).map_err(|e| format!("脚本Cookie无效: {e}"))?;
        let pairs: Vec<_> = text.split(';').map(str::trim).filter(|pair| !pair.is_empty()).collect();
        if pairs.len() > 128 { return Err("脚本Cookie超过128项安全限制".into()); }
        let cookies: Vec<_> = pairs.into_iter().map(|pair|
            cookie_store::Cookie::parse(format!("{pair}; Path=/"), url).map_err(|e| format!("脚本Cookie无效: {e}")))
            .collect::<Result<_, _>>()?;
        let mut store = self.cookies.0.lock().unwrap();
        if store.iter_any().filter(|cookie| !cookie.domain.matches(url) && !cookie.is_expired()).count() + cookies.len() > 4096 {
            return Err("爬虫Cookie超过4096项安全限制".into());
        }
        remove_cookies(&mut store, |cookie| cookie.domain.matches(url) || cookie.is_expired());
        for cookie in cookies { store.insert(cookie, url).map_err(|e| format!("保存脚本Cookie失败: {e}"))?; }
        Ok(())
    }

    pub(crate) fn export_cookies(&self) -> Result<String, String> {
        let mut store = self.cookies.0.lock().unwrap();
        remove_cookies(&mut store, |cookie| cookie.is_expired());
        let mut bytes = Vec::new();
        cookie_store::serde::json::save_incl_expired_and_nonpersistent(&store, &mut bytes).map_err(|e| e.to_string())?;
        String::from_utf8(bytes).map_err(|e| e.to_string())
    }

    pub(crate) fn restore_cookies(&self, text: &str) -> Result<(), String> {
        if text.len() > 3 * 1024 * 1024 { return Err("保存的核心Cookie超过安全限制".into()); }
        let store = cookie_store::serde::json::load(std::io::Cursor::new(text)).map_err(|e| e.to_string())?;
        if store.iter_any().count() > 4096 { return Err("保存的核心Cookie超过4096项限制".into()); }
        *self.cookies.0.lock().unwrap() = store;
        Ok(())
    }

    fn validate_hop(&self, source: &url::Url, current: &url::Url, next: &url::Url) -> Result<(), String> {
        if current.scheme() == "https" && next.scheme() == "http" {
            return Err(format!("安全策略拦截：禁止从 HTTPS 降级跳转到 HTTP 地址 ({next})"));
        }
        if self.public_only {
            check_public_redirect(next, &[current.clone()])
        } else {
            validate_core_target(source, next.as_str()).map(|_| ())
        }
    }

    pub(crate) async fn request_core(&self, url: &str, mut body: Option<Vec<u8>>, headers: &HeaderMap, follow_redirects: bool) -> Result<serde_json::Value, NetworkError> {
        use base64::Engine;
        let source = url::Url::parse(url)?;
        let mut target = if self.public_only {
            validate_public_url(&source).map_err(NetworkError::UnsafeRedirect)?;
            source.clone()
        } else {
            validate_core_target(&source, url).map_err(NetworkError::UnsafeRedirect)?
        };
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        let mut headers = headers.clone();
        // 仅在使用默认桌面 Edge UA 时附带对应的 sec-ch-ua 指纹，避免与书源自定义 UA 矛盾。
        let uses_default_ua = headers
            .get(USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .is_none_or(|ua| ua == DEFAULT_USER_AGENT);
        if uses_default_ua {
            headers.entry("sec-ch-ua").or_insert(HeaderValue::from_static("\"Chromium\";v=\"130\", \"Microsoft Edge\";v=\"130\", \"Not?A_Brand\";v=\"99\""));
            headers.entry("sec-ch-ua-mobile").or_insert(HeaderValue::from_static("?0"));
            headers.entry("sec-ch-ua-platform").or_insert(HeaderValue::from_static("\"Windows\""));
        }
        let mut redirects = std::collections::HashSet::new();
        let mut response = loop {
            if !redirects.insert(target.to_string()) || redirects.len() > 11 {
                return Err(NetworkError::UnsafeRedirect(target.to_string()));
            }
            let method = if body.is_some() { reqwest::Method::POST } else { reqwest::Method::GET };
            let mut request = self.script_client.request(method, target.clone()).headers(headers.clone());
            if let Some(body) = &body { request = request.body(body.clone()); }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() { return Err(NetworkError::Timeout); }
            let response = request.timeout(remaining).send().await?;
            let code = response.status().as_u16();
            if !follow_redirects || !matches!(code, 301 | 302 | 303 | 307 | 308) { break response; }
            let location = response.headers().get(reqwest::header::LOCATION).and_then(|value| value.to_str().ok())
                .ok_or_else(|| NetworkError::UnsafeRedirect(target.to_string()))?;
            let next = target.join(location)?;
            self.validate_hop(&source, &target, &next).map_err(NetworkError::UnsafeRedirect)?;
            if next.origin() != target.origin() {
                headers.remove(reqwest::header::COOKIE);
                headers.remove(reqwest::header::AUTHORIZATION);
                headers.remove(reqwest::header::PROXY_AUTHORIZATION);
            } else if response.headers().contains_key(reqwest::header::SET_COOKIE) {
                // 重定向响应设置了新Cookie并已写入cookie_provider，避免旧手动Cookie头覆盖。
                headers.remove(reqwest::header::COOKIE);
            }
            if matches!(code, 301 | 302 | 303) {
                body = None;
                headers.remove(reqwest::header::CONTENT_TYPE);
                headers.remove(reqwest::header::CONTENT_LENGTH);
            }
            target = next;
        };
        let status = response.status().as_u16();
        let base = response.url().to_string();
        let mut result_headers = std::collections::BTreeMap::<String, Vec<String>>::new();
        for (name, value) in response.headers() {
            if let Ok(value) = value.to_str() { result_headers.entry(name.to_string()).or_default().push(value.to_string()); }
        }
        let limit = 2 * 1024 * 1024;
        if response.content_length().is_some_and(|size| size > limit as u64) { return Err(NetworkError::ResponseTooLarge); }
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() { return Err(NetworkError::Timeout); }
        let bytes = tokio::time::timeout(remaining, async {
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                if bytes.len() + chunk.len() > limit { return Err(NetworkError::ResponseTooLarge); }
                bytes.extend_from_slice(&chunk);
            }
            Ok::<_, NetworkError>(bytes)
        }).await.map_err(|_| NetworkError::Timeout)??;
        if is_shield_detected(&decode_bytes(&bytes)) { return Err(NetworkError::AntiBotBlocked(base)); }
        Ok(serde_json::json!({"url":base,"status":status,"headers":result_headers,"bodyBase64":base64::engine::general_purpose::STANDARD.encode(bytes)}))
    }

    fn validate_initial_target(&self, raw_url: &str) -> Result<url::Url, NetworkError> {
        let parsed = url::Url::parse(raw_url)?;
        if self.public_only {
            validate_public_url(&parsed).map_err(NetworkError::UnsafeRedirect)?;
        }
        Ok(parsed)
    }

    /// 发起 GET 请求并自动智能处理 GBK / UTF-8 编码与 Cloudflare 反爬识别
    pub async fn get_html(&self, url: &str, custom_headers: Option<&HeaderMap>) -> Result<String, NetworkError> {
        let parsed = self.validate_initial_target(url)?;
        let mut req = self.client.get(parsed);
        if let Some(headers) = custom_headers {
            req = req.headers(headers.clone());
        }

        read_html_response(req.send().await?, url, None).await
    }

    /// 发起 POST 请求；body 已按书源 charset 编码
    pub async fn post_html(&self, url: &str, body: Vec<u8>, custom_headers: Option<&HeaderMap>) -> Result<String, NetworkError> {
        let parsed = self.validate_initial_target(url)?;
        let mut req = self.client.post(parsed);
        if let Some(headers) = custom_headers {
            req = req.headers(headers.clone());
        }
        req = req.body(body);

        read_html_response(req.send().await?, url, None).await
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) async fn get_script_html(&self, url: &str, headers: &HeaderMap, timeout: Duration, max_bytes: usize) -> Result<String, NetworkError> {
        let parsed = self.validate_initial_target(url)?;
        let res = self.script_client.get(parsed).headers(headers.clone()).timeout(timeout).send().await?;
        read_html_response(res, url, Some(max_bytes)).await
    }

    pub(crate) async fn script_response(&self, url: &str, body: Option<Vec<u8>>, headers: &HeaderMap, timeout: Duration, max_bytes: usize) -> Result<(u16, HeaderMap, String), NetworkError> {
        let parsed = self.validate_initial_target(url)?;
        let method = if body.is_some() { reqwest::Method::POST } else { reqwest::Method::GET };
        let mut request = self.script_client.request(method, parsed).headers(headers.clone()).timeout(timeout);
        if let Some(body) = body { request = request.body(body); }
        let response = request.send().await?;
        let status = response.status().as_u16();
        let response_headers = response.headers().clone();
        let bytes = read_response_bytes_limited(response, max_bytes).await?;
        Ok((status, response_headers, decode_bytes(&bytes)))
    }

    pub(crate) async fn request_html(&self, url: &str, body: Option<Vec<u8>>, headers: &HeaderMap, timeout: Duration, max_bytes: usize) -> Result<(String, String), NetworkError> {
        let parsed = self.validate_initial_target(url)?;
        let method = if body.is_some() { reqwest::Method::POST } else { reqwest::Method::GET };
        let mut request = self.client.request(method, parsed).headers(headers.clone()).timeout(timeout);
        if let Some(body) = body { request = request.body(body); }
        let response = request.send().await?;
        let base_url = response.url().to_string();
        let html = read_html_response(response, &base_url, Some(max_bytes)).await?;
        Ok((html, base_url))
    }
}

pub(crate) async fn read_response_bytes_limited(
    mut res: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, NetworkError> {
    if res.content_length().is_some_and(|length| length > max_bytes as u64) {
        return Err(NetworkError::ResponseTooLarge);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await? {
        if bytes.len() + chunk.len() > max_bytes {
            return Err(NetworkError::ResponseTooLarge);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub(crate) async fn fetch_public_text_limited(
    client: &Client,
    raw_url: &str,
    max_bytes: usize,
    referer: Option<&str>,
) -> Result<String, String> {
    let parsed = url::Url::parse(raw_url).map_err(|e| format!("URL 格式错误: {e}"))?;
    validate_public_url(&parsed)?;
    let mut req = client.get(parsed).header(USER_AGENT, DEFAULT_USER_AGENT);
    if let Some(ref_url) = referer {
        req = req.header("Referer", ref_url);
    }
    let resp = req.send().await.map_err(|e| format!("网络请求失败: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("站点返回异常 HTTP {}", status.as_u16()));
    }
    let bytes = read_response_bytes_limited(resp, max_bytes).await.map_err(|e| e.to_string())?;
    Ok(decode_bytes(&bytes))
}

async fn read_html_response(res: reqwest::Response, url: &str, max_bytes: Option<usize>) -> Result<String, NetworkError> {
    let status = res.status();
    let bytes = if let Some(limit) = max_bytes {
        read_response_bytes_limited(res, limit).await?
    } else {
        res.bytes().await?.to_vec()
    };
    let html = decode_bytes(&bytes);
    if is_shield_detected(&html) {
        return Err(NetworkError::AntiBotBlocked(format!("站点 [{}] 触发防护质询 (检测到 Cloudflare/WAF 拦截)", url)));
    }
    if !status.is_success() {
        return Err(NetworkError::HttpStatus(status.as_u16(), format!("站点 [{}] 请求异常，HTTP 状态码: {}", url, status)));
    }
    Ok(html)
}

/// 识别是否属于 Cloudflare 5s 盾、人机验证等防护拦截页
fn is_shield_detected(content: &str) -> bool {
    // JSON规则/说明中的防护词不是HTML质询页；真实HTML防护和HTTP错误仍正常识别。
    let trimmed = content.trim().trim_start_matches('\u{feff}');
    if serde_json::from_str::<serde_json::Value>(trimmed).is_ok() {
        return false;
    }
    let lower = content.to_lowercase();
    lower.contains("cf-browser-verification")
        || lower.contains("challenge-platform")
        || lower.contains("cf-turnstile")
        || lower.contains("just a moment...")
        || lower.contains("checking your browser")
        || (content.len() < 16 * 1024 && lower.contains("安全验证") && (lower.contains("人机") || lower.contains("滑块") || lower.contains("captcha") || lower.contains("verify") || lower.contains("<title>安全验证")))
        || (lower.contains("waf") && lower.contains("blocked"))
}

/// 自动根据编码解出正确中文字符串 (支持 UTF-8, GBK, GB2312, GB18030)
fn decode_bytes(bytes: &[u8]) -> String {
    // 先尝试标准的 UTF-8
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }

    // 检测 HTML 内是否有 charset=gbk 或 gb2312
    let ascii_head: String = bytes.iter().take(2048).map(|&b| b as char).collect();
    let lower_head = ascii_head.to_lowercase();

    if lower_head.contains("gbk") || lower_head.contains("gb2312") || lower_head.contains("gb18030") {
        let (cow, _, _) = encoding_rs::GB18030.decode(bytes);
        return cow.into_owned();
    }

    // 默认回退使用 GB18030 解码中文网页
    let (cow, _, _) = encoding_rs::GB18030.decode(bytes);
    cow.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shield_detection() {
        assert!(is_shield_detected("<html><title>Just a moment...</title><body>challenge-platform</body></html>"));
        assert!(is_shield_detected("<div class='cf-turnstile'></div>"));
        assert!(!is_shield_detected("<html><body><h1>第一章 破晓</h1><p>正文内容...</p></body></html>"));
        let long_novel = format!("<html><body><p>他说需要进行安全验证。</p>{}</body></html>", "正文段落。".repeat(2000));
        assert!(!is_shield_detected(&long_novel));
    }

    #[test]
    fn test_valid_json_with_protection_words_is_not_a_challenge_page() {
        let sources = serde_json::json!([{
            "bookSourceName": "正常书源",
            "bookSourceUrl": "https://source.test",
            "ruleContent": { "content": "<js>检查安全验证及challenge-platform</js>" },
            "bookSourceComment": "Cloudflare cf-turnstile / WAF blocked"
        }]).to_string();
        assert!(!is_shield_detected(&sources));
        assert!(!is_shield_detected(&format!(" \u{feff}{{\"bookSources\":{sources}}}\n")));
        assert!(is_shield_detected("<html><body>安全验证 challenge-platform</body></html>"));
    }

    #[test]
    fn test_decode_bytes() {
        let text = "你好，世界";
        let (gbk_bytes, _, _) = encoding_rs::GBK.encode(text);
        let decoded = decode_bytes(&gbk_bytes);
        assert_eq!(decoded, text);
    }

    #[test]
    fn core_target_allows_public_but_blocks_private_cross_origin() {
        let source = url::Url::parse("https://source.test").unwrap();
        assert!(validate_core_target(&source, "https://api.example.com/x").is_ok());
        assert!(validate_core_target(&source, "http://127.0.0.1/x").is_err());
        let local = url::Url::parse("http://127.0.0.1:8080").unwrap();
        assert!(validate_core_target(&local, "http://127.0.0.1:8080/x").is_ok());
    }

    #[tokio::test]
    async fn test_script_http_rejects_redirects_and_oversized_responses() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            for response in [
                "HTTP/1.1 302 Found\r\nLocation: https://other.test/private\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                "HTTP/1.1 200 OK\r\nContent-Length: 20\r\nConnection: close\r\n\r\n01234567890123456789",
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n14\r\n01234567890123456789\r\n0\r\n\r\n",
                "HTTP/1.1 503 Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            ] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buffer = [0; 4096];
                assert!(socket.read(&mut buffer).await.unwrap() > 0);
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let client = NetworkClient::new().unwrap();
        let headers = HeaderMap::new();
        let get = || client.get_script_html(&origin, &headers, Duration::from_secs(2), 10);
        assert!(matches!(get().await, Err(NetworkError::HttpStatus(302, _))));
        assert!(matches!(get().await, Err(NetworkError::ResponseTooLarge)));
        assert!(matches!(get().await, Err(NetworkError::ResponseTooLarge)));
        assert!(matches!(get().await, Err(NetworkError::HttpStatus(503, _))));
        server.await.unwrap();
    }

    #[test]
    fn public_url_and_redirect_checks_block_private_targets_and_https_downgrade() {
        let https_prev = vec![url::Url::parse("https://source.test/api").unwrap()];
        let http_next = url::Url::parse("http://source.test/api").unwrap();
        assert!(check_public_redirect(&http_next, &https_prev).is_err());

        let http_prev = vec![url::Url::parse("http://source.test/api").unwrap()];
        let https_next = url::Url::parse("https://source.test/api").unwrap();
        assert!(check_public_redirect(&https_next, &http_prev).is_ok());

        for bad in [
            "http://127.0.0.1:8080/",
            "http://169.254.169.254/latest/meta-data",
            "http://localhost/admin",
            "https://user:pass@example.com/",
            "file:///C:/Windows/win.ini",
        ] {
            let parsed = url::Url::parse(bad).unwrap();
            assert!(validate_public_url(&parsed).is_err(), "应当拦截不安全地址: {bad}");
            assert!(check_public_redirect(&parsed, &http_prev).is_err(), "应当拦截不安全跳转: {bad}");
        }

        // Clash 等本机代理的 fake-ip 落在 RFC 2544 段，直连由 TUN 转发，不能当作内网拦截。
        assert!(!is_private_ip("198.18.0.212".parse().unwrap()));
        assert!(!is_private_ip("198.19.0.1".parse().unwrap()));
        assert!(is_private_ip("10.0.0.1".parse().unwrap()));
    }

    #[tokio::test]
    async fn mock_dns_resolver_blocks_private_resolution_before_connect() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = hits.clone();
        let trap = tokio::spawn(async move {
            while let Ok(_) = listener.accept().await {
                hits_clone.fetch_add(1, Ordering::Relaxed);
            }
        });

        let resolver = PublicOnlyDnsResolver::with_lookup(move |_| async move {
            Ok(vec![addr])
        });
        let client = build_public_client_with_resolver(Duration::from_secs(2), false, Arc::new(resolver)).unwrap();
        let err = client
            .get(format!("http://rebind.example.test:{}/secret", addr.port()))
            .send()
            .await
            .unwrap_err();
        assert!(!err.to_string().is_empty());
        assert_eq!(hits.load(Ordering::Relaxed), 0, "私网解析必须在建连前被拦截");
        trap.abort();
    }

    #[tokio::test]
    async fn public_redirect_policy_aborts_redirect_to_loopback_and_enforces_streaming_size_limit() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let trap_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let trap_addr = trap_listener.local_addr().unwrap();
        let trap_hits = Arc::new(AtomicUsize::new(0));
        let trap_hits_clone = trap_hits.clone();
        let trap = tokio::spawn(async move {
            while let Ok(_) = trap_listener.accept().await {
                trap_hits_clone.fetch_add(1, Ordering::Relaxed);
            }
        });

        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let server_origin = format!("http://{}", server.local_addr().unwrap());
        let redirect_body = format!(
            "HTTP/1.1 302 Found\r\nLocation: http://{}/internal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            trap_addr
        );
        let chunked_oversized =
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n14\r\n01234567890123456789\r\n0\r\n\r\n";

        let server_task = tokio::spawn(async move {
            for response in [redirect_body, chunked_oversized.to_string()] {
                let (mut socket, _) = server.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                assert!(socket.read(&mut buf).await.unwrap() > 0);
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });

        let redirect_client = Client::builder()
            .timeout(Duration::from_secs(2))
            .redirect(public_redirect_policy(5))
            .build()
            .unwrap();
        assert!(redirect_client.get(&server_origin).send().await.is_err());
        assert_eq!(trap_hits.load(Ordering::Relaxed), 0, "跳转到内网 IP 不得真正发起建连");

        let resp = redirect_client.get(&server_origin).send().await.unwrap();
        assert!(matches!(
            read_response_bytes_limited(resp, 10).await,
            Err(NetworkError::ResponseTooLarge)
        ));

        trap.abort();
        server_task.await.unwrap();
    }

    #[tokio::test]
    async fn request_core_rejects_https_to_http_downgrade_and_public_only_client_blocks_private_targets() {
        let default_client = NetworkClient::new().unwrap();
        assert!(!default_client.is_public_only());
        let https_url = url::Url::parse("https://source.test/page").unwrap();
        let http_downgrade = url::Url::parse("http://source.test/plain").unwrap();
        assert!(default_client.validate_hop(&https_url, &https_url, &http_downgrade).is_err());

        let http_url = url::Url::parse("http://source.test/page").unwrap();
        let https_upgrade = url::Url::parse("https://source.test/secure").unwrap();
        assert!(default_client.validate_hop(&http_url, &http_url, &https_upgrade).is_ok());

        let local_source = url::Url::parse("http://127.0.0.1:8080/book").unwrap();
        let public_client = NetworkClient::new_public_only().unwrap();
        assert!(public_client.is_public_only());
        // 即使“同源”，候选验证用的仅公网客户端也必须阻止回环/内网地址及跳转到内网
        assert!(matches!(
            public_client.request_core("http://127.0.0.1:8080/book", None, &HeaderMap::new(), true).await,
            Err(NetworkError::UnsafeRedirect(_))
        ));
        assert!(public_client.validate_hop(&http_url, &http_url, &local_source).is_err());

        // 验证仅公网客户端的 DNS 解析同样在 request_core 建连前拦截解析到私网 IP 的公开域名
        let trap_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let trap_addr = trap_listener.local_addr().unwrap();
        let rebind_client = NetworkClient::new_public_only_with_resolver(Arc::new(
            PublicOnlyDnsResolver::with_lookup(move |_| async move { Ok(vec![trap_addr]) }),
        )).unwrap();
        assert!(
            rebind_client
                .request_core(&format!("http://rebind-core.example.test:{}/search", trap_addr.port()), None, &HeaderMap::new(), true)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn public_only_client_blocks_initial_private_targets_before_connect_across_all_methods() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let accepted = Arc::new(AtomicUsize::new(0));
        let accepted_task = accepted.clone();
        let server = tokio::spawn(async move {
            while let Ok((_socket, _)) = listener.accept().await {
                accepted_task.fetch_add(1, Ordering::SeqCst);
            }
        });

        let public_client = NetworkClient::new_public_only().unwrap();
        let url = format!("http://127.0.0.1:{}/search", addr.port());
        let headers = HeaderMap::new();
        let timeout = Duration::from_secs(2);

        assert!(matches!(public_client.request_html(&url, None, &headers, timeout, 1024).await, Err(NetworkError::UnsafeRedirect(_))));
        assert!(matches!(public_client.get_html(&url, None).await, Err(NetworkError::UnsafeRedirect(_))));
        assert!(matches!(public_client.post_html(&url, b"q=1".to_vec(), None).await, Err(NetworkError::UnsafeRedirect(_))));
        assert!(matches!(public_client.get_script_html(&url, &headers, timeout, 1024).await, Err(NetworkError::UnsafeRedirect(_))));

        tokio::time::sleep(Duration::from_millis(20)).await;
        assert_eq!(accepted.load(Ordering::SeqCst), 0, "仅公网客户端不得对内网地址发起实际 TCP 连接");
        server.abort();
    }
}
