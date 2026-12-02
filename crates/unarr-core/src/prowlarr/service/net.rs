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

    /// The FlareSolverr proxy whose tags meet the indexer's
    /// (`IndexerHttpClient.GetProxies`): an indexer with no tags has none;
    /// an indexer not saved yet (a test of a new one) takes any.
    async fn solver_for(&self, ctx: &ProxyContext) -> Option<Solver> {
        if ctx.indexer_id > 0 && ctx.tags.is_empty() {
            return None;
        }
        let proxies = self
            .db
            .call(|c| store::providers::list_providers(c, ProviderKind::IndexerProxy))
            .await
            .ok()?;
        let solvers: Vec<_> = proxies
            .iter()
            .filter(|p| p.implementation == "FlareSolverr")
            .collect();
        let chosen = solvers
            .iter()
            .find(|p| p.tags.iter().any(|t| ctx.tags.contains(t)))
            .or_else(|| (ctx.indexer_id == 0).then(|| solvers.first()).flatten())?;
        Some(Solver {
            host: chosen.settings["host"].as_str().unwrap_or("").to_string(),
            request_timeout: chosen.settings["requestTimeout"].as_i64().unwrap_or(60),
        })
    }

    /// `IndexerHttpClient.ExecuteProxiedAsync`.
    pub(crate) async fn execute_proxied(
        &self,
        mut request: Request,
        ctx: &ProxyContext,
    ) -> Result<Response, FetchError> {
        let Some(solver) = self.solver_for(ctx).await else {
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
        let mut again = response.request.clone();
        let solution = self.solve(&solver, &again).await?;
        self.solver_agents
            .lock()
            .recover()
            .insert(host, solution.1.clone());
        again.set_header("User-Agent", Some(&solution.1));
        for (name, value) in solution.0 {
            again.cookies.retain(|(n, _)| *n != name);
            again.cookies.push((name, Some(value)));
        }
        self.execute(again, ctx.rate_limit).await
    }

    /// The solver's cookies and user agent for a request.
    async fn solve(
        &self,
        solver: &Solver,
        request: &Request,
    ) -> Result<(Vec<(String, String)>, String), FetchError> {
        let failed = |m: String| FetchError::Unreadable(m);
        let max_timeout = solver.request_timeout * 1000;
        let body = match request.method {
            Method::Get => json!({"cmd": "request.get", "url": request.url, "maxTimeout": max_timeout}),
            Method::Post => {
                let content_type = request.body.as_ref().map(|(c, _)| c.clone()).unwrap_or_default();
                let lower = content_type.to_lowercase();
                if lower.contains("application/x-www-form-urlencoded") {
                    json!({
                        "cmd": "request.post",
                        "url": request.url,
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
