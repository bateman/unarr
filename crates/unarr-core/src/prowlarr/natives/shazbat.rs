//! Shazbat (`Definitions/Shazbat.cs`): a private TV tracker scraped from
//! its torrents page, or from its search and the torrents of the shows it
//! finds, logged in by its form.

use std::time::Duration;

use serde_json::Value;

use super::html::{NodeId, Page};
use super::util::{self, ACCEPT_HTML};
use super::{map_all, params, std_cat, Chain, Login, LoginState, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Method, Request, Response};
use crate::prowlarr::cardigann::parseutil;
use crate::prowlarr::release::{Protocol, Release, Torrent, SCENE};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: Spec = Spec {
    legacy_urls: &["https://www.shazbat.tv/"],
    rate_limit: Duration::from_millis(5100),
    ..Spec::torrent("Shazbat", &["https://www.shazbat.tube/"])
};

pub struct Shazbat {
    base_url: String,
    username: String,
    password: String,
    show_pages: Option<i64>,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "Shazbat" {
        return None;
    }
    let s = |k: &str| settings[k].as_str().unwrap_or("").to_string();
    Some(Box::new(Shazbat {
        base_url: super::base_url_of(&SPEC, settings),
        username: s("username"),
        password: s("password"),
        show_pages: settings["showPagesFetchLimit"].as_i64(),
    }))
}

/// `ShazbatRequestGenerator.FixSearchTerm`.
fn fix_search_term(term: &str) -> String {
    static EPISODE: util::Re = util::Re::new(|| util::regex(r"(?i)\b[S|E]\d+\b"));
    static YEAR: util::Re = util::Re::new(|| util::regex(r"(.+)\b\d{4}(\.\d{2}\.\d{2})?\b"));
    static SEPARATORS: util::Re = util::Re::new(|| util::regex(r"[\.\s\(\)\[\]]+"));
    let t = util::replace_all(&EPISODE, term, "");
    let t = util::replace_all(&YEAR, &t, "$1");
    let t = util::replace_all(&SEPARATORS, &t, " ");
    t.to_lowercase().trim().to_string()
}

const GLOBAL_FREELEECH: &str = "span:contains(\"Freeleech until:\"):has(span.datetime)";

impl Shazbat {
    fn login_url(&self) -> String {
        format!("{}login", self.base_url)
    }

    /// `ShazbatParser.ParseResults`.
    fn parse_results(&self, r: &Response, global_freeleech: bool) -> Result<Vec<Release>, ParseError> {
        static INFO: util::Re =
            util::Re::new(|| util::regex(r"\((?<size>\d+)\)\s*:(?<seeders>\d+) \/ :(?<leechers>\d+)$"));
        let page = Page::parse(&r.content());
        let global = global_freeleech || page.q(page.root(), GLOBAL_FREELEECH).is_some();
        let mut published = chrono::Utc::now();
        let mut out = Vec::new();
        for row in page.qa(page.root(), "#torrent-table tr.eprow, table tr.eprow") {
            let href = |sel: &str| page.q_attr(row, sel, "href").unwrap_or_default();
            let download = format!(
                "{}{}",
                self.base_url,
                href("td:nth-of-type(5) a[href^=\"load_torrent?\"]")
            );
            let info = format!(
                "{}{}",
                self.base_url,
                href("td:nth-of-type(5) [href^=\"torrent_info?\"]")
            );
            let title = page
                .q(row, "td:nth-of-type(3)")
                .and_then(|cell| title_of(&page, cell));
            let info_text = page
                .q_text(row, "td:nth-of-type(4)")
                .map(|t| t.trim().to_string())
                .unwrap_or_default();
            let captures = INFO.captures(&info_text).ok().flatten();
            let named = |name: &str| {
                captures
                    .as_ref()
                    .and_then(|c| c.name(name))
                    .map(|m| m.as_str().to_string())
            };
            let size = named("size").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let seeders = named("seeders").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
            let leechers = named("leechers").and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
            let stamp = page
                .q(row, ".datetime[data-timestamp]")
                .and_then(|n| page.attr(n, "data-timestamp"));
            published = match stamp
                .and_then(|s| parseutil::coerce_long(&s).ok())
                .and_then(util::from_unix)
            {
                Some(d) => d,
                None => published - chrono::Duration::minutes(1),
            };
            let title_text = title.clone().unwrap_or_default();
            let second = if ["1080p", "1080i", "720p"].iter().any(|r| title_text.contains(r)) {
                "TVHD"
            } else if title_text.contains("2160p") {
                "TVUHD"
            } else {
                "TVSD"
            };
            let mut release = Release::new(Protocol::Torrent);
            release.guid = Some(info.clone());
            release.info_url = Some(info);
            release.download_url = Some(download);
            release.title = title;
            release.categories = vec![std_cat("TV"), std_cat(second)];
            release.size = Some(size);
            release.publish_date = Some(published);
            release.genres = page
                .qa(row, "label.label-tag")
                .into_iter()
                .map(|t| page.text(t).trim().to_string())
                .collect();
            release.torrent = Some(Torrent {
                seeders: Some(seeders),
                peers: Some(seeders + leechers),
                scene: Some(true),
                download_volume_factor: Some(if global { 0.0 } else { 1.0 }),
                upload_volume_factor: Some(1.0),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(172800),
                ..Torrent::default()
            });
            out.push(release);
        }
        Ok(out)
    }
}

/// `ParseTitle`: the cell's first text node that is not blank, trimmed.
fn title_of(page: &Page, cell: NodeId) -> Option<String> {
    page.doc
        .children(cell)
        .iter()
        .copied()
        .filter(|&n| page.doc.is_text(n))
        .map(|n| page.doc.text_content(n))
        .find(|t| !t.trim().is_empty())
        .map(|t| t.trim().to_string())
}

/// Whether an answer sends to the login page.
fn sent_to_login(r: &Response) -> bool {
    (r.has_redirect() && r.redirect_url().to_lowercase().contains("login"))
        || r.content().to_lowercase().contains("sign in now")
}

impl Site for Shazbat {
    fn spec(&self) -> &Spec {
        &SPEC
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            tv: params(&["q", "season", "ep"]),
            flags: vec![SCENE],
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("1", "TV", ""),
                ("2", "TVSD", ""),
                ("3", "TVHD", ""),
                ("4", "TVUHD", ""),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, _caps: &Capabilities) -> Chain {
        if !matches!(c.kind, Kind::Tv | Kind::Basic) {
            return Chain::default();
        }
        let term = fix_search_term(&util::sanitized(c.search_term.as_deref()));
        let mut r = if term.trim().is_empty() {
            Request::new(Method::Get, format!("{}torrents", self.base_url))
        } else {
            let url = util::add_query_param(
                &util::add_query_param(&format!("{}search", self.base_url), "search", &term),
                "portlet",
                "true",
            );
            let mut r = Request::new(Method::Get, url);
            r.set_header("X-Requested-With", Some("XMLHttpRequest"));
            r
        };
        r.set_header("Referer", Some(&self.base_url));
        r.set_header("Accept", Some(ACCEPT_HTML));
        Chain::single(r)
    }

    fn follow_ups(&self, r: &Response) -> Result<Vec<Request>, ParseError> {
        let page = Page::parse(&r.content());
        let shows = page.qa(page.root(), "div.show[data-id]");
        if shows.is_empty() {
            return Ok(Vec::new());
        }
        let limit = self.show_pages.unwrap_or(2);
        if !(1..=5).contains(&limit) {
            return Err(ParseError::Indexer(format!(
                "Value for Show Pages Fetch Limit should be between 1 and 5. Current value: {limit}."
            )));
        }
        if r.cookies.is_empty() {
            return Err(ParseError::Indexer(
                "Invalid cookies. Most likely your session expired or was killed.".into(),
            ));
        }
        Ok(shows
            .into_iter()
            .take(limit as usize)
            .map(|show| {
                let id = page.attr(show, "data-id").unwrap_or_default();
                let show_page = util::add_query_param(&format!("{}show", self.base_url), "id", &id);
                let mut url = show_page.clone();
                for (k, v) in [("show_mode", "torrents"), ("portlet", "true"), ("tab", "true")] {
                    url = util::add_query_param(&url, k, v);
                }
                let mut request = Request::new(Method::Get, url);
                request.set_cookies(&r.cookies);
                request.set_header("X-Requested-With", Some("XMLHttpRequest"));
                request.set_header("Referer", Some(&show_page));
                request.set_header("Accept", Some(ACCEPT_HTML));
                request
            })
            .collect())
    }

    fn parse(&self, r: &Response, _caps: &Capabilities, side: &mut Side) -> Result<Vec<Release>, ParseError> {
        self.parse_followed(r, _caps, side, None, &[])
    }

    fn parse_followed(
        &self,
        r: &Response,
        _caps: &Capabilities,
        side: &mut Side,
        _looked_up: Option<&Response>,
        followed: &[Response],
    ) -> Result<Vec<Release>, ParseError> {
        let page = Page::parse(&r.content());
        let global = page.q(page.root(), GLOBAL_FREELEECH).is_some();
        let mut out = self.parse_results(r, global)?;
        for answer in followed {
            if sent_to_login(answer) {
                side.forget_cookies = true;
                return Err(ParseError::Auth(
                    "We are being redirected to the Shazbat login page. Most likely your session expired or was killed."
                        .into(),
                ));
            }
            out.extend(self.parse_results(answer, global)?);
        }
        Ok(out)
    }

    fn login_needed(&self, r: &Response) -> bool {
        let content = r.content().to_lowercase();
        (r.has_redirect() && r.redirect_url().to_lowercase().contains("login"))
            || content.contains("sign in now")
            || (content.contains("fullredirect") && content.contains("login"))
    }

    fn has_login(&self) -> bool {
        true
    }

    /// `ShazbatSettingsValidator`: a user name and a password, and a show
    /// pages limit from 1 to 5 when one is set.
    fn settings_valid(&self) -> bool {
        !self.username.trim().is_empty()
            && !self.password.trim().is_empty()
            && self.show_pages.is_none_or(|n| (1..=5).contains(&n))
    }

    fn login(&self, state: &LoginState<'_>) -> Result<Login, ParseError> {
        match state.answers {
            [] => {
                let mut r = Request::new(Method::Post, self.login_url());
                r.allow_auto_redirect = true;
                r.set_form(&[
                    ("referer".into(), String::new()),
                    ("query".into(), String::new()),
                    ("tv_timezone".into(), "0".into()),
                    ("username".into(), self.username.clone()),
                    ("password".into(), self.password.clone()),
                ]);
                r.set_header("Content-Type", Some("application/x-www-form-urlencoded"));
                r.set_header("Referer", Some(&self.login_url()));
                Ok(Login::Send {
                    request: r,
                    auth: true,
                })
            }
            [.., answer] => {
                if self.login_needed(answer) {
                    let dom = Page::parse(&answer.content());
                    let message = dom
                        .q_text(dom.root(), "div#fail .modal-body")
                        .map(|m| m.trim().to_string())
                        .unwrap_or_else(|| "Unknown error message, please report.".into());
                    return Err(ParseError::Auth(message));
                }
                Ok(Login::Done(Some(answer.cookies.clone())))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_terms_are_fixed_as_the_original_fixes_them() {
        assert_eq!(fix_search_term("The Pitt S01"), "the pitt");
        assert_eq!(fix_search_term("The Pitt S01E02"), "the pitt s01e02");
        assert_eq!(fix_search_term("Some Show 2026.11.30"), "some show");
        assert_eq!(fix_search_term("Doctor Who (2023) S01"), "doctor who");
    }
}
