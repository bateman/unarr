//! TorrentSyndikat (`Definitions/TorrentSyndikat.cs`): a German tracker
//! whose browse API takes the key in the query and answers JSON rows,
//! read as `JObject` reads them, whatever the status.

use serde_json::Value;

use super::util::{self, Nvc, ACCEPT_HTML};
use super::{map_all, params, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::Response;
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static TORRENT_SYNDIKAT: Spec = Spec::torrent("TorrentSyndikat", &["https://torrent-syndikat.org/"]);

/// TorrentSyndikat with its settings.
pub struct TorrentSyndikat {
    base_url: String,
    api_key: String,
    products_only: bool,
    release_types: Vec<i64>,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "TorrentSyndikat" {
        return None;
    }
    Some(Box::new(TorrentSyndikat {
        base_url: super::base_url_of(&TORRENT_SYNDIKAT, settings),
        api_key: settings["apiKey"].as_str().unwrap_or("").to_string(),
        products_only: settings["productsOnly"].as_bool().unwrap_or(false),
        release_types: settings["releaseTypes"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default(),
    }))
}

/// `TorrentSyndikatReleaseTypes`, as the query writes them.
fn release_type(n: i64) -> String {
    match n {
        1 => "P2P".into(),
        2 => "Scene".into(),
        3 => "O-Scene".into(),
        other => other.to_string(),
    }
}

impl TorrentSyndikat {
    /// `GetPagedRequests`.
    fn paged(&self, term: &str, c: &Criteria, caps: &Capabilities, imdb: Option<&str>) -> Chain {
        static SEASON: util::Re = util::Re::new(|| util::regex(r"(?i)(^|\s)(s\d{2})(\s|$)"));
        let mut p = Nvc::of(&[("apikey", &self.api_key)]);
        p.add("limit", "50");
        p.add("ponly", if self.products_only { "true" } else { "false" });
        for t in &self.release_types {
            p.add("release_type", release_type(*t));
        }
        if let Some(id) = imdb {
            p.add("imdbId", id);
        } else if !term.trim().is_empty() {
            p.add("searchstring", util::replace_all(&SEASON, term.trim(), "$1$2*$3"));
        }
        let cats = caps.categories.map_to_trackers(&c.categories).join(",");
        if !cats.is_empty() {
            p.add("cats", cats);
        }
        let url = format!(
            "{}/api_9djWe8Tb2NE3p6opyqnh/v1/browse.php?{}",
            self.base_url.trim_end_matches('/'),
            p.query_string()
        );
        Chain::single(util::indexer_request(&url, Some(ACCEPT_HTML)))
    }
}

impl Site for TorrentSyndikat {
    fn spec(&self) -> &Spec {
        &TORRENT_SYNDIKAT
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            tv: params(&["q", "season", "ep"]),
            movie: params(&["q", "imdbId"]),
            music: params(&["q"]),
            book: params(&["q"]),
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("2", "PC", "Apps / Windows"),
                ("13", "PC", "Apps / Linux"),
                ("4", "PCMac", "Apps / MacOS"),
                ("6", "PC", "Apps / Misc"),
                ("50", "PCGames", "Spiele / Windows"),
                ("51", "PCGames", "Spiele / MacOS"),
                ("52", "PCGames", "Spiele / Linux"),
                ("8", "ConsoleOther", "Spiele / Playstation"),
                ("7", "ConsoleOther", "Spiele / Nintendo"),
                ("32", "ConsoleOther", "Spiele / XBOX"),
                ("42", "MoviesUHD", "Filme / 2160p"),
                ("9", "MoviesHD", "Filme / 1080p"),
                ("20", "MoviesHD", "Filme / 720p"),
                ("10", "MoviesSD", "Filme / SD"),
                ("43", "TVUHD", "Serien / 2160p"),
                ("53", "TVHD", "Serien / 1080p"),
                ("54", "TVHD", "Serien / 720p"),
                ("15", "TVSD", "Serien / SD"),
                ("30", "TVSport", "Serien / Sport"),
                ("44", "TVUHD", "Serienpacks / 2160p"),
                ("55", "TVHD", "Serienpacks / 1080p"),
                ("56", "TVHD", "Serienpacks / 720p"),
                ("27", "TVSD", "Serienpacks / SD"),
                ("24", "AudioLossless", "Audio / Musik / FLAC"),
                ("25", "AudioMP3", "Audio / Musik / MP3"),
                ("35", "AudioOther", "Audio / Other"),
                ("18", "AudioAudiobook", "Audio / aBooks"),
                ("33", "AudioVideo", "Audio / Videos"),
                ("17", "Books", "Misc / eBooks"),
                ("5", "PCMobileOther", "Misc / Mobile"),
                ("39", "Other", "Misc / Bildung"),
                ("36", "TVForeign", "Englisch / Serien"),
                ("57", "TVForeign", "Englisch / Serienpacks"),
                ("37", "MoviesForeign", "Englisch / Filme"),
                ("47", "Books", "Englisch / eBooks"),
                ("48", "Other", "Englisch / Bildung"),
                ("49", "TVSport", "Englisch / Sport"),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        let imdb = match c.kind {
            Kind::Movie | Kind::Tv => c.imdb_id.as_deref(),
            _ => None,
        };
        let term = match c.kind {
            Kind::Tv => util::sanitized_tv(c),
            _ => util::sanitized(c.search_term.as_deref()),
        };
        self.paged(&term, c, caps, imdb)
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        let json: Value = serde_json::from_str(&r.content()).map_err(|e| ParseError::Other(e.to_string()))?;
        let rows = json
            .get("rows")
            .and_then(Value::as_array)
            .ok_or_else(|| ParseError::Other("Value cannot be null. (Parameter 'source')".into()))?;
        let mut out = Vec::new();
        // `JToken.Value<T>`: the property by its exact name.
        let int = |row: &Value, k: &str| -> Option<i64> {
            match row.get(k)? {
                Value::Number(n) => n.as_i64(),
                Value::String(s) => s.trim().parse().ok(),
                _ => None,
            }
        };
        let text = |row: &Value, k: &str| -> Option<String> {
            match row.get(k)? {
                Value::String(s) => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            }
        };
        for row in rows {
            let id = text(row, "id").unwrap_or_default();
            let details = format!("{}details.php?id={id}", self.base_url);
            let seeders = int(row, "seeders").unwrap_or(0);
            let mut rel = Release::new(Protocol::Torrent);
            rel.guid = Some(details.clone());
            rel.info_url = Some(details);
            rel.download_url = Some(format!(
                "{}download.php?id={id}&apikey={}",
                self.base_url, self.api_key
            ));
            rel.title = text(row, "name");
            rel.categories = caps
                .categories
                .map_tracker_to_newznab(&int(row, "category").unwrap_or(0).to_string());
            rel.publish_date = util::from_unix(int(row, "added").unwrap_or(0));
            rel.size = Some(int(row, "size").unwrap_or(0));
            rel.files = Some(int(row, "numfiles").unwrap_or(0) as i32);
            rel.grabs = Some(int(row, "snatched").unwrap_or(0) as i32);
            rel.imdb_id = int(row, "imdbId").unwrap_or(0);
            rel.tvdb_id = int(row, "tvdbId").unwrap_or(0);
            rel.tmdb_id = int(row, "tmdbId").unwrap_or(0);
            if let Some(poster) = text(row, "poster").filter(|p| !p.trim().is_empty()) {
                rel.poster_url = Some(format!(
                    "{}{}",
                    self.base_url,
                    poster.chars().skip(1).collect::<String>()
                ));
            }
            let mut descriptions: Vec<String> = Vec::new();
            if let Some(t) = text(row, "title").filter(|t| !t.trim().is_empty()) {
                descriptions.push(format!("Title: {t}"));
            }
            if let Some(t) = text(row, "title_origin").filter(|t| !t.trim().is_empty()) {
                descriptions.push(format!("Original Title: {t}"));
            }
            if let Some(y) = int(row, "year").filter(|y| *y > 0) {
                descriptions.push(format!("Year: {y}"));
            }
            if let Some(pid) = int(row, "pid").filter(|p| *p > 0) {
                descriptions.push(format!("Product-Link: {}product.php?pid={pid}", self.base_url));
            }
            let joined = |k: &str| -> Option<String> {
                let list = row.get(k)?.as_array()?;
                (!list.is_empty()).then(|| {
                    list.iter()
                        .map(|v| match v {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                })
            };
            if let Some(g) = joined("genres") {
                descriptions.push(format!("Genres: {g}"));
            }
            if let Some(t) = joined("tags") {
                descriptions.push(format!("Tags: {t}"));
            }
            if let Some(t) = text(row, "release_type").filter(|t| !t.trim().is_empty()) {
                descriptions.push(format!("Release Type: {t}"));
            }
            if !descriptions.is_empty() {
                rel.description = Some(descriptions.join("\n"));
            }
            rel.torrent = Some(Torrent {
                seeders: Some(seeders as i32),
                peers: Some((seeders + int(row, "leechers").unwrap_or(0)) as i32),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(96 * 60 * 60),
                download_volume_factor: Some(1.0),
                upload_volume_factor: Some(1.0),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(out)
    }
}
