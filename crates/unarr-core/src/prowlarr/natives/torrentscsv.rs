//! TorrentsCSV (`Definitions/TorrentsCSV.cs`): a public, self-hostable
//! torrent search engine with a JSON API and no RSS.

use serde_json::Value;

use super::gazelle::by_date_desc;
use super::util::{self, ACCEPT_JSON};
use super::{map_all, params, std_cat, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::Response;
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: Spec = Spec {
    privacy: "public",
    legacy_urls: &["https://torrents-csv.ml/"],
    supports_rss: false,
    ..Spec::torrent("TorrentsCSV", &["https://torrents-csv.com/"])
};

pub struct TorrentsCsv {
    base_url: String,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "TorrentsCSV" {
        return None;
    }
    Some(Box::new(TorrentsCsv {
        base_url: super::base_url_of(&SPEC, settings),
    }))
}

impl Site for TorrentsCsv {
    fn spec(&self) -> &Spec {
        &SPEC
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            tv: params(&["q", "season", "ep"]),
            movie: params(&["q"]),
            ..Capabilities::default()
        };
        map_all(&mut caps, &[("1", "Other", "")]);
        caps
    }

    /// `TorrentsCSVRequestGenerator`: a term of three characters at least,
    /// nothing for music and books.
    fn requests(&self, c: &Criteria, _caps: &Capabilities) -> Chain {
        let term = match c.kind {
            Kind::Music | Kind::Book => return Chain::default(),
            Kind::Tv => util::sanitized_tv(c),
            _ => util::sanitized(c.search_term.as_deref()),
        };
        let mut chain = Chain::default();
        if term.trim().is_empty() || term.chars().count() < 3 {
            chain.add(Vec::new());
            return chain;
        }
        let q = util::Nvc::of(&[("size", "100"), ("q", &term)]);
        let url = format!(
            "{}/service/search?{}",
            self.base_url.trim_end_matches('/'),
            q.query_string()
        );
        chain.add(vec![util::indexer_request(&url, Some(ACCEPT_JSON))]);
        chain
    }

    fn parse(
        &self,
        r: &Response,
        _caps: &Capabilities,
        _side: &mut Side,
    ) -> Result<Vec<Release>, ParseError> {
        let json = util::json_of(&r.data).map_err(ParseError::Other)?;
        let mut out = Vec::new();
        let base = self.base_url.trim_end_matches('/');
        let Some(torrents) = util::prop(&json, "torrents").and_then(Value::as_array) else {
            return Err(ParseError::Other(
                "Value cannot be null. (Parameter 'source')".into(),
            ));
        };
        for t in torrents {
            if t.is_null() {
                continue;
            }
            let hash = util::text(t, "infohash");
            let title = util::text(t, "name");
            let seeders = util::opt_int(t, "seeders").unwrap_or(0);
            let leechers = util::opt_int(t, "leechers").unwrap_or(0);
            let mut rel = Release::new(Protocol::Torrent);
            rel.guid = Some(format!(
                "magnet:?xt=urn:btih:{}",
                hash.clone().unwrap_or_default()
            ));
            rel.info_url = Some(format!("{base}/search?q={}", title.clone().unwrap_or_default()));
            rel.title = title;
            rel.categories = vec![std_cat("Other")];
            rel.publish_date = util::from_unix(util::int(t, "created_unix"));
            rel.size = Some(util::int(t, "size_bytes"));
            rel.grabs = Some(util::opt_int(t, "completed").unwrap_or(0) as i32);
            rel.torrent = Some(Torrent {
                info_hash: hash,
                seeders: Some(seeders as i32),
                peers: Some((leechers + seeders) as i32),
                download_volume_factor: Some(0.0),
                upload_volume_factor: Some(1.0),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(by_date_desc(out))
    }
}
