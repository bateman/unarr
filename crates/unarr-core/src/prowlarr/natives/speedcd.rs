//! SpeedCD (`SpeedCD.cs`): its browse pages by path (`/browse/<cat>/q/<term>`),
//! a two-step login through `/checkpoint/` with the token its API hands
//! out, and a page without a `/browse.php` link read as logged out.

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::html::Page;
use super::immortalseed::{coerce_int, form_post, get_bytes, parse_exact, user_pass};
use super::util::{self, ACCEPT_HTML};
use super::{map_all, params, Chain, Login, LoginState, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{self, Response};
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static SPEEDCD: Spec = Spec {
    supports_pagination: true,
    ..Spec::torrent(
        "SpeedCD",
        &[
            "https://speed.cd/",
            "https://speed.click/",
            "https://speeders.me/",
        ],
    )
};

pub struct SpeedCd {
    base_url: String,
    username: String,
    password: String,
    freeleech_only: bool,
    exclude_archives: bool,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "SpeedCD" {
        return None;
    }
    let (username, password) = user_pass(settings);
    Some(Box::new(SpeedCd {
        base_url: super::base_url_of(&SPEEDCD, settings),
        username,
        password,
        freeleech_only: settings["freeleechOnly"].as_bool().unwrap_or(false),
        exclude_archives: settings["excludeArchives"].as_bool().unwrap_or(false),
    }))
}

impl SpeedCd {
    fn root(&self) -> &str {
        self.base_url.trim_end_matches('/')
    }

    /// `GetPagedRequests`.
    fn paged(&self, term: &str, c: &Criteria, caps: &Capabilities, deep: bool) -> Chain {
        let mut parts: Vec<String> = caps.categories.map_to_trackers(&c.categories);
        if self.freeleech_only {
            parts.push("freeleech".into());
        }
        if self.exclude_archives {
            parts.push("norar".into());
        }
        if deep {
            parts.push("deep".into());
        }
        if !term.trim().is_empty() {
            parts.push("q".into());
            parts.push(http::url_encode(term, encoding_rs::UTF_8));
        }
        if let (Some(limit), Some(offset)) = (c.limit.filter(|l| *l > 0), c.offset.filter(|o| *o > 0)) {
            parts.push("p".into());
            parts.push((offset / limit + 1).to_string());
        }
        let url = format!("{}/browse/{}", self.root(), parts.join("/"));
        Chain::single(util::indexer_request(&url, Some(ACCEPT_HTML)))
    }
}

/// `CleanTitle`.
fn clean_title(title: &str) -> String {
    static REQUEST: util::Re = util::Re::new(|| util::regex(r"(?i)\[REQ(UEST)?\]"));
    util::replace_all(&REQUEST, title, "")
        .trim_matches(|c| c == ' ' || c == '.')
        .to_string()
}

impl Site for SpeedCd {
    fn spec(&self) -> &Spec {
        &SPEEDCD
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
        map_all(&mut caps, CATEGORIES);
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        let imdb = c.full_imdb_id().filter(|i| !i.trim().is_empty());
        match c.kind {
            Kind::Movie => {
                let term = imdb
                    .clone()
                    .unwrap_or_else(|| util::sanitized(c.search_term.as_deref()));
                self.paged(term.trim(), c, caps, imdb.is_some())
            }
            Kind::Tv => {
                let mut term = util::sanitized_tv(c);
                if let Some(id) = &imdb {
                    term = id.clone();
                    let episode = util::episode_string(c);
                    if !episode.trim().is_empty() {
                        term.push_str(&format!(" {episode}"));
                        if c.season.is_some() && c.episode.as_deref().is_none_or(|e| e.trim().is_empty()) {
                            term.push('*');
                        }
                    }
                }
                self.paged(term.trim(), c, caps, imdb.is_some())
            }
            _ => self.paged(&util::sanitized(c.search_term.as_deref()), c, caps, false),
        }
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        let page = Page::parse(&r.content());
        let mut out = Vec::new();
        for row in page.qa(page.root(), "div.boxContent > table > tbody > tr") {
            let link = page.q(row, "td:nth-child(2) > div > a[href^=\"/t/\"]");
            let title = link
                .map(|l| clean_title(&page.text(l)))
                .ok_or_else(|| ParseError::Other("Value cannot be null. (Parameter 'input')".into()))?;
            let tail = |sel: &str| {
                page.q_attr(row, sel, "href")
                    .map(|h| h.trim_start_matches('/').to_string())
                    .unwrap_or_default()
            };
            let download = format!(
                "{}{}",
                self.base_url,
                tail("td:nth-child(4) a[href^=\"/download/\"]")
            );
            let info = format!(
                "{}{}",
                self.base_url,
                tail("td:nth-child(2) > div > a[href^=\"/t/\"]")
            );
            let seeders = coerce_int(page.q_text(row, "td:nth-child(8)"))?;
            let leechers = coerce_int(page.q_text(row, "td:nth-child(9)"))?;
            let added = page
                .q_attr(row, "td:nth-child(2) span[class^=\"elapsedDate\"]", "title")
                .map(|t| t.replace(" at", ""))
                .ok_or_else(|| ParseError::Other("Value cannot be null. (Parameter 's')".into()))?;
            let cat = page
                .q_attr(row, "td:nth-child(1) a", "href")
                .and_then(|h| h.split('/').next_back().map(str::to_string))
                .unwrap_or_default();
            let free = page
                .q(row, "td:nth-child(2) span:contains(\"[Freeleech]\")")
                .is_some();
            let published: DateTime<Utc> = parse_exact(&added, "%A, %B %-d, %Y %-I:%M%p")?;
            let mut rel = Release::new(Protocol::Torrent);
            rel.guid = Some(info.clone());
            rel.info_url = Some(info);
            rel.download_url = Some(download);
            rel.title = Some(title);
            rel.categories = caps.categories.map_tracker_to_newznab(&cat);
            rel.publish_date = Some(published);
            rel.size = Some(get_bytes(page.q_text(row, "td:nth-child(6)"))?);
            rel.grabs = Some(coerce_int(page.q_text(row, "td:nth-child(7)"))?);
            rel.torrent = Some(Torrent {
                seeders: Some(seeders),
                peers: Some(seeders + leechers),
                download_volume_factor: Some(if free { 0.0 } else { 1.0 }),
                upload_volume_factor: Some(1.0),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(259200),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(out)
    }

    fn login_needed(&self, r: &Response) -> bool {
        !r.content().contains("/browse.php")
    }

    fn has_login(&self) -> bool {
        true
    }

    fn login(&self, state: &LoginState<'_>) -> Result<Login, ParseError> {
        static TOKEN: util::Re = util::Re::new(|| util::regex(r#"name=\\"a\\" value=\\"([^"]+)\\""#));
        match state.answers {
            [] => Ok(Login::Send {
                request: form_post(
                    &format!("{}/checkpoint/API", self.root()),
                    &[("username", &self.username)],
                ),
                auth: true,
            }),
            [login_page] => {
                let token = util::group(&TOKEN, &login_page.content(), 1)
                    .ok_or_else(|| ParseError::Auth("Error parsing the login form".into()))?;
                let mut r = form_post(
                    &format!("{}/checkpoint/", self.root()),
                    &[("pwd", &self.password), ("a", &token)],
                );
                r.set_cookies(&login_page.cookies);
                Ok(Login::Send {
                    request: r,
                    auth: true,
                })
            }
            [.., last] => {
                if self.login_needed(last) {
                    let content = last.content();
                    let page = Page::parse(&content);
                    let mut message = page.q_text(page.root(), "h5").map(|t| t.trim().to_string());
                    if content.contains("Wrong Captcha!") {
                        message = Some("Captcha required due to a failed login attempt. Login via a browser to whitelist your IP and then reconfigure Prowlarr.".into());
                    }
                    return Err(ParseError::Auth(
                        message.unwrap_or_else(|| "Unknown error message, please report.".into()),
                    ));
                }
                Ok(Login::Done(Some(last.cookies.clone())))
            }
        }
    }
}

const CATEGORIES: &[(&str, &str, &str)] = &[
    ("1", "MoviesOther", "Movies/XviD"),
    ("42", "Movies", "Movies/Packs"),
    ("32", "Movies", "Movies/Kids"),
    ("43", "MoviesHD", "Movies/HD"),
    ("47", "Movies", "Movies/DiVERSiTY"),
    ("28", "MoviesBluRay", "Movies/B-Ray"),
    ("48", "Movies3D", "Movies/3D"),
    ("40", "MoviesDVD", "Movies/DVD-R"),
    ("56", "Movies", "Movies/Anime"),
    ("50", "TVSport", "TV/Sports"),
    ("52", "TVHD", "TV/B-Ray"),
    ("53", "TVSD", "TV/DVD-R"),
    ("41", "TV", "TV/Packs"),
    ("55", "TV", "TV/Kids"),
    ("57", "TV", "TV/DiVERSiTY"),
    ("49", "TVHD", "TV/HD"),
    ("2", "TVSD", "TV/Episodes"),
    ("30", "TVAnime", "TV/Anime"),
    ("25", "PCISO", "Games/PC ISO"),
    ("39", "ConsoleWii", "Games/Wii"),
    ("45", "ConsolePS3", "Games/PS3"),
    ("35", "Console", "Games/Nintendo"),
    ("33", "ConsoleXBox360", "Games/XboX360"),
    ("46", "PCMobileOther", "Mobile"),
    ("24", "PC0day", "Apps/0DAY"),
    ("51", "PCMac", "Mac"),
    ("54", "Books", "Educational"),
    ("27", "Books", "Books-Mags"),
    ("26", "Audio", "Music/Audio"),
    ("3", "Audio", "Music/Flac"),
    ("44", "Audio", "Music/Pack"),
    ("29", "AudioVideo", "Music/Video"),
];
