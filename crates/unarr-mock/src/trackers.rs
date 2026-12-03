//! The trackers of the Prowlarr fixture (milestone 5c), as
//! `tests/fixtures/prowlarr/trackers/routes.json` describes them: the
//! same table the Python mock serves the recording from. A request comes
//! as `/<host>/<path>`. The hosts guarded by Cloudflare answer its
//! challenge unless the request carries the solver's cookie and user
//! agent; FlareSolverr itself is one more host of the table.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use axum::http::{header, HeaderMap, Method, StatusCode};
use serde_json::Value;

use crate::clients::Reply;

fn table(fixtures: &Path) -> Option<&'static Value> {
    static TABLE: OnceLock<Option<Value>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            let base = fixtures.join("prowlarr/trackers");
            let text = std::fs::read_to_string(base.join("routes.json")).ok()?;
            let mut table: Value = serde_json::from_str(&text).ok()?;
            // The files `include` lists: their routes and guarded hosts
            // after the table's own, in order.
            let included: Vec<String> = table["include"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            for name in included {
                let more: Value =
                    serde_json::from_str(&std::fs::read_to_string(base.join(&name)).ok()?).ok()?;
                for key in ["routes", "protected"] {
                    let extra = more[key].as_array().cloned().unwrap_or_default();
                    match table[key].as_array_mut() {
                        Some(list) => list.extend(extra),
                        None => table[key] = Value::Array(extra),
                    }
                }
            }
            Some(table)
        })
        .as_ref()
}

/// The hosts of the table.
pub fn hosts(fixtures: &Path) -> Vec<String> {
    let mut out: Vec<String> = table(fixtures)
        .and_then(|t| t["routes"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|r| r["host"].as_str().map(str::to_string))
        .collect();
    out.sort();
    out.dedup();
    out
}

fn leak(s: &str) -> &'static str {
    static SEEN: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut seen = SEEN.get_or_init(|| Mutex::new(HashSet::new())).lock().unwrap();
    if let Some(v) = seen.get(s) {
        return v;
    }
    let v: &'static str = Box::leak(s.to_string().into_boxed_str());
    seen.insert(v);
    v
}

/// `*` matches any run of characters, `/` included.
fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let mut rest = text;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            match rest.strip_prefix(part) {
                Some(r) => rest = r,
                None => return false,
            }
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            match rest.find(part) {
                Some(p) => rest = &rest[p + part.len()..],
                None => return false,
            }
        }
    }
    true
}

fn cookies(headers: &HeaderMap) -> BTreeMap<String, String> {
    let mut jar = BTreeMap::new();
    for value in headers.get_all(header::COOKIE) {
        for part in value.to_str().unwrap_or("").split(';') {
            let (k, v) = part.trim().split_once('=').unwrap_or((part.trim(), ""));
            if !k.is_empty() {
                jar.insert(k.to_string(), v.to_string());
            }
        }
    }
    jar
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => match u8::from_str_radix(&s[i + 1..i + 3], 16) {
                Ok(v) => {
                    out.push(v);
                    i += 2;
                }
                Err(_) => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A tracker's answer, `None` for a host the table does not hold.
pub fn handle(
    fixtures: &Path,
    method: &Method,
    path: &str,
    query: &BTreeMap<String, String>,
    headers: &HeaderMap,
    body: &[u8],
) -> Option<Reply> {
    let table = table(fixtures)?;
    let trimmed = path.trim_start_matches('/');
    let (host, rest) = trimmed.split_once('/').unwrap_or((trimmed, ""));
    let rest = format!("/{rest}");
    let routes = table["routes"].as_array()?;
    if !routes.iter().any(|r| r["host"] == host) {
        return None;
    }
    let base = fixtures.join("prowlarr/trackers");
    let jar = cookies(headers);
    let solver = &table["solver"];
    let guarded = table["protected"]
        .as_array()
        .is_some_and(|p| p.iter().any(|h| h == host));
    if guarded {
        let (name, value) = solver["cookie"]
            .as_str()
            .unwrap_or("")
            .split_once('=')
            .unwrap_or(("", ""));
        let agent = headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if jar.get(name).map(String::as_str) != Some(value)
            || agent != solver["userAgent"].as_str().unwrap_or("")
        {
            return Some(Reply {
                status: StatusCode::FORBIDDEN,
                body: std::fs::read(base.join("challenge.html")).unwrap_or_default(),
                content_type: "text/html; charset=UTF-8",
                headers: vec![("Server".into(), "cloudflare".into())],
                served: format!("tracker {host}: challenge"),
            });
        }
    }
    let form: BTreeMap<String, String> = if method == Method::POST
        && headers
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|c| c.contains("x-www-form-urlencoded"))
    {
        String::from_utf8_lossy(body)
            .split('&')
            .filter(|p| !p.is_empty())
            .map(|p| {
                let (k, v) = p.split_once('=').unwrap_or((p, ""));
                (decode(k), decode(v))
            })
            .collect()
    } else {
        BTreeMap::new()
    };
    let wanted = if method == Method::HEAD {
        "GET"
    } else {
        method.as_str()
    };
    for route in routes {
        if route["host"] != host || route["method"].as_str().unwrap_or("GET") != wanted {
            continue;
        }
        if !glob(route["path"].as_str().unwrap_or(""), &rest) {
            continue;
        }
        let subset = |key: &str, have: &BTreeMap<String, String>| {
            route[key].as_object().is_none_or(|m| {
                m.iter()
                    .all(|(k, v)| have.get(k).map(String::as_str) == v.as_str())
            })
        };
        if !subset("query", query) || !subset("form", &form) || !subset("cookies", &jar) {
            continue;
        }
        let header_ok = route["headers"].as_object().is_none_or(|m| {
            m.iter()
                .all(|(k, v)| headers.get(k.as_str()).and_then(|h| h.to_str().ok()) == v.as_str())
        });
        if !header_ok {
            continue;
        }
        if let Some(part) = route["bodyContains"].as_str() {
            if !String::from_utf8_lossy(body).contains(part) {
                continue;
            }
        }
        let status =
            StatusCode::from_u16(route["status"].as_u64().unwrap_or(200) as u16).unwrap_or(StatusCode::OK);
        let mut reply_headers: Vec<(String, String)> = Vec::new();
        if let Some(l) = route["location"].as_str() {
            reply_headers.push(("Location".into(), l.into()));
        }
        for c in route["setCookies"].as_array().into_iter().flatten() {
            if let Some(c) = c.as_str() {
                reply_headers.push(("Set-Cookie".into(), c.into()));
            }
        }
        let (body, content_type, served) = if route["torrent"].as_bool() == Some(true) {
            let name = rest
                .rsplit('/')
                .next()
                .unwrap_or("")
                .split('.')
                .next()
                .unwrap_or("")
                .to_uppercase();
            (
                crate::synth_torrent(&name),
                "application/x-bittorrent",
                "torrent".to_string(),
            )
        } else if let Some(file) = route["file"].as_str() {
            (
                std::fs::read(base.join(file)).unwrap_or_default(),
                leak(
                    route["contentType"]
                        .as_str()
                        .unwrap_or("text/html; charset=utf-8"),
                ),
                file.to_string(),
            )
        } else {
            (
                Vec::new(),
                leak(
                    route["contentType"]
                        .as_str()
                        .unwrap_or("text/html; charset=utf-8"),
                ),
                status.as_u16().to_string(),
            )
        };
        return Some(Reply {
            status,
            body,
            content_type,
            headers: reply_headers,
            served: format!("tracker {host}: {served}"),
        });
    }
    Some(Reply {
        status: StatusCode::NOT_FOUND,
        body: b"no route\n".to_vec(),
        content_type: "text/plain",
        headers: Vec::new(),
        served: format!("tracker {host}: no route"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs_match_as_the_python_mock() {
        assert!(glob("/search/all/*", "/search/all/x/date/1/"));
        assert!(glob("/*-torrent-*", "/A-B-torrent-12.html"));
        assert!(glob("/*/*", "/hash/title"));
        assert!(!glob("/*/*", "/searchd"));
        assert!(glob("/", "/"));
        assert!(!glob("/", "/x"));
    }
}
