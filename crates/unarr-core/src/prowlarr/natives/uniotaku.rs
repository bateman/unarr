//! UniOtaku (`Uniotaku.cs`): a DataTables JSON answer whose cells are
//! HTML fragments, dates made up a minute apart from now, a login form
//! whose `uid` and `pass` cookies mark the session, and a download that
//! first reads the details page for the file's link.

use chrono::{Duration, Utc};
use serde_json::Value;

use super::html::Page;
use super::immortalseed::{form_post, get_bytes, user_pass};
use super::util::{self, Nvc, ACCEPT_HTML};
use super::{map_all, params, Chain, Login, LoginState, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Method, Request, Response};
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::Criteria;

static UNIOTAKU: Spec = Spec {
    privacy: "semiPrivate",
    ..Spec::torrent("Uniotaku", &["https://tracker.uniotaku.com/"])
};

pub struct Uniotaku {
    base_url: String,
    username: String,
    password: String,
    freeleech_only: bool,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "Uniotaku" {
        return None;
    }
    let (username, password) = user_pass(settings);
    Some(Box::new(Uniotaku {
        base_url: super::base_url_of(&UNIOTAKU, settings),
        username,
        password,
        freeleech_only: settings["freeleechOnly"].as_bool().unwrap_or(false),
    }))
}

/// `JToken.Value<int>()` of a cell: a number, or a number's text.
fn int_cell(v: Option<&Value>) -> Result<Option<i32>, ParseError> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => Ok(n.as_i64().map(|n| n as i32)),
        Some(Value::String(s)) => s
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| ParseError::Other(format!("Could not convert string to integer: {s}."))),
        Some(other) => Err(ParseError::Other(format!("Can not convert {other} to Int32."))),
    }
}

fn text_cell(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

impl Site for Uniotaku {
    fn spec(&self) -> &Spec {
        &UNIOTAKU
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            tv: params(&["q", "season", "ep"]),
            movie: params(&["q"]),
            music: params(&["q"]),
            book: params(&["q"]),
            ..Capabilities::default()
        };
        map_all(&mut caps, CATEGORIES);
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        static SEPARATORS: util::Re = util::Re::new(|| util::regex(r"[ -._]+"));
        let mut term = util::sanitized(c.search_term.as_deref());
        if !term.trim().is_empty() {
            term = format!("%{}%", util::replace_all(&SEPARATORS, &term, "%").trim());
        }
        let mapped = caps.categories.map_to_trackers(&c.categories);
        let mut p = Nvc::new();
        p.add(
            "categoria",
            if mapped.len() == 1 {
                mapped[0].clone()
            } else {
                "0".into()
            },
        );
        p.add("grupo", "0");
        p.add("status", if self.freeleech_only { "1" } else { "0" });
        p.add("ordenar", "0");
        p.add("start", "0");
        p.add("length", "100");
        p.add("search[value]", term);
        p.add("search[regex]", "false");
        let url = format!("{}torrents_.php?{}", self.base_url, p.query_string());
        Chain::single(util::indexer_request(&url, Some(ACCEPT_HTML)))
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        let json: Value = serde_json::from_str(&r.content()).map_err(|e| ParseError::Other(e.to_string()))?;
        let rows = json.get("data").and_then(Value::as_array).ok_or_else(|| {
            ParseError::Other("Object reference not set to an instance of an object.".into())
        })?;
        let mut published = Utc::now();
        let mut out = Vec::new();
        for item in rows {
            let cell = |n: usize| item.get(n);
            let html = |n: usize| Page::parse(&text_cell(cell(n)).unwrap_or_default());
            let details = html(0);
            let category_page = html(1);
            let group_page = html(7);
            let link = details.q(details.root(), "a[href^=\"torrents-details.php?id=\"]");
            let mut title = link.map(|l| details.text(l).trim().to_string());
            let info = format!(
                "{}{}",
                self.base_url,
                link.and_then(|l| details.attr(l, "href")).unwrap_or_default()
            );
            let category = category_page
                .q_attr(category_page.root(), "img[alt]", "alt")
                .map(|a| a.trim().to_string())
                .unwrap_or_else(|| "Anime".into());
            let group = group_page
                .q_text(group_page.root(), "a[href*=\"teams-view.php?id=\"]")
                .map(|t| t.trim().to_string());
            if let Some(g) = group.filter(|g| !g.trim().is_empty()) {
                title = Some(format!("{} [{g}]", title.unwrap_or_default()));
            }
            let seeders = int_cell(cell(3))?;
            let leechers = int_cell(cell(4))?;
            published -= Duration::minutes(1);
            let down = if details
                .q(details.root(), "img[src*=\"images/free.gif\"]")
                .is_some()
            {
                0.0
            } else if details
                .q(details.root(), "img[src*=\"images/silverdownload.gif\"]")
                .is_some()
            {
                0.5
            } else {
                1.0
            };
            let mut rel = Release::new(Protocol::Torrent);
            rel.guid = Some(info.clone());
            rel.info_url = Some(info.clone());
            rel.download_url = Some(info);
            rel.title = title;
            rel.categories = caps.categories.map_tracker_desc_to_newznab(&category);
            rel.size = Some(get_bytes(text_cell(cell(6)))?);
            rel.grabs = int_cell(cell(5))?;
            rel.publish_date = Some(published);
            rel.torrent = Some(Torrent {
                seeders,
                peers: seeders.zip(leechers).map(|(s, l)| s + l),
                download_volume_factor: Some(down),
                upload_volume_factor: Some(1.0),
                minimum_ratio: Some(0.7),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(out)
    }

    fn login_needed(&self, r: &Response) -> bool {
        let has = |name: &str| r.cookies.iter().any(|(k, _)| k == name);
        !has("uid") || !has("pass")
    }

    fn has_login(&self) -> bool {
        true
    }

    fn login(&self, state: &LoginState<'_>) -> Result<Login, ParseError> {
        match state.answers {
            [] => {
                let mut r = form_post(
                    &format!("{}account-login.php", self.base_url),
                    &[
                        ("username", &self.username),
                        ("password", &self.password),
                        ("manter", "1"),
                    ],
                );
                r.allow_auto_redirect = false;
                r.set_header("Content-Type", Some("application/x-www-form-urlencoded"));
                r.set_header("Referer", Some(&self.base_url));
                Ok(Login::Send {
                    request: r,
                    auth: true,
                })
            }
            [.., last] => {
                if self.login_needed(last) {
                    let page = Page::parse(&last.content());
                    let message = page
                        .q_text(page.root(), ".login-content span.text-red")
                        .map(|t| t.trim().to_string())
                        .unwrap_or_else(|| "Unknown error message, please report.".into());
                    return Err(ParseError::Auth(message));
                }
                Ok(Login::Done(Some(last.cookies.clone())))
            }
        }
    }

    fn download_lookup(&self, link: &str, cookies: Option<&[(String, String)]>) -> Option<Request> {
        let mut r = Request::new(Method::Get, link);
        r.set_cookies(cookies.unwrap_or(&[]));
        r.set_header("Accept", Some(ACCEPT_HTML));
        Some(r)
    }

    fn download_link(&self, link: &str, answer: &Response) -> Result<String, ParseError> {
        let page = Page::parse(&answer.content());
        let found = page
            .q_attr(page.root(), "a[href^=\"download.php?id=\"]", "href")
            .map(|h| h.trim().to_string())
            .ok_or_else(|| ParseError::Other(format!("Failed to fetch download link from {link}")))?;
        Ok(format!("{}{found}", self.base_url))
    }
}

const CATEGORIES: &[(&str, &str, &str)] = &[
    ("28", "TVAnime", "Anime"),
    ("47", "MoviesOther", "Filme"),
    ("48", "TVAnime", "OVA"),
    ("49", "BooksComics", "Mangá"),
    ("50", "TVOther", "Dorama"),
    ("51", "Audio", "OST"),
    ("52", "TVAnime", "Anime Completo"),
    ("53", "BooksComics", "Mangá Completo"),
    ("54", "TVOther", "Dorama Completo"),
    ("55", "XXX", "Hentai"),
    ("56", "XXXOther", "H Doujinshi"),
    ("57", "TVOther", "Tokusatsu"),
    ("58", "TVOther", "Live Action"),
];
