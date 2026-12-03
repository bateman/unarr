//! SceneHD (`Definitions/SceneHD.cs`): a private HD tracker with a JSON
//! API keyed by the passkey.

use serde_json::Value;

use super::util::{self, ACCEPT_JSON};
use super::{map_all, params, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::Response;
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: Spec = Spec::torrent("SceneHD", &["https://scenehd.org/"]);

pub struct SceneHd {
    base_url: String,
    passkey: String,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "SceneHD" {
        return None;
    }
    Some(Box::new(SceneHd {
        base_url: super::base_url_of(&SPEC, settings),
        passkey: settings["passkey"].as_str().unwrap_or("").to_string(),
    }))
}

impl SceneHd {
    /// `GetPagedRequests`.
    fn request(&self, term: &str, categories: &[i32], imdb: Option<String>, caps: &Capabilities) -> Chain {
        let search: Vec<String> = [imdb, Some(term.to_string())]
            .into_iter()
            .flatten()
            .filter(|s| !s.trim().is_empty())
            .collect();
        let mut p = util::Nvc::new();
        p.add("api", "");
        p.add("passkey", self.passkey.clone());
        p.add("search", search.join(" "));
        if !categories.is_empty() {
            let mut cats = caps.categories.map_to_trackers(categories);
            cats.dedup();
            p.add("cat", cats.join(","));
        }
        let url = format!(
            "{}/browse.php?{}",
            self.base_url.trim_end_matches('/'),
            p.query_string()
        );
        Chain::single(util::indexer_request(&url, Some(ACCEPT_JSON)))
    }
}

impl Site for SceneHd {
    fn spec(&self) -> &Spec {
        &SPEC
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            tv: params(&["q", "season", "ep"]),
            movie: params(&["q", "imdbId"]),
            music: params(&["q"]),
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("2", "MoviesUHD", "Movie/2160"),
                ("1", "MoviesHD", "Movie/1080"),
                ("4", "MoviesHD", "Movie/720"),
                ("8", "MoviesBluRay", "Movie/BD5/9"),
                ("6", "TVUHD", "TV/2160"),
                ("5", "TVHD", "TV/1080"),
                ("7", "TVHD", "TV/720"),
                ("22", "MoviesBluRay", "Bluray/Complete"),
                ("10", "XXX", "XXX"),
                ("16", "MoviesOther", "Subpacks"),
                ("13", "AudioVideo", "MVID"),
                ("9", "Other", "Other"),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        match c.kind {
            Kind::Movie => self.request(
                &util::sanitized(c.search_term.as_deref()),
                &c.categories,
                c.full_imdb_id(),
                caps,
            ),
            Kind::Tv => self.request(&util::sanitized_tv(c), &c.categories, c.full_imdb_id(), caps),
            _ => self.request(
                &util::sanitized(c.search_term.as_deref()),
                &c.categories,
                None,
                caps,
            ),
        }
    }

    /// The site never asks to log in (`CheckIfLoginNeeded`).
    fn login_needed(&self, _r: &Response) -> bool {
        false
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        let content = r.content();
        if content.contains("User not found or passkey not set") {
            return Err(ParseError::Auth(
                "The passkey is invalid. Check the indexer configuration.".into(),
            ));
        }
        let json = util::json_of(content.as_bytes()).map_err(ParseError::Other)?;
        let Some(items) = json.as_array() else {
            return Err(ParseError::Other("Error reading JArray from JsonReader.".into()));
        };
        let mut out = Vec::new();
        for item in items {
            let id = util::int(item, "id");
            let details = format!("{}details.php?id={id}", self.base_url);
            let added = util::text(item, "added").unwrap_or_default();
            let published =
                chrono::NaiveDateTime::parse_from_str(&added, "%Y-%m-%d %H:%M:%S").map_err(|_| {
                    ParseError::Other(format!(
                        "String '{added}' was not recognized as a valid DateTime."
                    ))
                })?;
            let seeders = util::int(item, "seeders");
            let mut rel = Release::new(Protocol::Torrent);
            rel.title = util::text(item, "name");
            rel.download_url = Some(format!(
                "{}download.php?id={id}&passkey={}",
                self.base_url, self.passkey
            ));
            rel.info_url = Some(details.clone());
            rel.guid = Some(details);
            rel.categories = caps
                .categories
                .map_tracker_to_newznab(&util::text(item, "category").unwrap_or_default());
            rel.publish_date = Some(published.and_utc());
            rel.size = Some(util::int(item, "size"));
            rel.grabs = Some(util::int(item, "times_completed") as i32);
            rel.files = Some(util::int(item, "numfiles") as i32);
            rel.imdb_id = crate::prowlarr::search::imdb_number(util::text(item, "imdbid").as_deref())
                .unwrap_or(0) as i64;
            rel.torrent = Some(Torrent {
                seeders: Some(seeders as i32),
                peers: Some((util::int(item, "leechers") + seeders) as i32),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(0),
                download_volume_factor: Some(if util::int(item, "is_freeleech") == 1 {
                    0.0
                } else {
                    1.0
                }),
                upload_volume_factor: Some(1.0),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(out)
    }
}
