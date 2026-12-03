//! RevolutionTT (`Definitions/RevolutionTT.cs`): a private tracker read
//! from its `browse.php` page, logged in by the login page's cookies and a
//! form.

use serde_json::Value;

use super::html::Page;
use super::torrentbytes::{bytes, inner_html, int, must, parse_exact};
use super::util::{self, Nvc, ACCEPT_HTML};
use super::{map_all, params, Chain, Login, LoginState, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Method, Request, Response};
use crate::prowlarr::cardigann::parseutil;
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{imdb_number, Criteria, Kind};

static SPEC: Spec = Spec {
    legacy_urls: &["https://revolutiontt.me/"],
    ..Spec::torrent("RevolutionTT", &["https://revott.me/"])
};

pub struct RevolutionTT {
    base_url: String,
    username: String,
    password: String,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "RevolutionTT" {
        return None;
    }
    let s = |k: &str| settings[k].as_str().unwrap_or("").to_string();
    Some(Box::new(RevolutionTT {
        base_url: super::base_url_of(&SPEC, settings),
        username: s("username"),
        password: s("password"),
    }))
}

impl RevolutionTT {
    /// `GetPagedRequests`.
    fn request(&self, term: &str, categories: &[i32], imdb: Option<&str>, caps: &Capabilities) -> Chain {
        let mut qc = Nvc::of(&[("incldead", "1")]);
        match imdb.filter(|i| !i.trim().is_empty()) {
            Some(imdb) => {
                qc.add("titleonly", "0");
                qc.add("search", imdb);
            }
            None => {
                qc.add("titleonly", "1");
                qc.add("search", term);
            }
        }
        for cat in caps.categories.map_to_trackers(categories) {
            qc.add(&format!("c{cat}"), "1");
        }
        let url = format!("{}browse.php?{}", self.base_url, qc.query_string());
        let mut r = util::indexer_request(&url, Some(ACCEPT_HTML));
        r.allow_auto_redirect = false;
        Chain::single(r)
    }
}

impl Site for RevolutionTT {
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
            book: params(&["q"]),
            ..Capabilities::default()
        };
        let list: Vec<(&str, &str, &str)> = [
            ("23", "TVAnime"),
            ("22", "PC0day"),
            ("1", "PCISO"),
            ("36", "Books"),
            ("36", "BooksEBook"),
            ("4", "PCGames"),
            ("21", "PCGames"),
            ("16", "ConsolePS3"),
            ("40", "ConsoleWii"),
            ("39", "ConsoleXBox360"),
            ("35", "ConsoleNDS"),
            ("34", "ConsolePSP"),
            ("2", "PCMac"),
            ("10", "MoviesBluRay"),
            ("20", "MoviesDVD"),
            ("12", "MoviesHD"),
            ("44", "MoviesOther"),
            ("11", "MoviesSD"),
            ("19", "MoviesSD"),
            ("6", "Audio"),
            ("8", "AudioLossless"),
            ("46", "AudioOther"),
            ("29", "AudioVideo"),
            ("43", "TVOther"),
            ("42", "TVHD"),
            ("45", "TVOther"),
            ("41", "TVSD"),
            ("7", "TVSD"),
            ("9", "XXX"),
            ("49", "XXX"),
            ("47", "XXXDVD"),
            ("48", "XXX"),
        ]
        .iter()
        .map(|(id, cat)| (*id, *cat, ""))
        .collect();
        map_all(&mut caps, &list);
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        let term = util::sanitized(c.search_term.as_deref());
        match c.kind {
            Kind::Movie => self.request(&term, &c.categories, c.full_imdb_id().as_deref(), caps),
            Kind::Tv => self.request(
                &util::sanitized_tv(c),
                &c.categories,
                c.full_imdb_id().as_deref(),
                caps,
            ),
            _ => self.request(&term, &c.categories, None, caps),
        }
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        let page = Page::parse(&r.content());
        let mut out = Vec::new();
        for row in page
            .qa(page.root(), "#torrents-table > tbody > tr")
            .into_iter()
            .skip(1)
        {
            let details_link = must(&page, row, ".br_right > a")?;
            let details = format!(
                "{}{}",
                self.base_url,
                page.attr(details_link, "href").unwrap_or_default()
            );
            let mut title = page.text(must(&page, details_link, "b")?);
            if let Some(rest) = title.strip_prefix("[REQ] ") {
                title = rest.to_string();
            }
            let Some(q_link) = page.q(row, "td:nth-child(4) > a") else {
                continue;
            };
            let link = format!(
                "{}{}",
                self.base_url,
                page.attr(q_link, "href").unwrap_or_default()
            );
            let date = page
                .text(must(&page, row, "td:nth-child(6) nobr")?)
                .trim()
                .to_string();
            let published = parse_exact(&date, "yyyy-MM-ddHH:mm:ss")?;
            let size_html = inner_html(&page, must(&page, row, "td:nth-child(7)")?);
            let size = bytes(size_html.split('<').next().unwrap_or("").trim())?;
            let files = parseutil::get_long_from_string(&page.text(must(&page, row, "td:nth-child(7) > a")?))
                .map_err(ParseError::Other)?;
            let grabs = parseutil::get_long_from_string(&page.text(must(&page, row, "td:nth-child(8)")?))
                .map_err(ParseError::Other)?;
            let seeders = int(&page.text(must(&page, row, "td:nth-child(9)")?))?;
            let leechers = int(&page.text(must(&page, row, "td:nth-child(10)")?))?;
            let category = page
                .attr(must(&page, row, ".br_type > a")?, "href")
                .unwrap_or_default()
                .replace("browse.php?cat=", "");
            let imdb = page
                .q_attr(row, "a[href*=\"www.imdb.com/\"]", "href")
                .and_then(|h| imdb_number(h.split('/').next_back()));
            let nullable = || ParseError::Other("Nullable object must have a value.".into());
            let mut release = Release::new(Protocol::Torrent);
            release.info_url = Some(details.clone());
            release.guid = Some(details);
            release.title = Some(title);
            release.download_url = Some(link);
            release.publish_date = Some(published);
            release.size = Some(size);
            release.grabs = Some(grabs.ok_or_else(nullable)? as i32);
            release.files = Some(files.ok_or_else(nullable)? as i32);
            release.categories = caps.categories.map_tracker_to_newznab(&category);
            release.imdb_id = imdb.unwrap_or(0) as i64;
            release.torrent = Some(Torrent {
                seeders: Some(seeders),
                peers: Some(seeders + leechers),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(172800),
                upload_volume_factor: Some(1.0),
                download_volume_factor: Some(1.0),
                ..Torrent::default()
            });
            out.push(release);
        }
        Ok(out)
    }

    fn login_needed(&self, r: &Response) -> bool {
        r.has_redirect() || !r.content().contains("/logout.php")
    }

    fn has_login(&self) -> bool {
        true
    }

    fn login(&self, state: &LoginState<'_>) -> Result<Login, ParseError> {
        match state.answers {
            [] => {
                let mut r = Request::new(Method::Get, format!("{}login.php", self.base_url));
                r.allow_auto_redirect = true;
                Ok(Login::Send {
                    request: r,
                    auth: true,
                })
            }
            [page] => {
                let mut r = Request::new(Method::Post, format!("{}takelogin.php", self.base_url));
                r.allow_auto_redirect = true;
                r.set_cookies(&page.cookies);
                r.set_form(&[
                    ("username".into(), self.username.clone()),
                    ("password".into(), self.password.clone()),
                ]);
                r.set_header("Content-Type", Some("application/x-www-form-urlencoded"));
                Ok(Login::Send {
                    request: r,
                    auth: true,
                })
            }
            [.., last] => {
                if last.content().contains("/logout.php") {
                    Ok(Login::Done(Some(last.cookies.clone())))
                } else {
                    Err(ParseError::Auth("RevolutionTT authentication failed".into()))
                }
            }
        }
    }
}
