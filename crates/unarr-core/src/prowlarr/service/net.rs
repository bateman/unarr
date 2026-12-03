//! The engine's way out (`HttpClient.ExecuteAsync` and
//! `IndexerHttpClient.ExecuteProxiedAsync`): one request at a time, its
//! own cookies, redirects followed when asked, and the indexer proxy of
//! its tags. FlareSolverr is the one proxy of this milestone: the request
//! is tried as it is, and only an answer that Cloudflare guards is handed
//! to the solver, whose cookies and user agent the request is sent again
//! with; the user agent is kept per host for the next requests.

use std::time::{Duration as StdDuration, Instant};

use serde_json::{json, Value};

use super::{transport_error, Answer, AnswerError, FetchError, Service};
use crate::model::ProviderKind;
use crate::prowlarr::cardigann::http::{response_cookies, Method, Request, Response};
use crate::store;
use crate::sync::Recover;

const MAX_REDIRECTS: usize = 5;

/// What an indexer's requests need to pick their proxy.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProxyContext {
    pub indexer_id: i64,
    pub tags: Vec<i64>,
    /// The `RateLimit` of the indexer.
    pub rate_limit: StdDuration,
}

/// A FlareSolverr proxy (`FlareSolverrSettings`).
#[derive(Debug, Clone, PartialEq)]
struct Solver {
    host: String,
    request_timeout: i64,
}

/// `CloudFlareDetectionService.IsCloudflareProtected`.
pub fn is_cloudflare_protected(response: &Response) -> bool {
    const NAMES: [&str; 3] = ["cloudflare", "cloudflare-nginx", "ddos-guard"];
    if !response
        .headers_named("Server")
        .any(|v| NAMES.contains(&v.to_ascii_lowercase().as_str()))
    {
        return false;
    }
    if matches!(response.status, 503 | 403) {
        let html = response.content();
        if html.contains("<title>Just a moment...</title>")
            || html.contains("<title>Access denied</title>")
            || html.contains("<title>Attention Required! | Cloudflare</title>")
            || html.trim() == "error code: 1020"
            || html.to_ascii_lowercase().contains("<title>ddos-guard</title>")
        {
            return true;
        }
    }
    response.header("Vary") == Some("Accept-Encoding,User-Agent")
        && response
            .header("Content-Encoding")
            .is_none_or(|v| v.trim().is_empty())
        && response.content().to_lowercase().contains("ddos")
}

/// The answer as the history and the errors keep it.
pub(crate) fn answer_of(response: &Response) -> Answer {
    Answer {
        url: response.request.url.clone(),
        status: response.status,
        elapsed_ms: response.elapsed_ms,
        content_type: response.content_type().map(str::to_string),
        retry_after: response
            .header("Retry-After")
            .and_then(super::retry_after_seconds),
        body: response.content(),
    }
}

impl Service {
    /// `target`, also for the `.invalid` hosts the tests give the proxies.
    fn target_any(&self, url: &str) -> String {
        let Some(base) = self.upstream.read().recover().clone() else {
            return url.to_string();
        };
        let Ok(parsed) = reqwest::Url::parse(url) else {
            return url.to_string();
        };
        let host = parsed.host_str().unwrap_or("");
        if host == "127.0.0.1" || host == "localhost" || host == "::1" {
            return url.to_string();
        }
        // The mock is addressed by the host alone, as its proxy side sees it.
        let query = parsed.query().map(|q| format!("?{q}")).unwrap_or_default();
        format!("{base}/{host}{}{query}", parsed.path())
    }

    /// One exchange, no redirect followed.
    async fn send_once(
        &self,
        request: &Request,
        minimum: StdDuration,
        any_host: bool,
    ) -> Result<Response, FetchError> {
        self.wait_turn_at_least(&request.url, minimum).await;
        let started = Instant::now();
        let target = if any_host {
            self.target_any(&request.url)
        } else {
            self.target(&request.url)
        };
        let mut builder = match request.method {
            Method::Get => self.no_redirect.get(&target),
            Method::Post => self.no_redirect.post(&target),
        };
        for (name, value) in &request.headers {
            // A body carries its own content type, as .NET's content
            // headers do: one `Content-Type` goes.
            if request.body.is_some() && name.eq_ignore_ascii_case("content-type") {
                continue;
            }
            builder = builder.header(name.as_str(), value.as_str());
        }
        if let Some(cookie) = request.cookie_header() {
            builder = builder.header(reqwest::header::COOKIE, cookie);
        }
        if let Some((content_type, body)) = &request.body {
            builder = builder
                .header(reqwest::header::CONTENT_TYPE, content_type.as_str())
                .body(body.clone());
        }
        if let Some(t) = request.timeout {
            builder = builder.timeout(t);
        }
        let response = builder
            .send()
            .await
            .map_err(|e| transport_error(&e, &request.url))?;
        let status = response.status().as_u16();
        let headers: Vec<(String, String)> = response
            .headers()
            .iter()
            .filter_map(|(k, v)| v.to_str().ok().map(|v| (k.as_str().to_string(), v.to_string())))
            .collect();
        let data = crate::http::read_body(response, crate::http::MAX_RESPONSE_BYTES)
            .await
            .map_err(|e| match e {
                crate::http::BodyError::Transport(e) => transport_error(&e, &request.url),
                other => FetchError::Unreadable(other.to_string()),
            })?;
        let set_cookies: Vec<String> = headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
            .map(|(_, v)| v.clone())
            .collect();
        let cookies = response_cookies(request, &set_cookies, chrono::Utc::now());
        Ok(Response {
            request: request.clone(),
            status,
            headers,
            cookies,
            data,
            elapsed_ms: started.elapsed().as_millis() as i64,
        })
    }

    /// `HttpClient.ExecuteAsync`: the redirects followed when the request
    /// allows it (a `POST` becoming a `GET` on 300, 301, 302 and 303), each
    /// carrying the cookies the last answer left; an error status refused
    /// unless the request suppresses it.
    pub(crate) async fn execute(
        &self,
        request: Request,
        minimum: StdDuration,
    ) -> Result<Response, FetchError> {
        self.execute_on(request, minimum, false).await
    }

    async fn execute_on(
        &self,
        mut request: Request,
        minimum: StdDuration,
        any_host: bool,
    ) -> Result<Response, FetchError> {
        let mut response = self.send_once(&request, minimum, any_host).await?;
        if request.allow_auto_redirect && response.has_redirect() {
            let mut chain = vec![request.url.clone()];
            let mut gathered: Vec<(String, String)> = Vec::new();
            loop {
                let next = response.redirect_url();
                request.url = next.clone();
                chain.push(next);
                if chain.len() > MAX_REDIRECTS {
                    return Err(FetchError::Unreadable(format!(
                        "Too many automatic redirections were attempted for {}",
                        chain.join(" -> ")
                    )));
                }
                let force_get = match response.status {
                    300..=302 => request.method == Method::Post,
                    303 => request.method != Method::Get,
                    _ => false,
                };
                if force_get {
                    request.method = Method::Get;
                    request.body = None;
                }
                for (k, v) in &response.cookies {
                    if let Some(slot) = gathered.iter_mut().find(|(n, _)| n == k) {
                        slot.1 = v.clone();
                    } else {
                        gathered.push((k.clone(), v.clone()));
                    }
                }
                request.cookies = response
                    .cookies
                    .iter()
                    .map(|(k, v)| (k.clone(), Some(v.clone())))
                    .collect();
                response = self.send_once(&request, minimum, any_host).await?;
                // `response.Cookies.Add(responseCookies)`.
                for (k, v) in &gathered {
                    if !response.cookies.iter().any(|(n, _)| n == k) {
                        response.cookies.push((k.clone(), v.clone()));
                    }
                }
                if !response.has_redirect() {
                    break;
                }
            }
        }
        if !request.suppress_http_error && response.has_http_error() {
            let kind = if response.status == 429 {
                AnswerError::TooManyRequests
            } else if response.has_server_error() {
                AnswerError::Server
            } else {
                AnswerError::UnexpectedStatus
            };
            return Err(FetchError::Answered(Box::new(answer_of(&response)), kind));
        }
        Ok(response)
    }

    /// The proxies whose tags meet the indexer's
    /// (`IndexerHttpClient.GetProxies`): an indexer with no tags has none;
    /// an indexer not saved yet (a test of a new one) takes any
    /// FlareSolverr. FlareSolverr is the one this milestone applies; an
    /// HTTP or SOCKS proxy (5e) refuses the request rather than letting it
    /// leave from the machine's own address.
    async fn solver_for(&self, ctx: &ProxyContext) -> Result<Option<Solver>, FetchError> {
        if ctx.indexer_id > 0 && ctx.tags.is_empty() {
            return Ok(None);
        }
        let proxies = self
            .db
            .call(|c| store::providers::list_providers(c, ProviderKind::IndexerProxy))
            .await
            .map_err(|e| FetchError::Transport(e.to_string()))?;
        let tagged = |p: &&crate::model::Provider| p.tags.iter().any(|t| ctx.tags.contains(t));
        if let Some(other) = proxies
            .iter()
            .filter(tagged)
            .find(|p| p.implementation != "FlareSolverr")
        {
            return Err(FetchError::Transport(format!(
                "Indexer proxy '{}' ({}) is not supported yet: the request was not sent",
                other.name, other.implementation
            )));
        }
        let solvers: Vec<_> = proxies
            .iter()
            .filter(|p| p.implementation == "FlareSolverr")
            .collect();
        let chosen = solvers
            .iter()
            .find(|p| tagged(p))
            .or_else(|| (ctx.indexer_id == 0).then(|| solvers.first()).flatten());
        Ok(chosen.map(|chosen| Solver {
            host: chosen.settings["host"].as_str().unwrap_or("").to_string(),
            request_timeout: chosen.settings["requestTimeout"].as_i64().unwrap_or(60),
        }))
    }

    /// `IndexerHttpClient.ExecuteProxiedAsync`.
    pub(crate) async fn execute_proxied(
        &self,
        mut request: Request,
        ctx: &ProxyContext,
    ) -> Result<Response, FetchError> {
        let Some(solver) = self.solver_for(ctx).await? else {
            return self.execute(request, ctx.rate_limit).await;
        };
        // PreRequest: tried as it is, its errors kept; the solved user
        // agent of the host when the request has none.
        request.suppress_http_error = true;
        let host = request.host();
        if request.header("User-Agent").is_none_or(|ua| ua.trim().is_empty()) {
            if let Some(ua) = self.solver_agents.lock().recover().get(&host).cloned() {
                request.set_header("User-Agent", Some(&ua));
            }
        }
        let response = self.execute(request, ctx.rate_limit).await?;
        if !is_cloudflare_protected(&response) {
            return Ok(response);
        }
        // PostResponse: solved, then sent again with the solution.
        // Kept under the host the answer came from, after any redirect.
        let mut again = response.request.clone();
        let solution = self.solve(&solver, &again).await?;
        self.solver_agents
            .lock()
            .recover()
            .insert(again.host(), solution.1.clone());
        again.set_header("User-Agent", Some(&solution.1));
        for (name, value) in solution.0 {
            again.cookies.retain(|(n, _)| *n != name);
            again.cookies.push((name, Some(value)));
        }
        self.execute(again, ctx.rate_limit).await
    }

    /// `HttpIndexerBase.ExecuteRequestAsync`'s retry: an answer of 5xx or
    /// 408 asked again twice, after the indexer's rate limit, then twice
    /// that (the service's limit caps the wait, so the tests' zero is
    /// none).
    pub(crate) async fn execute_with_retries(
        &self,
        request: &Request,
        ctx: &ProxyContext,
    ) -> Result<Response, FetchError> {
        let mut response = self.execute_proxied(request.clone(), ctx).await?;
        for attempt in 0..2u32 {
            if !(response.has_server_error() || response.status == 408) {
                break;
            }
            let interval = *self.rate_limit.read().recover();
            tokio::time::sleep(interval.min(ctx.rate_limit) * 2u32.pow(attempt)).await;
            response = self.execute_proxied(request.clone(), ctx).await?;
        }
        Ok(response)
    }

    /// The solver's cookies and user agent for a request.
    async fn solve(
        &self,
        solver: &Solver,
        request: &Request,
    ) -> Result<(Vec<(String, String)>, String), FetchError> {
        let failed = |m: String| FetchError::Unreadable(m);
        let max_timeout = solver.request_timeout * 1000;
        // The general proxy, whose address the clearance is bound to; its
        // fields left out when unset, as the original's serializer does.
        let outbound = self
            .db
            .call(|c| crate::outbound::Outbound::load(c))
            .await
            .unwrap_or_default();
        let mut proxy = serde_json::Map::new();
        if let Some((url, username, password)) = outbound.proxy.as_ref().map(|p| p.solver_fields()) {
            proxy.insert("url".into(), Value::String(url));
            if let Some(u) = username {
                proxy.insert("username".into(), Value::String(u));
            }
            if let Some(p) = password {
                proxy.insert("password".into(), Value::String(p));
            }
        }
        let proxy = Value::Object(proxy);
        let body = match request.method {
            Method::Get => {
                json!({"cmd": "request.get", "url": request.url, "proxy": proxy, "maxTimeout": max_timeout})
            }
            Method::Post => {
                let content_type = request.body.as_ref().map(|(c, _)| c.clone()).unwrap_or_default();
                let lower = content_type.to_lowercase();
                if lower.contains("application/x-www-form-urlencoded") {
                    json!({
                        "cmd": "request.post",
                        "url": request.url,
                        "proxy": proxy,
                        "postData": request.content().unwrap_or_default(),
                        "headers": {"contentType": content_type},
                        "maxTimeout": max_timeout,
                    })
                } else if lower.contains("multipart/form-data") || lower.contains("text/html") {
                    return Err(failed(format!("Unimplemented POST Content-Type: {content_type}")));
                } else {
                    return Err(failed(format!("Unsupported POST Content-Type: {content_type}")));
                }
            }
        };
        tracing::debug!(
            "Cloudflare Detected, Applying FlareSolverr Proxy to request {}",
            crate::http::redact(&request.url)
        );
        let mut call = Request::new(Method::Post, format!("{}/v1", solver.host.trim_end_matches('/')));
        call.allow_auto_redirect = true;
        call.suppress_http_error = true;
        call.set_header("Accept", Some("application/json"));
        call.body = Some(("application/json".into(), body.to_string().into_bytes()));
        call.timeout = Some(StdDuration::from_secs((solver.request_timeout + 5).max(1) as u64));
        let answer = self.execute_on(call, StdDuration::ZERO, true).await?;
        if answer.status != 200 && answer.status != 500 {
            return Err(failed(format!(
                "HTTP StatusCode not 200 or 500. Status is :{}",
                crate::indexers::reason_phrase(answer.status).replace(' ', "")
            )));
        }
        let parsed: Value = serde_json::from_slice(&answer.data).unwrap_or(Value::Null);
        let solution = &parsed["solution"];
        let cookies: Vec<(String, String)> = solution["cookies"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|c| {
                        Some((
                            c["name"].as_str()?.to_string(),
                            c["value"].as_str().unwrap_or("").to_string(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if cookies.is_empty() {
            return Err(failed("Empty cookies returned by FlareSolverr.".into()));
        }
        Ok((cookies, solution["userAgent"].as_str().unwrap_or("").to_string()))
    }
}

#[cfg(test)]
mod tests {
    //! The proxies against a local stand-in: a page Cloudflare guards, a
    //! hop to another host, and a solver whose answer the test picks.

    use std::sync::{Arc, Mutex};

    use axum::extract::State;
    use axum::http::{header, HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Response as AxumResponse};
    use axum::routing::{get, post};
    use axum::Router;
    use serde_json::{json, Value};

    use super::*;
    use crate::model::Provider;
    use crate::{Db, Personality};

    const CHALLENGE: &str = "<html><head><title>Just a moment...</title></head></html>";

    #[derive(Default)]
    struct Stand {
        /// The solver's answer: 200 with cookies, 200 without, or this status.
        solver_status: Mutex<u16>,
        solver_empty: Mutex<bool>,
        solver_bodies: Mutex<Vec<Value>>,
        guarded_hits: Mutex<usize>,
        port: Mutex<u16>,
    }

    async fn guarded(State(s): State<Arc<Stand>>, headers: HeaderMap) -> AxumResponse {
        *s.guarded_hits.lock().unwrap() += 1;
        let cookie = headers
            .get(header::COOKIE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        let ua = headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if cookie.contains("cf_clearance=solved") && ua == "Solved/1.0" {
            return "the page".into_response();
        }
        (
            StatusCode::SERVICE_UNAVAILABLE,
            [
                (header::SERVER, "cloudflare"),
                (header::CONTENT_TYPE, "text/html"),
            ],
            CHALLENGE,
        )
            .into_response()
    }

    async fn hop(State(s): State<Arc<Stand>>) -> AxumResponse {
        let port = *s.port.lock().unwrap();
        (
            StatusCode::FOUND,
            [(header::LOCATION, format!("http://localhost:{port}/guarded"))],
        )
            .into_response()
    }

    async fn echo(headers: HeaderMap) -> String {
        headers
            .get(header::COOKIE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string()
    }

    async fn hop_echo(State(s): State<Arc<Stand>>) -> AxumResponse {
        let port = *s.port.lock().unwrap();
        (
            StatusCode::FOUND,
            [(header::LOCATION, format!("http://localhost:{port}/echo"))],
        )
            .into_response()
    }

    async fn solver(State(s): State<Arc<Stand>>, body: String) -> AxumResponse {
        s.solver_bodies
            .lock()
            .unwrap()
            .push(serde_json::from_str(&body).unwrap_or(Value::Null));
        let status = *s.solver_status.lock().unwrap();
        if status != 200 {
            return StatusCode::from_u16(status).unwrap().into_response();
        }
        let cookies = if *s.solver_empty.lock().unwrap() {
            json!([])
        } else {
            json!([{"name": "cf_clearance", "value": "solved"}])
        };
        axum::Json(json!({
            "status": "ok",
            "solution": {"cookies": cookies, "userAgent": "Solved/1.0"},
        }))
        .into_response()
    }

    async fn setup() -> (Service, Arc<Stand>, String) {
        let stand = Arc::new(Stand::default());
        *stand.solver_status.lock().unwrap() = 200;
        let app = Router::new()
            .route("/guarded", get(guarded).post(guarded))
            .route("/hop", get(hop))
            .route("/echo", get(echo))
            .route("/hop-echo", get(hop_echo))
            .route("/v1", post(solver))
            .with_state(stand.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        *stand.port.lock().unwrap() = address.port();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let db = Db::open_in_memory_for(Personality::Prowlarr).unwrap();
        let http = crate::http::Clients::new(Personality::Prowlarr);
        let service = Service::new(db, http.client, http.no_redirect);
        service.set_rate_limit(StdDuration::ZERO);
        (service, stand, format!("http://{address}"))
    }

    async fn add_proxy(service: &Service, id: i64, implementation: &str, base: &str, tags: Vec<i64>) {
        let p = Provider {
            kind: ProviderKind::IndexerProxy,
            id,
            name: format!("{implementation} {id}"),
            implementation: implementation.into(),
            config_contract: format!("{implementation}Settings"),
            settings: json!({"host": base, "requestTimeout": 5}),
            tags,
            attributes: json!({}),
        };
        service
            .db
            .call(move |c| store::providers::insert_provider(c, &p))
            .await
            .unwrap();
    }

    fn ctx(tags: Vec<i64>) -> ProxyContext {
        ProxyContext {
            indexer_id: 7,
            tags,
            rate_limit: StdDuration::ZERO,
        }
    }

    #[tokio::test]
    async fn an_http_or_socks_proxy_refuses_the_request_instead_of_sending_it_direct() {
        let (service, stand, base) = setup().await;
        add_proxy(&service, 1, "Socks5", "127.0.0.1", vec![3]).await;
        add_proxy(&service, 2, "FlareSolverr", &base, vec![3]).await;
        let request = Request::new(Method::Get, format!("{base}/guarded"));
        let err = service.execute_proxied(request, &ctx(vec![3])).await.unwrap_err();
        let FetchError::Transport(message) = err else {
            panic!("a transport error, not {err:?}");
        };
        assert!(
            message.contains("'Socks5 1' (Socks5) is not supported yet"),
            "{message}"
        );
        assert_eq!(*stand.guarded_hits.lock().unwrap(), 0, "nothing left the machine");
        // A proxy of other tags is not the indexer's.
        let request = Request::new(Method::Get, format!("{base}/guarded"));
        let err = service.execute_proxied(request, &ctx(vec![4])).await.unwrap_err();
        assert!(
            matches!(err, FetchError::Answered(_, AnswerError::Server)),
            "{err:?}"
        );
        assert_eq!(*stand.guarded_hits.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn a_guarded_get_is_solved_with_the_general_proxy_and_sent_again() {
        let (service, stand, base) = setup().await;
        add_proxy(&service, 1, "FlareSolverr", &base, vec![3]).await;
        let request = Request::new(Method::Get, format!("{base}/guarded"));
        let answer = service.execute_proxied(request, &ctx(vec![3])).await.unwrap();
        assert_eq!(answer.content(), "the page");
        // No general proxy: the object without its fields.
        let sent = stand.solver_bodies.lock().unwrap()[0].clone();
        assert_eq!(sent["cmd"], "request.get");
        assert_eq!(sent["url"], format!("{base}/guarded"));
        assert_eq!(sent["maxTimeout"], 5000);
        assert_eq!(sent["proxy"], json!({}));

        service
            .db
            .call(|c| {
                for (k, v) in [
                    ("proxyenabled", "True"),
                    ("proxytype", "Socks5"),
                    ("proxyhostname", "proxy.example"),
                    ("proxyport", "1080"),
                    ("proxyusername", "user"),
                    ("proxypassword", ""),
                ] {
                    store::config::set_config(c, k, v)?;
                }
                Ok(())
            })
            .await
            .unwrap();
        // A fresh request (the user agent is cached by now, the cookie not).
        let request = Request::new(Method::Get, format!("{base}/guarded"));
        service.execute_proxied(request, &ctx(vec![3])).await.unwrap();
        let sent = stand.solver_bodies.lock().unwrap()[1].clone();
        assert_eq!(
            sent["proxy"],
            json!({"url": "socks5://proxy.example:1080", "username": "user"})
        );
    }

    #[tokio::test]
    async fn a_guarded_form_post_is_solved_as_a_post() {
        let (service, stand, base) = setup().await;
        add_proxy(&service, 1, "FlareSolverr", &base, vec![3]).await;
        let mut request = Request::new(Method::Post, format!("{base}/guarded"));
        request.set_form(&[("user".into(), "a b".into()), ("pass".into(), "x&y".into())]);
        let answer = service.execute_proxied(request, &ctx(vec![3])).await.unwrap();
        assert_eq!(answer.status, 200);
        let sent = stand.solver_bodies.lock().unwrap()[0].clone();
        assert_eq!(sent["cmd"], "request.post");
        assert_eq!(sent["postData"], "user=a+b&pass=x%26y");
        assert_eq!(
            sent["headers"]["contentType"],
            "application/x-www-form-urlencoded"
        );
    }

    #[tokio::test]
    async fn a_solver_without_cookies_or_with_another_status_fails_as_the_originals() {
        let (service, stand, base) = setup().await;
        add_proxy(&service, 1, "FlareSolverr", &base, vec![3]).await;
        *stand.solver_empty.lock().unwrap() = true;
        let request = Request::new(Method::Get, format!("{base}/guarded"));
        let err = service.execute_proxied(request, &ctx(vec![3])).await.unwrap_err();
        assert!(
            matches!(&err, FetchError::Unreadable(m) if m == "Empty cookies returned by FlareSolverr."),
            "{err:?}"
        );
        *stand.solver_status.lock().unwrap() = 502;
        let request = Request::new(Method::Get, format!("{base}/guarded"));
        let err = service.execute_proxied(request, &ctx(vec![3])).await.unwrap_err();
        assert!(
            matches!(&err, FetchError::Unreadable(m) if m == "HTTP StatusCode not 200 or 500. Status is :BadGateway"),
            "{err:?}"
        );
    }

    #[tokio::test]
    async fn the_solved_user_agent_is_kept_under_the_host_after_the_redirect() {
        let (service, _stand, base) = setup().await;
        add_proxy(&service, 1, "FlareSolverr", &base, vec![3]).await;
        let mut request = Request::new(Method::Get, format!("{base}/hop"));
        request.allow_auto_redirect = true;
        let answer = service.execute_proxied(request, &ctx(vec![3])).await.unwrap();
        assert_eq!(answer.content(), "the page");
        let agents = service.solver_agents.lock().unwrap().clone();
        assert_eq!(agents.get("localhost").map(String::as_str), Some("Solved/1.0"));
        assert!(!agents.contains_key("127.0.0.1"), "{agents:?}");
        // The next request to that host carries it.
        let port = base.rsplit(':').next().unwrap();
        let mut request = Request::new(Method::Get, format!("http://localhost:{port}/guarded"));
        request.set_cookie("cf_clearance", Some("solved".into()));
        let answer = service.execute(request.clone(), StdDuration::ZERO).await;
        assert!(answer.is_err(), "no user agent without the proxy");
        let answer = service.execute_proxied(request, &ctx(vec![3])).await.unwrap();
        assert_eq!(answer.content(), "the page");
    }

    #[tokio::test]
    async fn the_sites_cookies_go_to_its_host_and_subdomains_only() {
        let (service, _stand, base) = setup().await;
        let port = base.rsplit(':').next().unwrap().to_string();
        let mut request = Request::new(Method::Get, format!("{base}/echo"));
        request.set_cookie("session", Some("secret".into()));
        request.cookie_scope = Some("127.0.0.1".into());
        let answer = service.execute(request.clone(), StdDuration::ZERO).await.unwrap();
        assert_eq!(answer.content(), "session=secret");
        // A grab on another host carries no cookie...
        request.url = format!("http://localhost:{port}/echo");
        let answer = service.execute(request.clone(), StdDuration::ZERO).await.unwrap();
        assert_eq!(answer.content(), "");
        // ...nor does a redirect there.
        request.url = format!("{base}/hop-echo");
        request.allow_auto_redirect = true;
        let answer = service.execute(request, StdDuration::ZERO).await.unwrap();
        assert_eq!(answer.request.host(), "localhost");
        assert_eq!(answer.content(), "");
        // A subdomain of the site is the site.
        let mut sub = Request::new(Method::Get, "https://dl.tracker.example/x");
        sub.set_cookie("session", Some("secret".into()));
        sub.cookie_scope = Some("tracker.example".into());
        assert_eq!(sub.cookie_header().as_deref(), Some("session=secret"));
        sub.url = "https://eviltracker.example/x".into();
        assert_eq!(sub.cookie_header(), None);
    }
}
