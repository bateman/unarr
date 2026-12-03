//! NorBits (`NorBits.cs`): `browse.php` scraped by its `#torrentTable`,
//! a login that visits the index and the login page before posting the
//! form (with a 2FA code), and fails unless the site leaves a `uid`
//! cookie.

use serde_json::Value;

use super::html::Page;
use super::immortalseed::{coerce_int, form_post, get_bytes, parse_exact, user_pass};
use super::util::{self, Nvc, ACCEPT_HTML};
use super::{map_all, params, Chain, Login, LoginState, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{self, Method, Request, Response};
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static NORBITS: Spec = Spec::torrent("NorBits", &["https://norbits.net/"]);

pub struct NorBits {
    base_url: String,
    username: String,
    password: String,
    code: String,
    full_search: bool,
    freeleech_only: bool,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "NorBits" {
        return None;
    }
    let (username, password) = user_pass(settings);
    Some(Box::new(NorBits {
        base_url: super::base_url_of(&NORBITS, settings),
        username,
        password,
        code: settings["twoFactorAuthCode"].as_str().unwrap_or("").to_string(),
        full_search: settings["useFullSearch"].as_bool().unwrap_or(false),
        freeleech_only: settings["freeLeechOnly"].as_bool().unwrap_or(false),
    }))
}

impl NorBits {
    fn root(&self) -> &str {
        self.base_url.trim_end_matches('/')
    }

    /// `GetPagedRequests`.
    fn paged(&self, term: &str, c: &Criteria, caps: &Capabilities, imdb: Option<String>) -> Chain {
        let mut p = Nvc::new();
        p.add("incldead", "1");
        p.add("fullsearch", if self.full_search { "1" } else { "0" });
        p.add("scenerelease", "0");
        if self.freeleech_only {
            p.set("FL", "1");
        }
        let search = match imdb.filter(|i| !i.trim().is_empty()) {
            Some(id) => format!("imdbsearch={id}"),
            None if !term.trim().is_empty() => {
                format!("search={}", http::url_encode(term, encoding_rs::UTF_8))
            }
            None => "search=".into(),
        };
        let mut url = format!("{}/browse.php?{search}&{}", self.root(), p.query_string());
        let cats = caps.categories.map_to_trackers(&c.categories);
        if !cats.is_empty() {
            url.push('&');
            url.push_str(&cats.join("&"));
        }
        Chain::single(util::indexer_request(&url, Some(ACCEPT_HTML)))
    }
}

impl Site for NorBits {
    fn spec(&self) -> &Spec {
        &NORBITS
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
        map_all(&mut caps, CATEGORIES);
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        match c.kind {
            Kind::Movie => self.paged(
                &util::sanitized(c.search_term.as_deref()),
                c,
                caps,
                c.full_imdb_id(),
            ),
            Kind::Tv => self.paged(&util::sanitized_tv(c), c, caps, c.full_imdb_id()),
            _ => self.paged(&util::sanitized(c.search_term.as_deref()), c, caps, None),
        }
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        let page = Page::parse(&r.content());
        let mut out = Vec::new();
        for row in page
            .qa(page.root(), "#torrentTable > tbody > tr")
            .into_iter()
            .skip(1)
        {
            let tail = |h: Option<String>| {
                h.map(|h| h.trim_start_matches('/').to_string())
                    .unwrap_or_default()
            };
            let link = format!(
                "{}{}",
                self.base_url,
                tail(page.q_attr(row, "td:nth-of-type(2) > a[href*=\"download.php?id=\"]", "href"))
            );
            let details_node = page.q(row, "td:nth-of-type(2) > a[href*=\"details.php?id=\"]");
            let title = details_node
                .and_then(|d| page.attr(d, "title"))
                .map(|t| t.trim().to_string());
            let details = format!(
                "{}{}",
                self.base_url,
                tail(details_node.and_then(|d| page.attr(d, "href")))
            );
            let category = page
                .q_attr(row, "td:nth-of-type(1) a[href*=\"main_cat[]\"]", "href")
                .and_then(|h| {
                    let query = h.split('?').next_back().unwrap_or("").to_string();
                    query
                        .split('&')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .find(|x| x.to_lowercase().starts_with("main_cat[]="))
                        .map(str::to_string)
                });
            let cell = |n: u32| page.q_text(row, &format!("td:nth-of-type({n})"));
            let seeders = coerce_int(cell(9))?;
            let leechers = coerce_int(cell(10))?;
            let grabs = page.q(row, "td:nth-of-type(8)").and_then(|td| {
                page.doc
                    .children(td)
                    .first()
                    .map(|n| page.text(*n).trim().to_string())
            });
            let date = cell(5)
                .map(|t| t.trim().to_string())
                .ok_or_else(|| ParseError::Other("Value cannot be null. (Parameter 's')".into()))?;
            let mut rel = Release::new(Protocol::Torrent);
            rel.guid = Some(details.clone());
            rel.info_url = Some(details);
            rel.download_url = Some(link);
            rel.title = title;
            rel.categories = category
                .map(|c| caps.categories.map_tracker_to_newznab(&c))
                .unwrap_or_default();
            rel.size = Some(get_bytes(cell(7))?);
            rel.files = Some(coerce_int(
                page.q_text(row, "td:nth-of-type(3) > a")
                    .map(|t| t.trim().to_string()),
            )?);
            rel.grabs = Some(coerce_int(grabs)?);
            rel.publish_date = Some(parse_exact(&date, "%Y-%m-%d%H:%M:%S")?);
            if let Some(genres) = page.q_text(row, "span.genres").filter(|g| !g.is_empty()) {
                let genres = genres
                    .trim()
                    .replace('\u{a0}', " ")
                    .replace(['(', ')'], "")
                    .replace(" | ", ",");
                rel.genres = genres
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
                rel.description = Some(genres);
            }
            let imdb = page
                .q_attr(row, "a[href*=\"imdb.com/title/tt\"]", "href")
                .and_then(|h| h.trim_end_matches('/').split('/').next_back().map(str::to_string));
            rel.imdb_id = crate::prowlarr::search::imdb_number(imdb.as_deref()).unwrap_or(0) as i64;
            let down = if page.q(row, "img[title=\"100% freeleech\"]").is_some() {
                0.0
            } else if page.q(row, "img[title=\"Halfleech\"]").is_some() {
                0.5
            } else if page.q(row, "img[title=\"90% Freeleech\"]").is_some() {
                0.1
            } else {
                1.0
            };
            rel.torrent = Some(Torrent {
                seeders: Some(seeders),
                peers: Some(seeders + leechers),
                download_volume_factor: Some(down),
                upload_volume_factor: Some(1.0),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(172800),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(out)
    }

    fn login_needed(&self, r: &Response) -> bool {
        !r.content().contains("logout.php")
    }

    fn has_login(&self) -> bool {
        true
    }

    fn login(&self, state: &LoginState<'_>) -> Result<Login, ParseError> {
        let login_url = format!("{}/login.php", self.root());
        let get = |url: &str| {
            let mut r = Request::new(Method::Get, url);
            r.allow_auto_redirect = true;
            r
        };
        match state.answers {
            [] => Ok(Login::Send {
                request: get(&self.base_url),
                auth: true,
            }),
            [index] => {
                let mut r = get(&login_url);
                r.set_cookies(&index.cookies);
                Ok(Login::Send {
                    request: r,
                    auth: true,
                })
            }
            [index, _] => {
                let mut r = form_post(
                    &format!("{}/takelogin.php", self.root()),
                    &[
                        ("username", &self.username),
                        ("password", &self.password),
                        ("code", &self.code),
                        ("logout", "no"),
                        ("returnto", "/"),
                    ],
                );
                r.suppress_http_error = true;
                r.set_cookies(&index.cookies);
                r.set_header("Referer", Some(&login_url));
                Ok(Login::Send {
                    request: r,
                    auth: true,
                })
            }
            [.., last] => {
                if !last.cookies.iter().any(|(k, _)| k == "uid") {
                    return Err(ParseError::Auth("Login failed".into()));
                }
                Ok(Login::Done(Some(last.cookies.clone())))
            }
        }
    }
}

const CATEGORIES: &[(&str, &str, &str)] = &[
    ("main_cat[]=1", "Movies", "Filmer"),
    ("main_cat[]=2", "TV", "TV"),
    ("main_cat[]=3", "PC", "Programmer"),
    ("main_cat[]=4", "Console", "Spill"),
    ("main_cat[]=5", "Audio", "Musikk"),
    ("main_cat[]=6", "Books", "Tidsskrift"),
    ("main_cat[]=7", "AudioAudiobook", "Lydbøker"),
    ("main_cat[]=8", "AudioVideo", "Musikkvideoer"),
    ("main_cat[]=40", "AudioOther", "Podcasts"),
];
