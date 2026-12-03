//! TorrentPotato (`Definitions/TorrentPotato`): the JSON provider API that
//! CouchPotato defined, at a URL the user gives.

use serde_json::Value;

use super::gazelle::{by_date_desc, status_name};
use super::util::{self, ACCEPT_JSON};
use super::{map_all, params, std_cat, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Method, Response};
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: Spec = Spec::torrent("TorrentPotato", &[""]);

static GUID: util::Re = util::Re::new(|| util::regex(r"^magnet:\?xt=urn:btih:([a-f0-9]+)"));

pub struct TorrentPotato {
    base_url: String,
    user: String,
    passkey: String,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "TorrentPotato" {
        return None;
    }
    Some(Box::new(TorrentPotato {
        base_url: super::base_url_of(&SPEC, settings),
        user: settings["user"].as_str().unwrap_or("").to_string(),
        passkey: settings["passkey"].as_str().unwrap_or("").to_string(),
    }))
}

impl TorrentPotato {
    /// `BuildRequest`: the builder's query, each side escaped.
    fn request(&self, term: Option<&str>, imdb: Option<String>) -> Chain {
        let mut q: Vec<(String, String)> = vec![
            ("passkey".into(), self.passkey.clone()),
            ("user".into(), self.user.clone()),
        ];
        if let Some(imdb) = imdb.filter(|i| !i.trim().is_empty()) {
            q.push(("imdbid".into(), imdb));
        }
        let term = term.filter(|t| !t.trim().is_empty()).unwrap_or(" ");
        q.push(("search".into(), term.to_string()));
        let mut r = util::built_request(Method::Get, &util::add_query_params(&self.base_url, &q));
        r.set_header("Accept", Some(ACCEPT_JSON));
        Chain::single(r)
    }
}

impl Site for TorrentPotato {
    fn spec(&self) -> &Spec {
        &SPEC
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            movie: params(&["q", "imdbId"]),
            ..Capabilities::default()
        };
        map_all(&mut caps, &[("1", "Movies", "")]);
        caps
    }

    fn requests(&self, c: &Criteria, _caps: &Capabilities) -> Chain {
        match c.kind {
            Kind::Movie => self.request(c.search_term.as_deref(), c.full_imdb_id()),
            Kind::Basic => self.request(c.search_term.as_deref(), None),
            _ => Chain::default(),
        }
    }

    fn parse(
        &self,
        r: &Response,
        _caps: &Capabilities,
        _side: &mut Side,
    ) -> Result<Vec<Release>, ParseError> {
        if r.status != 200 {
            return Err(ParseError::Indexer(format!(
                "Indexer API call returned an unexpected StatusCode [{}]",
                status_name(r.status)
            )));
        }
        let json = util::json_of(r.content().as_bytes()).map_err(ParseError::Other)?;
        if let Some(error) = util::text(&json, "error") {
            return Err(ParseError::Indexer(format!(
                "Indexer API call returned an error [{error}]"
            )));
        }
        let mut out = Vec::new();
        let Some(results) = util::prop(&json, "results").and_then(Value::as_array) else {
            return Ok(out);
        };
        for t in results {
            let download = util::text(t, "download_url").unwrap_or_default();
            let guid = match util::group(&GUID, &download, 1) {
                Some(hash) => format!("potato-{hash}"),
                None => format!("potato-{download}"),
            };
            let seeders = util::int(t, "seeders");
            let mut rel = Release::new(Protocol::Torrent);
            rel.guid = Some(guid);
            rel.title = util::text(t, "release_name").map(|n| util::html_decode(&n));
            rel.categories = vec![std_cat("Movies")];
            rel.size = Some(util::int(t, "size") * 1000 * 1000);
            rel.download_url = Some(download).filter(|d| !d.is_empty());
            rel.info_url = util::text(t, "details_url");
            rel.imdb_id =
                crate::prowlarr::search::imdb_number(util::text(t, "imdb_id").as_deref()).unwrap_or(0) as i64;
            rel.publish_date = util::json_date(t, "publish_date");
            rel.torrent = Some(Torrent {
                seeders: Some(seeders as i32),
                peers: Some((util::int(t, "leechers") + seeders) as i32),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(by_date_desc(out))
    }
}
