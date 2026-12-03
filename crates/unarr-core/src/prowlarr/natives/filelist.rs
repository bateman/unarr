//! FileList (`Definitions/FileList`): a JSON API (`api.php`) reached with
//! the user name and passkey as basic credentials.

use base64::Engine;
use serde_json::Value;

use super::util::{self, add_query_param, combine_path, Nvc, ACCEPT_JSON};
use super::{map_all, params, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::Response;
use crate::prowlarr::release::{Protocol, Release, Torrent, INTERNAL};
use crate::prowlarr::search::{Criteria, Kind};

static FILELIST: Spec = Spec {
    legacy_urls: &[
        "https://filelist.io",
        "https://filelist.ro/",
        "http://filelist.ro/",
        "http://flro.org/",
        "https://flro.org/",
    ],
    ..Spec::torrent("FileList", &["https://filelist.io/", "https://thefl.org/"])
};

/// FileList with its settings (`FileListSettings`).
pub struct FileList {
    base_url: String,
    username: String,
    passkey: String,
    freeleech_only: bool,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "FileList" {
        return None;
    }
    let s = |k: &str| settings[k].as_str().unwrap_or("").to_string();
    Some(Box::new(FileList {
        base_url: super::base_url_of(&FILELIST, settings),
        username: s("username"),
        passkey: s("passkey"),
        freeleech_only: settings["freeleechOnly"].as_bool().unwrap_or(false),
    }))
}

/// `DateTime.TryParseExact($"{Season} {Episode}", "yyyy MM/dd")`: the
/// date of a daily episode.
pub fn daily_date(c: &Criteria) -> Option<chrono::NaiveDate> {
    let season = c.season?;
    let episode = c.episode.as_deref()?;
    let year = season.to_string();
    let (m, d) = episode.split_once('/')?;
    if year.len() != 4
        || m.len() != 2
        || d.len() != 2
        || !(m.bytes().chain(d.bytes()).all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    chrono::NaiveDate::from_ymd_opt(season, m.parse().ok()?, d.parse().ok()?)
}

impl FileList {
    /// `GetPagedRequests`.
    fn request(&self, c: &Criteria, caps: &Capabilities, mut p: Nvc) -> Chain {
        if p.get("action").is_none() {
            p.set("action", "latest-torrents");
        }
        if !c.categories.is_empty() {
            let mut cats: Vec<String> = Vec::new();
            for m in caps.categories.map_to_trackers(&c.categories) {
                if !cats.contains(&m) {
                    cats.push(m);
                }
            }
            p.set("category", cats.join(","));
        }
        if self.freeleech_only {
            p.set("freeleech", "1");
        }
        let url = format!(
            "{}/api.php?{}",
            self.base_url.trim_end_matches('/'),
            p.query_string()
        );
        let mut r = util::indexer_request(&url, Some(ACCEPT_JSON));
        let auth = base64::engine::general_purpose::STANDARD.encode(format!(
            "{}:{}",
            self.username.trim(),
            self.passkey.trim()
        ));
        r.set_header("Authorization", Some(&format!("Basic {auth}")));
        Chain::single(r)
    }

    fn by_name(c: &Criteria) -> Nvc {
        let mut p = Nvc::new();
        if util::is_set(&c.search_term) {
            p.set("action", "search-torrents");
            p.set("type", "name");
            p.set("query", util::sanitized(c.search_term.as_deref()).trim());
        }
        p
    }
}

impl Site for FileList {
    fn spec(&self) -> &Spec {
        &FILELIST
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            tv: params(&["q", "imdbId", "season", "ep"]),
            movie: params(&["q", "imdbId"]),
            music: params(&["q"]),
            book: params(&["q"]),
            flags: vec![INTERNAL, crate::prowlarr::release::FREELEECH],
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("24", "TVAnime", "Anime"),
                ("11", "Audio", "Music"),
                ("29", "Books", "Books"),
                ("30", "Other", "Courses"),
                ("15", "TV", "Cartoons"),
                ("18", "Other", "Various"),
                ("16", "Books", "Docs"),
                ("25", "Movies3D", "Movies 3D"),
                ("6", "MoviesUHD", "Movies 4K"),
                ("26", "MoviesBluRay", "Movies 4K Blu-Ray"),
                ("20", "MoviesBluRay", "Movies Blu-Ray"),
                ("2", "MoviesDVD", "Movies DVD"),
                ("3", "MoviesForeign", "Movies DVD-RO"),
                ("4", "MoviesHD", "Movies HD"),
                ("19", "MoviesForeign", "Movies HD-RO"),
                ("1", "MoviesSD", "Movies SD"),
                ("5", "AudioLossless", "FLAC"),
                ("10", "Console", "Games Console"),
                ("9", "PCGames", "Games PC"),
                ("31", "TVForeign", "K-Drama"),
                ("17", "PC", "Linux"),
                ("22", "PCMobileOther", "Mobile"),
                ("8", "PC", "Apps"),
                ("28", "MoviesForeign", "RO Dubbed"),
                ("28", "TVForeign", "RO Dubbed"),
                ("27", "TVUHD", "TV-Series 4K"),
                ("21", "TVHD", "TV-Series HD"),
                ("23", "TVSD", "TV-Series SD"),
                ("13", "TVSport", "Sport"),
                ("12", "AudioVideo", "Videoclips"),
                ("7", "XXX", "XXX"),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        match c.kind {
            Kind::Tv => {
                let mut p = Nvc::new();
                if util::is_set(&c.imdb_id) || util::is_set(&c.search_term) {
                    p.set("action", "search-torrents");
                    let mut query = util::sanitized(c.search_term.as_deref()).trim().to_string();
                    if let Some(date) = daily_date(c) {
                        if util::is_set(&c.imdb_id) {
                            return Chain::default();
                        }
                        query = format!("{query} {}", date.format("%Y.%m.%d")).trim().to_string();
                    } else {
                        if let Some(s) = c.season {
                            p.set("season", s.to_string());
                        }
                        if let Some(e) = c.episode.as_deref().filter(|e| !e.trim().is_empty()) {
                            p.set("episode", e);
                        }
                    }
                    if util::is_set(&c.imdb_id) {
                        p.set("type", "imdb");
                        p.set("query", c.full_imdb_id().unwrap_or_default());
                    } else {
                        p.set("type", "name");
                        p.set("query", query);
                    }
                }
                self.request(c, caps, p)
            }
            Kind::Movie => {
                let mut p = Nvc::new();
                if util::is_set(&c.imdb_id) {
                    p.set("action", "search-torrents");
                    p.set("type", "imdb");
                    p.set("query", c.full_imdb_id().unwrap_or_default());
                } else {
                    p = Self::by_name(c);
                }
                self.request(c, caps, p)
            }
            _ => self.request(c, caps, Self::by_name(c)),
        }
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        if r.status != 200 {
            return Err(ParseError::Indexer(format!(
                "Unexpected response status {} code from indexer request",
                super::gazelle::status_name(r.status)
            )));
        }
        let content = r.content();
        if content.starts_with("{\"error\"") {
            if let Some(error) = util::json_of(&r.data).ok().filter(Value::is_object) {
                return Err(ParseError::Indexer(format!(
                    "Unexpected response from indexer request: {}",
                    util::text(&error, "error").unwrap_or_default()
                )));
            }
        }
        let content_type = r.content_type().unwrap_or("");
        if !content_type.contains(ACCEPT_JSON) {
            return Err(ParseError::Indexer(format!(
                "Unexpected response header {content_type} from indexer request, expected {ACCEPT_JSON}"
            )));
        }
        let json = util::json_of(&r.data).map_err(ParseError::Other)?;
        let rows = json
            .as_array()
            .ok_or_else(|| ParseError::Other("the answer is not a list of torrents".into()))?;
        let mut out = Vec::new();
        for row in rows {
            let free = util::flag(row, "freeleech");
            if self.freeleech_only && !free {
                continue;
            }
            let id = util::int(row, "id").to_string();
            let mut imdb = 0i64;
            if let Some(i) = util::text(row, "imdb").filter(|i| i.chars().count() > 2) {
                imdb = i.trim_start_matches('t').parse::<i32>().unwrap_or(0) as i64;
            }
            let upload = util::text(row, "upload_date").unwrap_or_default();
            let description = util::text(row, "small_description").unwrap_or_default();
            let seeders = util::int(row, "seeders");
            let mut rel = Release::new(Protocol::Torrent);
            rel.guid = Some(format!("FileList-{id}"));
            rel.title = util::text(row, "name");
            rel.size = Some(util::int(row, "size"));
            rel.categories = caps
                .categories
                .map_tracker_desc_to_newznab(&util::text(row, "category").unwrap_or_default());
            let download = add_query_param(&combine_path(&self.base_url, "/download.php"), "id", &id);
            rel.download_url = Some(add_query_param(&download, "passkey", self.passkey.trim()));
            rel.info_url = Some(add_query_param(
                &combine_path(&self.base_url, "/details.php"),
                "id",
                &id,
            ));
            rel.publish_date = Some(util::utc_of_text(&format!("{upload} +02:00")).ok_or_else(|| {
                ParseError::Other(format!(
                    "String '{upload} +0200' was not recognized as a valid DateTime."
                ))
            })?);
            rel.genres = description
                .split(',')
                .map(str::trim)
                .filter(|g| !g.is_empty())
                .map(str::to_string)
                .collect();
            rel.description = Some(description);
            rel.imdb_id = imdb;
            if util::flag(row, "internal") {
                rel.flags.push(INTERNAL);
            }
            rel.files = Some(util::int(row, "files") as i32);
            rel.grabs = Some(util::int(row, "times_completed") as i32);
            rel.torrent = Some(Torrent {
                seeders: Some(seeders as i32),
                peers: Some((util::int(row, "leechers") + seeders) as i32),
                download_volume_factor: Some(if free { 0.0 } else { 1.0 }),
                upload_volume_factor: Some(if util::flag(row, "doubleup") { 2.0 } else { 1.0 }),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(172800),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(out)
    }

    fn cleanup(&self, releases: Vec<Release>, criteria: &Criteria) -> Vec<Release> {
        util::filter_by_query(releases, criteria)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prowlarr::natives::testing;

    fn site_of() -> Box<dyn Site> {
        let settings = serde_json::json!({"baseUrl": "https://filelist.io/", "username": "someuser", "passkey": "somepass"});
        site("FileList", &settings).expect("the class")
    }

    /// `FileListFixture.should_parse_recent_feed_from_FileList`.
    #[test]
    fn filelist_parses_its_recent_feed() {
        let criteria = Criteria {
            kind: Kind::Movie,
            search_type: "movie".into(),
            categories: vec![2000],
            ..Criteria::default()
        };
        let releases = testing::fetch(
            site_of().as_ref(),
            "FileList/recentfeed.json",
            "application/json",
            &criteria,
        );
        assert_eq!(releases.len(), 4);
        let r = &releases[0];
        assert_eq!(
            r.title.as_deref(),
            Some("Storming.Juno.2010.1080p.BluRay.x264-GUACAMOLE")
        );
        assert_eq!(
            r.download_url.as_deref(),
            Some("https://filelist.io/download.php?id=665873&passkey=somepass")
        );
        assert_eq!(
            r.info_url.as_deref(),
            Some("https://filelist.io/details.php?id=665873")
        );
        assert_eq!(r.comment_url, None);
        assert_eq!(
            r.publish_date.map(|d| d.to_rfc3339()).as_deref(),
            Some("2020-01-25T20:20:19+00:00")
        );
        assert_eq!(r.size, Some(8300512414));
        let t = r.torrent.as_ref().expect("a torrent");
        assert_eq!(t.info_hash, None);
        assert_eq!(t.magnet_url, None);
        assert_eq!(t.peers, Some(2 + 12));
        assert_eq!(t.seeders, Some(12));
        assert!(releases.iter().any(|r| r.flags.contains(&INTERNAL)));
    }

    fn generator_caps() -> Capabilities {
        let mut caps = site_of().capabilities();
        caps.categories = crate::prowlarr::categories::CapabilitiesCategories::new();
        map_all(
            &mut caps,
            &[("1", "MoviesSD", "Filme SD"), ("2", "MoviesDVD", "Filme DVD")],
        );
        caps
    }

    fn movie(term: &str, imdb: Option<&str>, cats: Vec<i32>) -> Criteria {
        Criteria {
            kind: Kind::Movie,
            search_type: "movie".into(),
            search_term: (!term.is_empty()).then(|| term.to_string()),
            imdb_id: imdb.map(str::to_string),
            categories: cats,
            ..Criteria::default()
        }
    }

    /// `FileListRequestGeneratorFixture`.
    #[test]
    fn the_generator_asks_as_the_original() {
        let site = site_of();
        let caps = generator_caps();
        let feed = site.requests(&movie("", None, vec![2030, 2070]), &caps);
        assert!(feed.first().unwrap().url.contains("&category=1%2C2"));
        let imdb = site.requests(&movie("Star Wars", Some("0076759"), vec![2000]), &caps);
        let url = &imdb.first().unwrap().url;
        assert!(url.contains("type=imdb") && url.contains("query=tt0076759"));
        let name = site.requests(&movie("Star Wars", None, vec![2000]), &caps);
        let url = &name.first().unwrap().url;
        assert!(url.contains("type=name") && url.contains("query=Star+Wars"));
    }
}
