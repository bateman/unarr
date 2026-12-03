//! BroadcasTheNet (`Indexers/Definitions/BroadcastheNet`): a JSON-RPC API,
//! `getTorrents` with the API key, a query, the page's size and offset.

use std::time::Duration;

use serde_json::Value;

use super::hdbits::J;
use super::util;
use super::{map_all, params, std_cat, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Method, Request, Response};
use crate::prowlarr::cardigann::jsonpath::{self, Json};
use crate::prowlarr::release::{Protocol, Release, Torrent, INTERNAL};
use crate::prowlarr::search::{Criteria, Kind};

static BTN: Spec = Spec {
    page_size: 100,
    supports_pagination: true,
    rate_limit: Duration::from_secs(5),
    legacy_urls: &["http://api.broadcasthe.net/"],
    ..Spec::torrent("BroadcastheNet", &["https://api.broadcasthe.net/"])
};

/// BroadcasTheNet with its settings (`BroadcastheNetSettings`).
pub struct BroadcastheNet {
    base_url: String,
    api_key: String,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "BroadcastheNet" {
        return None;
    }
    Some(Box::new(BroadcastheNet {
        base_url: super::base_url_of(&BTN, settings),
        api_key: settings["apiKey"].as_str().unwrap_or("").to_string(),
    }))
}

/// `BroadcastheNetTorrentQuery`, its fields in their order.
#[derive(Clone, Default)]
struct Query {
    category: Option<String>,
    name: Option<String>,
    search: Option<String>,
    tvdb: Option<String>,
    imdb: Option<String>,
    tvrage: Option<String>,
}

impl BroadcastheNet {
    /// `GetPagedRequests`: the JSON-RPC call (`JsonRpcRequestBuilder`).
    fn request(&self, q: &Query, results: i32, offset: i32) -> Vec<Request> {
        let mut fields: Vec<(&'static str, J)> = Vec::new();
        for (k, v) in [
            ("category", &q.category),
            ("name", &q.name),
            ("search", &q.search),
            ("tvdb", &q.tvdb),
            ("imdb", &q.imdb),
            ("tvrage", &q.tvrage),
        ] {
            if let Some(v) = v {
                fields.push((k, J::text(v)));
            }
        }
        // `Guid.NewGuid().ToString().Substring(0, 8)`.
        let mut bytes = [0u8; 4];
        let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes);
        let id: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let message = J::Object(vec![
            ("jsonrpc", J::text("2.0")),
            ("method", J::text("getTorrents")),
            (
                "params",
                J::List(vec![
                    J::text(&self.api_key),
                    J::Object(fields),
                    J::Raw(results.to_string()),
                    J::Raw(offset.to_string()),
                ]),
            ),
            ("id", J::text(&id)),
        ]);
        let mut body = String::new();
        message.write(&mut body, 0);
        let mut r = Request::new(Method::Post, self.base_url.clone());
        r.body = Some(("application/json".into(), body.into_bytes()));
        r.set_header("Content-Type", Some("application/json"));
        r.suppress_http_error = true;
        vec![r]
    }
}

fn prop<'a>(j: &'a Json, name: &str) -> Option<&'a Json> {
    j.as_object()?
        .iter()
        .find(|(k, _)| k == name)
        .or_else(|| j.as_object()?.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)))
        .map(|(_, v)| v)
        .filter(|v| !v.is_null())
}

fn text(j: &Json, name: &str) -> Option<String> {
    match prop(j, name)? {
        Json::String(s) => Some(s.clone()),
        Json::Integer(n) => Some(n.to_string()),
        Json::Float(f) => Some(jsonpath::format_double(*f)),
        Json::Bool(b) => Some(if *b { "True" } else { "False" }.into()),
        Json::Date(_) => jsonpath::value_string(prop(j, name)?).ok().flatten(),
        _ => None,
    }
}

fn int(j: &Json, name: &str) -> Option<i64> {
    match prop(j, name)? {
        Json::Integer(n) => Some(*n),
        Json::Float(f) => Some(f.round() as i64),
        Json::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

impl Site for BroadcastheNet {
    fn spec(&self) -> &Spec {
        &BTN
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            limits_default: Some(100),
            limits_max: Some(1000),
            tv: params(&["q", "season", "ep", "tvdbId", "imdbId", "rId"]),
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("SD", "TVSD", "SD"),
                ("720p", "TVHD", "720p"),
                ("1080p", "TVHD", "1080p"),
                ("1080i", "TVHD", "1080i"),
                ("2160p", "TVUHD", "2160p"),
                ("Portable Device", "TVSD", "Portable Device"),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        let mut chain = Chain::default();
        let term = c.search_term.clone().unwrap_or_default();
        let mut results = c.limit.unwrap_or(0);
        if results == 0 {
            results = caps.limits_default.unwrap_or(BTN.page_size as i32);
        }
        let offset = c.offset.unwrap_or(0);
        let mut q = Query::default();
        if !term.trim().is_empty() {
            q.search = Some(term.replace(' ', "%"));
        }
        match c.kind {
            Kind::Tv => {
                if let Some(t) = c.tvdb_id.filter(|t| *t > 0) {
                    q.tvdb = Some(t.to_string());
                } else if let Some(i) = c.full_imdb_id() {
                    q.imdb = Some(i);
                } else if let Some(r) = c.rid.filter(|r| *r > 0) {
                    q.tvrage = Some(r.to_string());
                }
                let season = c.season.filter(|s| *s > 0);
                let episode = c.episode.as_deref().filter(|e| !e.trim().is_empty());
                let ep_number = episode.and_then(|e| e.parse::<i32>().ok()).filter(|e| *e > 0);
                if let (Some(s), None) = (season, episode) {
                    q.category = Some("Season".into());
                    q.name = Some(format!("Season {s}%"));
                    chain.add(self.request(&q, results, offset));
                    let mut q = q.clone();
                    q.category = Some("Episode".into());
                    q.name = Some(format!("S{s:02}E%"));
                    chain.add(self.request(&q, results, offset));
                } else if let Some(date) = super::filelist::daily_date(c) {
                    q.name = Some(format!("{}%", date.format("%Y.%m.%d")));
                    q.category = Some("Episode".into());
                    chain.add(self.request(&q, results, offset));
                } else if let (Some(s), Some(e)) = (season, ep_number) {
                    q.name = Some(if e < 100 {
                        format!("S{s:02}E%{e:02}%")
                    } else {
                        format!("S{s:02}E{e:02}%")
                    });
                    q.category = Some("Episode".into());
                    chain.add(self.request(&q, results, offset));
                } else if !term.trim().is_empty()
                    && term.parse::<i32>().is_ok()
                    && (c.tvdb_id.is_some_and(|t| t > 0)
                        || c.full_imdb_id().is_some()
                        || c.rid.is_some_and(|r| r > 0))
                {
                    return Chain::default();
                } else {
                    chain.add(self.request(&q, results, offset));
                }
            }
            Kind::Basic => chain.add(self.request(&q, results, offset)),
            _ => {}
        }
        chain
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        match r.status {
            401 => return Err(ParseError::Auth("API Key invalid or not authorized".into())),
            404 => {
                return Err(ParseError::Indexer(
                    "Indexer API call returned NotFound, the Indexer API may have changed.".into(),
                ))
            }
            503 => {
                return Err(ParseError::RequestLimit(
                    "Cannot do more than 150 API requests per hour.".into(),
                ))
            }
            200 => {}
            other => {
                return Err(ParseError::Indexer(format!(
                    "Indexer API call returned an unexpected StatusCode [{}]",
                    super::gazelle::status_name(other)
                )))
            }
        }
        if r.content_type().is_some_and(|c| c.contains("text/html")) {
            return Err(ParseError::Indexer(
                "Indexer responded with html content. Site is likely blocked or unavailable.".into(),
            ));
        }
        let content = r.content();
        if content.to_lowercase().contains("call limit exceeded") {
            return Err(ParseError::RequestLimit(
                "Cannot do more than 150 API requests per hour.".into(),
            ));
        }
        if content == "Query execution was interrupted" {
            return Err(ParseError::Indexer(
                "Indexer API returned an internal server error".into(),
            ));
        }
        let json = jsonpath::parse(content.trim_start_matches('\u{feff}')).map_err(ParseError::Other)?;
        let result = prop(&json, "result");
        if let Some(error) = prop(&json, "error") {
            return Err(ParseError::Indexer(format!(
                "Indexer API call returned an error [{}]",
                jsonpath::to_string_indented(error)
            )));
        }
        let Some(result) = result else {
            return Err(ParseError::Indexer(
                "Indexer API call returned an error []".into(),
            ));
        };
        let torrents = prop(result, "torrents").and_then(Json::as_object);
        let (Some(torrents), false) = (torrents, int(result, "results").unwrap_or(0) == 0) else {
            return Ok(Vec::new());
        };
        let scheme = reqwest::Url::parse(&r.request.url)
            .map(|u| u.scheme().to_string())
            .unwrap_or_else(|_| "https".into());
        let protocol = format!("{scheme}:");
        static PROTOCOL: util::Re = util::Re::new(|| util::regex("^https?:"));
        static H265: util::Re = util::Re::new(|| util::regex(r"\b(H\.?265)\b"));
        static H264: util::Re = util::Re::new(|| util::regex(r"\b(H\.?264)\b"));
        let mut out = Vec::new();
        for (_, t) in torrents {
            let origin = text(t, "Origin").unwrap_or_default().to_uppercase();
            let mut title = text(t, "ReleaseName").unwrap_or_default().replace('\\', "");
            if matches!(
                text(t, "Container").unwrap_or_default().to_uppercase().as_str(),
                "M2TS" | "ISO"
            ) {
                title = util::replace_all(&H265, &title, "HEVC");
                title = util::replace_all(&H264, &title, "AVC");
            }
            let seeders = int(t, "Seeders");
            let leechers = int(t, "Leechers");
            let mut rel = Release::new(Protocol::Torrent);
            rel.guid = Some(format!("BTN-{}", int(t, "TorrentID").unwrap_or(0)));
            rel.info_url = Some(format!(
                "{protocol}//broadcasthe.net/torrents.php?id={}&torrentid={}",
                int(t, "GroupID").unwrap_or(0),
                int(t, "TorrentID").unwrap_or(0)
            ));
            rel.download_url = Some(util::replace_all(
                &PROTOCOL,
                &text(t, "DownloadURL").unwrap_or_default(),
                &protocol,
            ));
            rel.title = Some(title);
            rel.categories = caps
                .categories
                .map_tracker_to_newznab(&text(t, "Resolution").unwrap_or_default());
            if rel.categories.is_empty() {
                rel.categories = vec![std_cat("TV")];
            }
            rel.size = Some(int(t, "Size").unwrap_or(0));
            rel.grabs = int(t, "Snatched").map(|n| n as i32);
            rel.publish_date = util::from_unix(int(t, "Time").unwrap_or(0));
            if origin == "INTERNAL" {
                rel.flags.push(INTERNAL);
            }
            if let Some(id) = int(t, "TvdbID").filter(|n| *n > 0) {
                rel.tvdb_id = id;
            }
            if let Some(id) = int(t, "TvrageID").filter(|n| *n > 0) {
                rel.tvrage_id = id;
            }
            if let Some(id) = text(t, "ImdbID").and_then(|i| i.trim().parse::<i32>().ok()) {
                rel.imdb_id = id as i64;
            }
            let season = text(t, "Category").unwrap_or_default().to_uppercase() == "SEASON";
            rel.torrent = Some(Torrent {
                info_hash: text(t, "InfoHash"),
                seeders: seeders.map(|n| n as i32),
                peers: match (leechers, seeders) {
                    (Some(l), Some(s)) => Some((l + s) as i32),
                    _ => None,
                },
                scene: Some(origin == "SCENE"),
                download_volume_factor: Some(0.0),
                upload_volume_factor: Some(1.0),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(if season { 432000 } else { 86400 }),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(c: &Criteria) -> Vec<Value> {
        let site = site(
            "BroadcastheNet",
            &serde_json::json!({"baseUrl": "https://api.broadcasthe.net/", "apiKey": "abc"}),
        )
        .expect("the class");
        site.requests(c, &site.capabilities())
            .tiers
            .iter()
            .flatten()
            .flatten()
            .map(|r| {
                let v: Value = serde_json::from_slice(&r.body.as_ref().expect("a body").1).expect("JSON");
                v["params"][1].clone()
            })
            .collect()
    }

    fn tv(tvdb: Option<i32>, season: Option<i32>, episode: Option<&str>) -> Criteria {
        Criteria {
            kind: Kind::Tv,
            search_type: "tvsearch".into(),
            categories: vec![5000, 5040],
            tvdb_id: tvdb,
            season,
            episode: episode.map(str::to_string),
            ..Criteria::default()
        }
    }

    /// `BroadcastheNetRequestGeneratorFixture`.
    #[test]
    fn the_generator_asks_as_the_original() {
        let rss = query(&tv(None, None, None));
        assert_eq!(rss.len(), 1);
        assert_eq!(rss[0], serde_json::json!({}));
        let season = query(&tv(Some(371980), Some(1), None));
        assert_eq!(season.len(), 2);
        assert_eq!(
            season[0],
            serde_json::json!({"tvdb": "371980", "category": "Season", "name": "Season 1%"})
        );
        assert_eq!(
            season[1],
            serde_json::json!({"tvdb": "371980", "category": "Episode", "name": "S01E%"})
        );
        for (ep, name) in [("3", "S01E%03%"), ("103", "S01E103%")] {
            let q = query(&tv(Some(371980), Some(1), Some(ep)));
            assert_eq!(
                q,
                vec![serde_json::json!({"tvdb": "371980", "category": "Episode", "name": name})]
            );
        }
        let daily = query(&tv(Some(289574), Some(2023), Some("01/03")));
        assert_eq!(
            daily,
            vec![serde_json::json!({"tvdb": "289574", "category": "Episode", "name": "2023.01.03%"})]
        );
        let mut both = tv(Some(371980), None, None);
        both.rid = Some(12345);
        assert_eq!(query(&both), vec![serde_json::json!({"tvdb": "371980"})]);
    }
}
