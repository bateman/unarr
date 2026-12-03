//! BeyondHD (`Definitions/BeyondHD.cs`): a JSON API, one `POST` to
//! `api/torrents/<api key>` per page, the RSS key in the body.

use chrono::NaiveDate;
use serde_json::{json, Value};

use super::gazelle::{by_date_desc, status_name};
use super::util::{self, ACCEPT_JSON};
use super::{map_all, params, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Method, Request, Response};
use crate::prowlarr::release::{Protocol, Release, Torrent, EXCLUSIVE, INTERNAL};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: Spec = Spec {
    page_size: 100,
    supports_pagination: true,
    ..Spec::torrent("BeyondHD", &["https://beyond-hd.me/"])
};

/// `BeyondHDSearchType`'s labels, by the option's value.
const SEARCH_TYPES: &[&str] = &[
    "UHD 100",
    "UHD 66",
    "UHD 50",
    "UHD Remux",
    "BD 50",
    "BD 25",
    "BD Remux",
    "2160p",
    "1080p",
    "1080i",
    "720p",
    "576p",
    "540p",
    "DVD 9",
    "DVD 5",
    "DVD Remux",
    "480p",
    "Other",
];

/// BeyondHD with its settings (`BeyondHDSettings`).
pub struct BeyondHd {
    base_url: String,
    api_key: String,
    rss_key: String,
    freeleech_only: bool,
    limited_only: bool,
    refund_only: bool,
    rewind_only: bool,
    search_types: Vec<i64>,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "BeyondHD" {
        return None;
    }
    let s = |k: &str| settings[k].as_str().unwrap_or("").to_string();
    let b = |k: &str| settings[k].as_bool().unwrap_or(false);
    Some(Box::new(BeyondHd {
        base_url: super::base_url_of(&SPEC, settings),
        api_key: s("apiKey"),
        rss_key: s("rssKey"),
        freeleech_only: b("freeleechOnly"),
        limited_only: b("limitedOnly"),
        refund_only: b("refundOnly"),
        rewind_only: b("rewindOnly"),
        search_types: settings["searchTypes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
            .collect(),
    }))
}

impl BeyondHd {
    /// `GetPagedRequests`.
    fn request(
        &self,
        c: &Criteria,
        caps: &Capabilities,
        term: &str,
        imdb: Option<String>,
        tmdb: i32,
    ) -> Request {
        let mut body: Vec<(&str, Value)> = vec![("action", json!("search")), ("rsskey", json!(self.rss_key))];
        if self.freeleech_only {
            body.push(("freeleech", json!(1)));
        }
        if self.limited_only {
            body.push(("limited", json!(1)));
        }
        if self.refund_only {
            body.push(("refund", json!(1)));
        }
        if self.rewind_only {
            body.push(("rewind", json!(1)));
        }
        if let Some(imdb) = imdb.filter(|i| !i.trim().is_empty()) {
            body.push(("imdb_id", json!(imdb)));
        } else if tmdb > 0 {
            body.push(("tmdb_id", json!(format!("movie/{tmdb}"))));
        }
        if !term.trim().is_empty() {
            body.push(("search", json!(term.trim())));
        }
        let cats: Vec<i64> = caps
            .categories
            .map_to_trackers(&c.categories)
            .iter()
            .filter_map(|c| c.parse().ok())
            .collect();
        if !cats.is_empty() {
            body.push(("categories", json!(cats)));
        }
        let mut types: Vec<&str> = Vec::new();
        for t in &self.search_types {
            if let Some(label) = usize::try_from(*t).ok().and_then(|i| SEARCH_TYPES.get(i)) {
                if !types.contains(label) {
                    types.push(label);
                }
            }
        }
        if !types.is_empty() {
            body.push(("types", json!(types)));
        }
        if let (Some(limit), Some(offset)) = (c.limit.filter(|l| *l > 0), c.offset.filter(|o| *o > 0)) {
            body.push(("page", json!(offset / limit + 1)));
        }
        let mut r = util::indexer_request(
            &format!("{}api/torrents/{}", self.base_url, self.api_key),
            Some(ACCEPT_JSON),
        );
        r.method = Method::Post;
        r.body = Some(("application/json".into(), util::indented_json(&body).into_bytes()));
        r
    }
}

impl Site for BeyondHd {
    fn spec(&self) -> &Spec {
        &SPEC
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            tv: params(&["q", "season", "ep", "imdbId"]),
            movie: params(&["q", "imdbId", "tmdbId"]),
            flags: vec![INTERNAL, EXCLUSIVE],
            ..Capabilities::default()
        };
        map_all(&mut caps, &[("1", "Movies", "Movies"), ("2", "TV", "TV")]);
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        let sanitized = util::sanitized(c.search_term.as_deref());
        let request = match c.kind {
            Kind::Movie => self.request(c, caps, &sanitized, c.full_imdb_id(), c.tmdb_id.unwrap_or(0)),
            Kind::Tv => {
                let mut term = util::sanitized_tv(c);
                if let (Some(season), Some(ep)) = (c.season.filter(|s| *s > 0), c.episode.as_deref()) {
                    if !ep.trim().is_empty() {
                        if let Ok(d) = NaiveDate::parse_from_str(&format!("{season} {ep}"), "%Y %m/%d") {
                            if format!("{season} {ep}") == d.format("%Y %m/%d").to_string() {
                                term = format!("{sanitized} {}", d.format("%Y-%m-%d"));
                            }
                        }
                    }
                }
                self.request(c, caps, &term, c.full_imdb_id(), 0)
            }
            _ => self.request(c, caps, &sanitized, None, 0),
        };
        Chain::single(request)
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        if r.status != 200 {
            return Err(ParseError::Indexer(format!(
                "Unexpected response status {} code from indexer request",
                status_name(r.status)
            )));
        }
        let content_type = r.content_type().unwrap_or("");
        if content_type.contains("text/html") {
            let why = if r.content().to_lowercase().contains("site maintenance") {
                "Site is under maintenance."
            } else {
                "Site is likely blocked or unavailable."
            };
            return Err(ParseError::Indexer(format!(
                "Indexer responded with HTML content. {why}"
            )));
        }
        if !content_type.contains(ACCEPT_JSON) {
            return Err(ParseError::Indexer(format!(
                "Unexpected response header {content_type} from indexer request, expected {ACCEPT_JSON}"
            )));
        }
        if r.content().to_lowercase().contains("invalid api key") {
            return Err(ParseError::Auth("API Key invalid or not authorized".into()));
        }
        let json = util::json_of(&r.data).map_err(ParseError::Other)?;
        if util::int(&json, "status_code") == 0 {
            return Err(ParseError::Indexer(format!(
                "Indexer Error: {}",
                util::text(&json, "status_message").unwrap_or_default()
            )));
        }
        let mut out = Vec::new();
        for row in util::items(&json, "results") {
            let freeleech = util::flag(row, "freeleech");
            let limited = util::flag(row, "limited");
            if (self.freeleech_only && !freeleech) || (self.limited_only && !limited) {
                continue;
            }
            let details = util::text(row, "url");
            let seeders = util::int(row, "seeders");
            let list = |name: &str| -> Vec<String> {
                util::text(row, name)
                    .map(|s| {
                        s.split(',')
                            .map(str::trim)
                            .filter(|p| !p.is_empty())
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let mut release = Release::new(Protocol::Torrent);
            release.title = util::text(row, "name");
            release.download_url = util::text(row, "download_url");
            release.info_url = details.clone();
            release.guid = details;
            release.categories = caps
                .categories
                .map_tracker_desc_to_newznab(&util::text(row, "category").unwrap_or_default());
            let created = util::text(row, "created_at").unwrap_or_default();
            release.publish_date = Some(util::utc_of_text(&created).ok_or_else(|| {
                ParseError::Other(format!(
                    "String '{created}' was not recognized as a valid DateTime."
                ))
            })?);
            if util::flag(row, "internal") {
                release.add_flag(INTERNAL);
            }
            if util::flag(row, "exclusive") {
                release.add_flag(EXCLUSIVE);
            }
            release.size = Some(util::int(row, "size"));
            release.grabs = Some(util::int(row, "times_completed") as i32);
            release.imdb_id = crate::prowlarr::search::imdb_number(util::text(row, "imdb_id").as_deref())
                .unwrap_or(0) as i64;
            release.languages = list("audios");
            release.subs = list("subtitles");
            if let Some(tmdb) = util::text(row, "tmdb_id").filter(|t| !t.trim().is_empty()) {
                release.tmdb_id = tmdb
                    .split('/')
                    .nth(1)
                    .and_then(|t| crate::prowlarr::cardigann::parseutil::coerce_int(t).ok())
                    .unwrap_or(0) as i64;
            }
            let down = if freeleech || limited {
                0.0
            } else if util::flag(row, "promo75") {
                0.25
            } else if util::flag(row, "promo50") {
                0.5
            } else if util::flag(row, "promo25") {
                0.75
            } else {
                1.0
            };
            release.torrent = Some(Torrent {
                info_hash: util::text(row, "info_hash"),
                seeders: Some(seeders as i32),
                peers: Some((util::int(row, "leechers") + seeders) as i32),
                download_volume_factor: Some(down),
                upload_volume_factor: Some(1.0),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(172800),
                ..Torrent::default()
            });
            out.push(release);
        }
        Ok(by_date_desc(out))
    }

    fn cleanup(&self, releases: Vec<Release>, c: &Criteria) -> Vec<Release> {
        util::filter_by_query(releases, c)
    }
}
