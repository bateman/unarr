//! The AvistaZ family (`Definitions/Avistaz`): `AvistazBase`, its request
//! generator and parser, and the sites built on them: AvistaZ, AnimeZ,
//! CinemaZ, ExoticaZ and PrivateHD. Their API is the sites' Jackett API,
//! `api/v1/jackett/torrents`, with a bearer token the login
//! (`api/v1/jackett/auth`, user name, password and PID) hands out and the
//! indexer's settings keep.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};

use super::util::{self, ACCEPT_JSON};
use super::{map_all, params, std_cat, Chain, Login, LoginState, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{query_string, Method, Request, Response};
use crate::prowlarr::categories::IndexerCategory;
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};
use crate::sync::Recover;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Variant {
    AvistaZ,
    AnimeZ,
    CinemaZ,
    ExoticaZ,
    PrivateHd,
}

const fn spec(implementation: &'static str, urls: &'static [&'static str]) -> Spec {
    Spec {
        rate_limit: Duration::from_millis(6100),
        page_size: 50,
        ..Spec::torrent(implementation, urls)
    }
}

static AVISTAZ: Spec = spec("AvistaZ", &["https://avistaz.to/"]);
static ANIMEZ: Spec = spec("AnimeZ", &["https://animez.to/"]);
static CINEMAZ: Spec = spec("CinemaZ", &["https://cinemaz.to/"]);
static EXOTICAZ: Spec = spec("ExoticaZ", &["https://exoticaz.to/"]);
static PRIVATEHD: Spec = spec("PrivateHD", &["https://privatehd.to/"]);

/// An AvistaZ site with its settings (`AvistazSettings`).
pub struct Avistaz {
    variant: Variant,
    spec: &'static Spec,
    base_url: String,
    username: String,
    password: String,
    pid: String,
    freeleech_only: bool,
    /// `Settings.Token`, which a login replaces.
    token: Mutex<String>,
    saved: AtomicBool,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    let (variant, spec) = match implementation {
        "AvistaZ" => (Variant::AvistaZ, &AVISTAZ),
        "AnimeZ" => (Variant::AnimeZ, &ANIMEZ),
        "CinemaZ" => (Variant::CinemaZ, &CINEMAZ),
        "ExoticaZ" => (Variant::ExoticaZ, &EXOTICAZ),
        "PrivateHD" => (Variant::PrivateHd, &PRIVATEHD),
        _ => return None,
    };
    let s = |k: &str| settings[k].as_str().unwrap_or("").to_string();
    Some(Box::new(Avistaz {
        variant,
        spec,
        base_url: super::base_url_of(spec, settings),
        username: s("username"),
        password: s("password"),
        pid: s("pid"),
        freeleech_only: settings["freeleechOnly"].as_bool().unwrap_or(false),
        token: Mutex::new(s("token")),
        saved: AtomicBool::new(false),
    }))
}

impl Avistaz {
    fn token(&self) -> String {
        self.token.lock().recover().clone()
    }

    fn login_url(&self) -> String {
        format!("{}api/v1/jackett/auth", self.base_url)
    }

    /// `GetBasicSearchParameters`, AnimeZ's own included.
    fn basic(&self, c: &Criteria, caps: &Capabilities, genre: Option<&str>) -> Vec<(String, String)> {
        let page_size = self.spec.page_size as i32;
        let limit = page_size.min(c.limit.unwrap_or(page_size)).to_string();
        let mut mapped: Vec<String> = Vec::new();
        for m in caps.categories.map_to_trackers(&c.categories) {
            if !mapped.contains(&m) {
                mapped.push(m);
            }
        }
        let page = match (c.limit.filter(|l| *l > 0), c.offset.filter(|o| *o > 0)) {
            (Some(l), Some(o)) => Some((o / l + 1).to_string()),
            _ => None,
        };
        let mut q: Vec<(String, String)> = Vec::new();
        let mut add = |k: &str, v: &str| q.push((k.to_string(), v.to_string()));
        if self.variant == Variant::AnimeZ {
            add("limit", &limit);
            for m in &mapped {
                add("format[]", m);
            }
            if let Some(p) = &page {
                add("page", p);
            }
            if self.freeleech_only {
                add("freeleech", "1");
            }
            return q;
        }
        add("in", "1");
        add("type", if mapped.len() == 1 { &mapped[0] } else { "0" });
        add("limit", &limit);
        if let Some(p) = &page {
            add("page", p);
        }
        if self.freeleech_only {
            add("discount[]", "1");
        }
        if let Some(g) = genre.filter(|g| !g.trim().is_empty()) {
            add("tags", g);
        }
        let cats = &c.categories;
        if !cats.contains(&2000) && !cats.contains(&5000) && !cats.contains(&3000) {
            if cats.contains(&2045) || cats.contains(&5045) {
                add("video_quality[]", "6");
            }
            if cats.contains(&2040) || cats.contains(&5040) {
                add("video_quality[]", "2");
                add("video_quality[]", "7");
                add("video_quality[]", "3");
            }
            if cats.contains(&2030) || cats.contains(&5030) {
                add("video_quality[]", "1");
            }
        }
        q
    }

    fn request(&self, q: &[(String, String)]) -> Chain {
        let url = format!(
            "{}api/v1/jackett/torrents?{}",
            self.base_url,
            query_string(q, encoding_rs::UTF_8, "&")
        );
        let mut r = util::indexer_request(&url, Some(ACCEPT_JSON));
        r.set_header("Authorization", Some(&format!("Bearer {}", self.token())));
        Chain::single(r)
    }

    /// `GetEpisodeSearchTerm`: AvistaZ has episodes without a season.
    fn episode_term(&self, c: &Criteria) -> String {
        if self.variant == Variant::AvistaZ && c.season.is_none_or(|s| s == 0) && util::is_set(&c.episode) {
            return format!("E{}", c.episode.as_deref().unwrap_or(""));
        }
        util::episode_string(c)
    }

    /// `ParseCategories`.
    fn categories(&self, row: &Value, caps: &Capabilities) -> Result<Vec<IndexerCategory>, ParseError> {
        match self.variant {
            Variant::AnimeZ => Ok(caps
                .categories
                .map_tracker_to_newznab(&util::text(row, "format").unwrap_or_default())),
            Variant::ExoticaZ => {
                let mut out = Vec::new();
                if let Some(Value::Object(m)) = util::prop(row, "category") {
                    for k in m.keys() {
                        out.extend(caps.categories.map_tracker_to_newznab(k));
                    }
                }
                Ok(out)
            }
            _ => {
                let quality = util::text(row, "video_quality").unwrap_or_default();
                let hd = matches!(quality.as_str(), "1080p" | "1080i" | "720p");
                let kind = util::text(row, "type").unwrap_or_default();
                let name = match kind.to_uppercase().as_str() {
                    "MOVIE" if hd => "MoviesHD",
                    "MOVIE" if quality == "2160p" => "MoviesUHD",
                    "MOVIE" => "MoviesSD",
                    "TV-SHOW" if hd => "TVHD",
                    "TV-SHOW" if quality == "2160p" => "TVUHD",
                    "TV-SHOW" => "TVSD",
                    "MUSIC" => "Audio",
                    _ => {
                        return Err(ParseError::Other(format!(
                            "Error parsing Avistaz category type \"{kind}\""
                        )))
                    }
                };
                Ok(vec![std_cat(name)])
            }
        }
    }

    fn languages(row: &Value, name: &str) -> Vec<String> {
        util::items(row, name)
            .iter()
            .filter_map(|l| util::text(l, "language"))
            .collect()
    }
}

impl Site for Avistaz {
    fn spec(&self) -> &Spec {
        self.spec
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            limits_default: Some(50),
            limits_max: Some(50),
            ..Capabilities::default()
        };
        let movies_tv = [
            ("1", "Movies", ""),
            ("1", "MoviesUHD", ""),
            ("1", "MoviesHD", ""),
            ("1", "MoviesSD", ""),
            ("2", "TV", ""),
            ("2", "TVUHD", ""),
            ("2", "TVHD", ""),
            ("2", "TVSD", ""),
        ];
        match self.variant {
            Variant::AvistaZ | Variant::PrivateHd => {
                caps.tv = params(&["q", "season", "ep", "imdbId", "tvdbId", "genre"]);
                caps.movie = params(&["q", "imdbId", "tmdbId", "genre"]);
                map_all(&mut caps, &movies_tv);
            }
            Variant::CinemaZ => {
                caps.tv = params(&["q", "season", "ep", "imdbId", "genre"]);
                caps.movie = params(&["q", "imdbId", "genre"]);
                map_all(&mut caps, &movies_tv);
            }
            Variant::AnimeZ => {
                caps.tv = params(&["q", "season", "ep"]);
                caps.movie = params(&["q"]);
                caps.book = params(&["q"]);
                map_all(
                    &mut caps,
                    &[
                        ("TV", "TVAnime", "Anime > TV"),
                        ("TV_SHORT", "TVAnime", "Anime > TV Short"),
                        ("MOVIE", "Movies", "Anime > Movie"),
                        ("SPECIAL", "TVAnime", "Anime > Special"),
                        ("OVA", "TVAnime", "Anime > OVA"),
                        ("ONA", "TVAnime", "Anime > ONA"),
                        ("MUSIC", "TVAnime", "Anime > Music"),
                        ("MANGA", "BooksComics", "Manga > Manga"),
                        ("NOVEL", "BooksForeign", "Manga > Novel"),
                        ("ONE_SHOT", "BooksForeign", "Manga > One-Shot"),
                    ],
                );
            }
            Variant::ExoticaZ => map_all(
                &mut caps,
                &[
                    ("1", "XXXx264", "Video Clip"),
                    ("2", "XXXPack", "Video Pack"),
                    ("3", "XXXPack", "Siterip Pack"),
                    ("4", "XXXPack", "Pornstar Pack"),
                    ("5", "XXXDVD", "DVD"),
                    ("6", "XXXx264", "BluRay"),
                    ("7", "XXXImageSet", "Photo Pack"),
                    ("8", "XXXImageSet", "Books & Magazines"),
                ],
            ),
        }
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        let term = util::sanitized(c.search_term.as_deref());
        match c.kind {
            Kind::Movie => {
                let mut q = self.basic(c, caps, c.genre.as_deref());
                if util::is_set(&c.imdb_id) {
                    q.push(("imdb".into(), c.full_imdb_id().unwrap_or_default()));
                } else if let Some(t) = c.tmdb_id {
                    q.push(("tmdb".into(), t.to_string()));
                } else {
                    q.push(("search".into(), term.trim().to_string()));
                }
                self.request(&q)
            }
            Kind::Tv => {
                let mut q = self.basic(c, caps, c.genre.as_deref());
                let ep = self.episode_term(c);
                if util::is_set(&c.imdb_id) {
                    q.push(("imdb".into(), c.full_imdb_id().unwrap_or_default()));
                    q.push(("search".into(), ep.trim().to_string()));
                } else if let Some(t) = c.tvdb_id {
                    q.push(("tvdb".into(), t.to_string()));
                    q.push(("search".into(), ep.trim().to_string()));
                } else {
                    q.push(("search".into(), format!("{term} {ep}").trim().to_string()));
                }
                self.request(&q)
            }
            Kind::Book => Chain::default(),
            _ => {
                let mut q = self.basic(c, caps, None);
                q.push(("search".into(), term.trim().to_string()));
                self.request(&q)
            }
        }
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        match r.status {
            404 => return Ok(Vec::new()),
            429 => return Err(ParseError::RequestLimit("API Request Limit Reached".into())),
            401 => {
                let message = util::json_of(&r.data)
                    .ok()
                    .and_then(|v| util::text(&v, "message"));
                return Err(ParseError::Auth(
                    message.unwrap_or_else(|| "Unauthorized request to indexer".into()),
                ));
            }
            200 => {}
            other => {
                return Err(ParseError::Indexer(format!(
                    "Unexpected response status {} code from indexer request",
                    super::gazelle::status_name(other)
                )))
            }
        }
        let content_type = r.content_type().unwrap_or("");
        if !content_type.contains(ACCEPT_JSON) {
            return Err(ParseError::Indexer(format!(
                "Unexpected response header {content_type} from indexer request, expected {ACCEPT_JSON}"
            )));
        }
        let json = util::json_of(&r.data).map_err(ParseError::Other)?;
        let mut out = Vec::new();
        for row in util::items(&json, "data") {
            let details = util::text(row, "url");
            let mut rel = Release::new(Protocol::Torrent);
            rel.guid = details.clone();
            rel.info_url = details;
            rel.title = match self.variant {
                Variant::AnimeZ => util::text(row, "release_title")
                    .filter(|t| !t.trim().is_empty())
                    .or_else(|| util::text(row, "file_name")),
                _ => util::text(row, "file_name"),
            };
            rel.download_url = util::text(row, "download");
            rel.categories = self.categories(row, caps)?;
            let size = util::opt_int(row, "file_size");
            rel.size = size;
            rel.files = util::opt_int(row, "file_count").map(|n| n as i32);
            rel.grabs = util::opt_int(row, "completed").map(|n| n as i32);
            let seed = util::opt_int(row, "seed");
            let leech = util::opt_int(row, "leech");
            let created = util::text(row, "created_at_iso").unwrap_or_default();
            rel.publish_date = Some(util::utc_of_text(&created).ok_or_else(|| {
                ParseError::Other(format!(
                    "String '{created}' was not recognized as a valid DateTime."
                ))
            })?);
            rel.languages = Self::languages(row, "audio");
            rel.subs = Self::languages(row, "subtitle");
            let mut seed_time = 259200i64;
            if let Some(s) = size.filter(|s| *s > 0) {
                let gb = s as f64 / 1024f64.powi(3);
                seed_time = if gb > 50.0 {
                    ((100.0 * gb.ln()) - 219.2023) as i64 * 3600
                } else {
                    259200 + (gb * 7200.0) as i64
                };
            }
            if let Some(info) = util::prop(row, "movie_tv") {
                rel.imdb_id = crate::prowlarr::search::imdb_number(util::text(info, "imdb").as_deref())
                    .unwrap_or(0) as i64;
                let coerce = |k: &str| {
                    util::text(info, k)
                        .filter(|t| !t.trim().is_empty())
                        .and_then(|t| crate::prowlarr::cardigann::parseutil::coerce_int(&t).ok())
                        .unwrap_or(0) as i64
                };
                rel.tmdb_id = coerce("tmdb");
                rel.tvdb_id = coerce("tvdb");
            }
            rel.torrent = Some(Torrent {
                info_hash: util::text(row, "info_hash"),
                seeders: seed.map(|n| n as i32),
                peers: match (leech, seed) {
                    (Some(l), Some(s)) => Some((l + s) as i32),
                    _ => None,
                },
                download_volume_factor: util::float(row, "download_multiply"),
                upload_volume_factor: util::float(row, "upload_multiply"),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(seed_time),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(super::gazelle::by_date_desc(out))
    }

    fn login_needed(&self, r: &Response) -> bool {
        matches!(r.status, 401 | 412)
    }

    fn login(&self, state: &LoginState<'_>) -> Result<Login, ParseError> {
        match state.answers {
            [] => {
                self.saved.store(false, Ordering::SeqCst);
                let mut r = Request::new(Method::Post, self.login_url());
                r.set_form(&[
                    ("username".into(), self.username.clone()),
                    ("password".into(), self.password.clone()),
                    ("pid".into(), self.pid.trim().to_string()),
                ]);
                r.set_header("Accept", Some(ACCEPT_JSON));
                r.suppress_http_error = true;
                Ok(Login::Send {
                    request: r,
                    auth: true,
                })
            }
            [.., last] => {
                if self.saved.load(Ordering::SeqCst) {
                    return Ok(Login::Done(None));
                }
                if matches!(last.status, 401 | 422) {
                    let message = util::json_of(&last.data)
                        .ok()
                        .and_then(|v| util::text(&v, "message"));
                    return Err(ParseError::Auth(
                        message.unwrap_or_else(|| "Unauthorized request to indexer".into()),
                    ));
                }
                if last.has_http_error() {
                    return Err(ParseError::Other(format!(
                        "HTTP request failed: [{}:{}] [POST] at [{}]",
                        last.status,
                        crate::indexers::reason_phrase(last.status),
                        crate::http::redact(&last.request.url)
                    )));
                }
                let token = util::json_of(&last.data)
                    .ok()
                    .filter(Value::is_object)
                    .ok_or_else(|| {
                        ParseError::Other(
                            "Invalid response from AvistaZ, the response is not valid JSON".into(),
                        )
                    })?;
                let token = util::text(&token, "token").unwrap_or_default();
                *self.token.lock().recover() = token.clone();
                self.saved.store(true, Ordering::SeqCst);
                let mut saved = serde_json::Map::new();
                saved.insert("token".into(), json!(token));
                Ok(Login::Save(saved))
            }
        }
    }

    fn modify_request(&self, request: &mut Request, cookies: Option<&[(String, String)]>) {
        request.set_header("Authorization", Some(&format!("Bearer {}", self.token())));
        request.cookies.clear();
        if let Some(c) = cookies {
            request.set_cookies(c);
        }
    }

    fn relogin_on_unauthorized_download(&self) -> bool {
        self.variant == Variant::AnimeZ
    }

    fn download_request(
        &self,
        link: &str,
        cookies: Option<&[(String, String)]>,
    ) -> Result<Request, ParseError> {
        let mut r = Request::new(Method::Get, link);
        if self.variant == Variant::AnimeZ {
            r.set_header("Accept", Some(ACCEPT_JSON));
            r.set_header("Authorization", Some(&format!("Bearer {}", self.token())));
        } else if let Some(c) = cookies {
            r.set_cookies(c);
        }
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prowlarr::natives::testing;

    fn fetch(class: &str, file: &str) -> Vec<Release> {
        let settings = json!({"username": "someuser", "password": "somepass", "pid": "somepid"});
        let site = site(class, &settings).expect("the class");
        let criteria = Criteria {
            kind: Kind::Movie,
            search_type: "movie".into(),
            categories: vec![2000],
            ..Criteria::default()
        };
        testing::fetch(site.as_ref(), file, "application/json", &criteria)
    }

    /// `AvistazFixture.should_parse_recent_feed_from_AvistaZ`.
    #[test]
    fn avistaz_parses_its_recent_feed() {
        let releases = fetch("AvistaZ", "Avistaz/recentfeed.json");
        assert_eq!(releases.len(), 100);
        let r = &releases[0];
        assert_eq!(
            r.title.as_deref(),
            Some("JAPAN SINKS: People of Hope 2021 S01E05 720p NF WEB-DL DDP2.0 x264-SEIKEL")
        );
        assert_eq!(r.protocol, Protocol::Torrent);
        assert_eq!(
            r.download_url.as_deref(),
            Some("https://avistaz.to/rss/download/(removed)/(removed).torrent")
        );
        assert_eq!(
            r.info_url.as_deref(),
            Some("https://avistaz.to/torrent/187240-japan-sinks-people-of-hope-2021-s01e05-720p-nf-web-dl-ddp20-x264-seikel")
        );
        assert_eq!(r.comment_url, None);
        assert_eq!(r.indexer, "AvistaZ");
        assert_eq!(
            r.publish_date.map(|d| d.to_rfc3339()).as_deref(),
            Some("2021-11-14T21:26:21+00:00")
        );
        assert_eq!(r.size, Some(935127615));
        let t = r.torrent.as_ref().expect("a torrent");
        assert_eq!(
            t.info_hash.as_deref(),
            Some("a879261d4e6e792402f92401141a21de70d51bf2")
        );
        assert_eq!(t.magnet_url, None);
        assert_eq!(t.peers, Some(20));
        assert_eq!(t.seeders, Some(20));
        assert_eq!((r.imdb_id, r.tmdb_id, r.tvdb_id), (15569106, 135144, 410548));
        assert_eq!(r.languages, vec!["Japanese".to_string()]);
        assert_eq!(r.subs.len(), 27);
        assert_eq!(r.subs[0], "Arabic");
    }

    /// `ExoticazFixture.should_parse_recent_feed_from_ExoticaZ`.
    #[test]
    fn exoticaz_parses_its_recent_feed() {
        let releases = fetch("ExoticaZ", "Exoticaz/recentfeed.json");
        assert_eq!(releases.len(), 100);
        let r = &releases[0];
        assert_eq!(
            r.title.as_deref(),
            Some("[SSIS-419] My first experience is Yua Mikami. From the day I lost my virginity, I was devoted to sex.")
        );
        assert_eq!(
            r.download_url.as_deref(),
            Some("https://exoticaz.to/rss/download/(removed)/(removed).torrent")
        );
        assert_eq!(
            r.info_url.as_deref(),
            Some("https://exoticaz.to/torrent/64040-ssis-419-my-first-experience-is-yua-mikami-from-the-day-i-lost-my-virginity-i-was-devoted-to-sex")
        );
        assert_eq!(
            r.publish_date.map(|d| d.to_rfc3339()).as_deref(),
            Some("2022-06-11T09:04:50+00:00")
        );
        assert_eq!(r.size, Some(7085405541));
        let t = r.torrent.as_ref().expect("a torrent");
        assert_eq!(t.info_hash.as_deref(), Some("asdjfiasdf54asd7f4a2sdf544asdf"));
        assert_eq!(t.magnet_url, None);
        assert_eq!(t.peers, Some(33));
        assert_eq!(t.seeders, Some(33));
        assert_eq!(r.categories[0].id, 6040);
    }

    /// `PrivateHDFixture.should_parse_recent_feed_from_PrivateHD`.
    #[test]
    fn privatehd_parses_its_recent_feed() {
        let releases = fetch("PrivateHD", "PrivateHD/recentfeed.json");
        assert_eq!(releases.len(), 100);
        let r = &releases[0];
        assert_eq!(
            r.title.as_deref(),
            Some("Godzilla 2014 2160p UHD BluRay REMUX HDR HEVC Atmos-TRiToN")
        );
        assert_eq!(
            r.download_url.as_deref(),
            Some("https://privatehd.to/rss/download/123456789/78506-a879261d4e6e792402f92401141a21de70d51bf2.torrent")
        );
        assert_eq!(
            r.info_url.as_deref(),
            Some("https://privatehd.to/torrent/78506-godzilla-2014-2160p-uhd-bluray-remux-hdr-hevc-atmos-triton")
        );
        assert_eq!(
            r.publish_date.map(|d| d.to_rfc3339()).as_deref(),
            Some("2021-03-21T04:24:49+00:00")
        );
        assert_eq!(r.size, Some(69914591044));
        let t = r.torrent.as_ref().expect("a torrent");
        assert_eq!(
            t.info_hash.as_deref(),
            Some("a879261d4e6e792402f92401141a21de70d51bf2")
        );
        assert_eq!(t.peers, Some(32));
        assert_eq!(t.seeders, Some(27));
        assert_eq!((r.imdb_id, r.tmdb_id, r.tvdb_id), (831387, 124905, 0));
    }
}
