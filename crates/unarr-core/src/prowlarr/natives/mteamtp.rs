//! M-Team - TP (`Definitions/MTeamTp.cs`): a JSON API on the `api.`
//! host of the site, the key in a header; a download asks the API for a
//! token link first.

use std::time::Duration;

use serde_json::{json, Value};

use super::gazelle::{by_date_desc, status_name};
use super::util::{self, add_query_param, combine_path, ACCEPT_JSON};
use super::{map_all, params, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Method, Request, Response};
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: Spec = Spec {
    page_size: 100,
    rate_limit: Duration::from_secs(5),
    ..Spec::torrent(
        "MTeamTp",
        &[
            "https://kp.m-team.cc/",
            "https://tp.m-team.cc/",
            "https://pt.m-team.cc/",
        ],
    )
};

/// `MTeamTp.UserAgent`.
const USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/87.0.4280.88 Safari/537.35";

/// `_trackerAdultCategories`.
const ADULT: &[i64] = &[
    410, 424, 437, 431, 429, 430, 426, 432, 436, 440, 425, 433, 411, 412, 413,
];

pub struct MTeamTp {
    base_url: String,
    api_key: String,
    freeleech_only: bool,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "MTeamTp" {
        return None;
    }
    Some(Box::new(MTeamTp {
        base_url: super::base_url_of(&SPEC, settings),
        api_key: settings["apiKey"].as_str().unwrap_or("").to_string(),
        freeleech_only: settings["freeleechOnly"].as_bool().unwrap_or(false),
    }))
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Normal,
    Adult,
}

impl MTeamTp {
    /// `BuildApiUrl`: the `api.` host of the site's domain.
    fn api_url(&self) -> String {
        let rest = match self.base_url.find('.') {
            Some(i) => &self.base_url[i + 1..],
            None => self.base_url.as_str(),
        };
        format!("https://api.{rest}")
    }

    /// `GetPagedRequests`: the request of a mode, or none.
    fn pageable(
        &self,
        mode: Mode,
        c: &Criteria,
        caps: &Capabilities,
        term: &str,
        imdb: Option<String>,
    ) -> Vec<Request> {
        let mut mapping: Vec<i64> = Vec::new();
        for cat in caps.categories.map_to_trackers(&c.categories) {
            if let Ok(n) = cat.parse::<i64>() {
                if !mapping.contains(&n) {
                    mapping.push(n);
                }
            }
        }
        let adult: Vec<i64> = mapping.iter().copied().filter(|c| ADULT.contains(c)).collect();
        let normal: Vec<i64> = mapping.iter().copied().filter(|c| !adult.contains(c)).collect();
        match mode {
            Mode::Adult if !adult.is_empty() => vec![self.search_request(mode, &adult, term, imdb)],
            Mode::Normal if mapping.is_empty() || !normal.is_empty() => {
                vec![self.search_request(mode, &normal, term, imdb)]
            }
            _ => Vec::new(),
        }
    }

    /// `BuildSearchRequest`.
    fn search_request(&self, mode: Mode, cats: &[i64], term: &str, imdb: Option<String>) -> Request {
        let url = combine_path(&self.api_url(), "/api/torrent/search");
        let mut r = Request::new(Method::Post, url);
        r.set_header("x-api-key", Some(&self.api_key));
        r.set_header("Accept", Some(ACCEPT_JSON));
        r.set_header("User-Agent", Some(USER_AGENT));
        let mut body: Vec<(&str, Value)> = vec![
            (
                "mode",
                json!(if mode == Mode::Normal { "normal" } else { "adult" }),
            ),
            (
                "categories",
                json!(cats.iter().map(i64::to_string).collect::<Vec<_>>()),
            ),
        ];
        if self.freeleech_only {
            body.push(("discount", json!("FREE")));
        }
        if let Some(i) = imdb.filter(|i| !i.trim().is_empty()) {
            body.push(("imdb", json!(i.trim())));
        }
        if !term.trim().is_empty() {
            body.push(("keyword", json!(term.trim())));
        }
        body.push(("pageNumber", json!(1)));
        body.push(("pageSize", json!(100)));
        r.body = Some(("application/json".into(), util::indented_json(&body).into_bytes()));
        r
    }
}

impl Site for MTeamTp {
    fn spec(&self) -> &Spec {
        &SPEC
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            tv: params(&["q", "season", "ep", "imdbId"]),
            movie: params(&["q", "imdbId"]),
            music: params(&["q"]),
            book: params(&["q"]),
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("401", "MoviesSD", "Movie(電影)/SD"),
                ("419", "MoviesHD", "Movie(電影)/HD"),
                ("420", "MoviesDVD", "Movie(電影)/DVDiSo"),
                ("421", "MoviesBluRay", "Movie(電影)/Blu-Ray"),
                ("439", "MoviesHD", "Movie(電影)/Remux"),
                ("403", "TVSD", "TV Series(影劇/綜藝)/SD"),
                ("402", "TVHD", "TV Series(影劇/綜藝)/HD"),
                ("438", "TVHD", "TV Series(影劇/綜藝)/BD"),
                ("435", "TVSD", "TV Series(影劇/綜藝)/DVDiSo"),
                ("404", "TVDocumentary", "紀錄教育"),
                ("434", "Audio", "Music(無損)"),
                ("406", "AudioVideo", "MV(演唱)"),
                ("423", "PCGames", "PCGame(PC遊戲)"),
                ("448", "ConsoleOther", "TvGame(TV遊戲)"),
                ("405", "TVAnime", "Anime(動畫)"),
                ("453", "TVAnime", "Anime(動畫)/BluRay"),
                ("407", "TVSport", "Sports(運動)"),
                ("427", "BooksEBook", "Study/Edu ebook(教育書面)"),
                ("422", "PC0day", "Software(軟體)"),
                ("442", "AudioAudiobook", "Study/Edu audio(教育音檔)"),
                ("451", "MoviesOther", "教育影片"),
                ("409", "Other", "Misc(其他)"),
                ("410", "XXX", "AV(有碼)/HD Censored"),
                ("424", "XXXSD", "AV(有碼)/SD Censored"),
                ("437", "XXXDVD", "AV(有碼)/DVDiSo Censored"),
                ("431", "XXX", "AV(有碼)/Blu-Ray Censored"),
                ("429", "XXX", "AV(無碼)/HD Uncensored"),
                ("430", "XXXSD", "AV(無碼)/SD Uncensored"),
                ("426", "XXXDVD", "AV(無碼)/DVDiSo Uncensored"),
                ("432", "XXX", "AV(無碼)/Blu-Ray Uncensored"),
                ("436", "XXX", "AV(網站)/0Day"),
                ("440", "XXX", "AV(Gay)/HD"),
                ("425", "XXX", "IV(寫真影集)/Video Collection"),
                ("433", "XXXImageSet", "IV(寫真圖集)/Picture Collection"),
                ("411", "XXX", "H-Game(遊戲)"),
                ("412", "XXX", "H-Anime(動畫)"),
                ("413", "XXX", "H-Comic(漫畫)"),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        let mut chain = Chain::default();
        let term = util::sanitized(c.search_term.as_deref());
        match c.kind {
            Kind::Movie => chain.add(self.pageable(Mode::Normal, c, caps, &term, c.full_imdb_id())),
            Kind::Tv => {
                chain.add(self.pageable(Mode::Normal, c, caps, &util::sanitized_tv(c), c.full_imdb_id()))
            }
            Kind::Basic => {
                chain.add(self.pageable(Mode::Normal, c, caps, &term, None));
                chain.add(self.pageable(Mode::Adult, c, caps, &term, None));
            }
            _ => chain.add(self.pageable(Mode::Normal, c, caps, &term, None)),
        }
        chain
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        if r.status != 200 {
            return Err(ParseError::Indexer(format!(
                "Unexpected response status {} code from indexer request",
                status_name(r.status)
            )));
        }
        let content_type = r.content_type().unwrap_or("");
        if !content_type.contains(ACCEPT_JSON) {
            return Err(ParseError::Indexer(format!(
                "Unexpected response header {content_type} from indexer request, expected {ACCEPT_JSON}"
            )));
        }
        let json = util::json_of(&r.data).map_err(|_| {
            ParseError::Indexer("Invalid response received from M-Team, not a valid JSON".into())
        })?;
        let torrents = util::prop(&json, "data")
            .and_then(|d| util::prop(d, "data"))
            .and_then(Value::as_array);
        let Some(torrents) = torrents else {
            if let Some(m) = util::text(&json, "message").filter(|m| !m.trim().is_empty()) {
                if m.to_uppercase() != "SUCCESS" {
                    return Err(ParseError::Indexer(format!(
                        "Invalid response received from M-Team. Response from API: {m}"
                    )));
                }
            }
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for t in torrents {
            let id = util::parse_long(util::text(t, "id").as_deref())?;
            let info = format!("{}/detail/{id}", self.base_url.trim_end_matches('/'));
            let status = util::prop(t, "status").cloned().unwrap_or(Value::Null);
            let seeders = util::parse_long(util::text(&status, "seeders").as_deref())?;
            let leechers = util::parse_long(util::text(&status, "leechers").as_deref())?;
            let discount = util::text(&status, "discount")
                .ok_or_else(|| {
                    ParseError::Other("Object reference not set to an instance of an object.".into())
                })?
                .to_uppercase();
            static SPACES: util::Re = util::Re::new(|| util::regex(r"\s+"));
            let mut release = Release::new(Protocol::Torrent);
            release.guid = Some(info.clone());
            release.title = Some(
                util::replace_all(&SPACES, &util::text(t, "name").unwrap_or_default(), " ")
                    .trim()
                    .to_string(),
            );
            release.info_url = Some(info);
            release.download_url = Some(add_query_param(
                &combine_path(&self.api_url(), "/api/torrent/genDlToken"),
                "id",
                &id.to_string(),
            ));
            release.categories = caps
                .categories
                .map_tracker_to_newznab(&util::text(t, "category").unwrap_or_default());
            release.description = util::text(t, "smallDescr");
            release.files = Some(util::parse_long(util::text(t, "numfiles").as_deref())? as i32);
            release.size = Some(util::parse_long(util::text(t, "size").as_deref())?);
            release.grabs = Some(util::parse_long(util::text(&status, "timesCompleted").as_deref())? as i32);
            release.publish_date = util::text(&status, "createdDate").and_then(|d| {
                chrono::NaiveDateTime::parse_from_str(&d, "%Y-%m-%d %H:%M:%S")
                    .ok()
                    .map(|n| n.and_utc() - chrono::Duration::hours(8))
            });
            release.torrent = Some(Torrent {
                seeders: Some(seeders as i32),
                peers: Some((seeders + leechers) as i32),
                download_volume_factor: Some(match discount.as_str() {
                    "FREE" | "_2X_FREE" => 0.0,
                    "PERCENT_50" | "_2X_PERCENT_50" => 0.5,
                    "PERCENT_70" => 0.3,
                    _ => 1.0,
                }),
                upload_volume_factor: Some(match discount.as_str() {
                    "_2X_FREE" | "_2X_PERCENT_50" => 2.0,
                    _ => 1.0,
                }),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(172800),
                ..Torrent::default()
            });
            out.push(release);
        }
        Ok(by_date_desc(out))
    }

    fn login_needed(&self, _response: &Response) -> bool {
        false
    }

    fn download_lookup(&self, link: &str, _cookies: Option<&[(String, String)]>) -> Option<Request> {
        let mut r = Request::new(Method::Post, link);
        r.set_header("x-api-key", Some(&self.api_key));
        r.set_header("Accept", Some(ACCEPT_JSON));
        r.set_header("User-Agent", Some(USER_AGENT));
        Some(r)
    }

    fn download_link(&self, link: &str, answer: &Response) -> Result<String, ParseError> {
        let json = util::json_of(&answer.data).map_err(|_| {
            ParseError::Other("Invalid response received from M-Team, not a valid JSON".into())
        })?;
        util::text(&json, "data")
            .filter(|d| !d.trim().is_empty())
            .ok_or_else(|| ParseError::Other(format!("Unable to find download link for: {link}")))
    }

    fn download_request(
        &self,
        link: &str,
        _cookies: Option<&[(String, String)]>,
    ) -> Result<Request, ParseError> {
        let mut r = Request::new(Method::Get, link);
        r.allow_auto_redirect = true;
        r.set_header("User-Agent", Some(USER_AGENT));
        Ok(r)
    }
}
