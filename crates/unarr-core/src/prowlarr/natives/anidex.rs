//! Anidex (`Definitions/Anidex.cs`): a public anime tracker scraped from
//! its search page.

use chrono::{NaiveDateTime, TimeZone, Utc};
use serde_json::Value;

use super::html::Page;
use super::util::{self, Nvc, ACCEPT_HTML};
use super::{map_all, params, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Method, Request, Response};
use crate::prowlarr::cardigann::parseutil;
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: Spec = Spec {
    privacy: "public",
    ..Spec::torrent("Anidex", &["https://anidex.info/"])
};

pub struct Anidex {
    base_url: String,
    authorised_only: bool,
    languages: Vec<i64>,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "Anidex" {
        return None;
    }
    Some(Box::new(Anidex {
        base_url: super::base_url_of(&SPEC, settings),
        authorised_only: settings["authorisedOnly"].as_bool().unwrap_or(false),
        languages: settings["languagesOnly"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default(),
    }))
}

impl Anidex {
    /// `AnidexRequestGenerator.GetPagedRequests`.
    fn request(&self, term: &str, categories: &[i32], caps: &Capabilities) -> Chain {
        let mut p = Nvc::of(&[
            ("page", "search"),
            ("s", "upload_timestamp"),
            ("o", "desc"),
            ("group_id", "0"),
        ]);
        p.add("q", term);
        if self.authorised_only {
            p.add("a", "1");
        }
        let mut url = format!("{}?{}", self.base_url, p.query_string());
        let cats = caps.categories.map_to_trackers(categories);
        if !cats.is_empty()
            && caps
                .categories
                .tracker_categories()
                .iter()
                .any(|c| !cats.contains(c))
        {
            url.push_str(&format!("&id={}", cats.join(",")));
        }
        if !self.languages.is_empty() {
            let ids: Vec<String> = self.languages.iter().map(i64::to_string).collect();
            url.push_str(&format!("&lang_id={}", ids.join(",")));
        }
        Chain::single(util::indexer_request(&url, Some(ACCEPT_HTML)))
    }
}

impl Site for Anidex {
    fn spec(&self) -> &Spec {
        &SPEC
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            tv: params(&["q", "season", "ep"]),
            music: params(&["q"]),
            book: params(&["q"]),
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("1", "TVAnime", "Anime - Sub"),
                ("2", "TVAnime", "Anime - Raw"),
                ("3", "TVAnime", "Anime - Dub"),
                ("4", "TVAnime", "LA - Sub"),
                ("5", "TVAnime", "LA - Raw"),
                ("6", "BooksEBook", "Light Novel"),
                ("7", "BooksComics", "Manga - TLed"),
                ("8", "BooksComics", "Manga - Raw"),
                ("9", "AudioMP3", "♫ - Lossy"),
                ("10", "AudioLossless", "♫ - Lossless"),
                ("11", "AudioVideo", "♫ - Video"),
                ("12", "PCGames", "Games"),
                ("13", "PC0day", "Applications"),
                ("14", "XXXImageSet", "Pictures"),
                ("15", "XXX", "Adult Video"),
                ("16", "Other", "Other"),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        match c.kind {
            Kind::Movie => Chain::default(),
            Kind::Tv => self.request(&util::sanitized_tv(c), &c.categories, caps),
            _ => self.request(&util::sanitized(c.search_term.as_deref()), &c.categories, caps),
        }
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        if r.status != 200 {
            return Err(ParseError::Indexer(format!(
                "Anidex search returned unexpected result. Expected 200 OK but got {}.",
                super::gazelle::status_name(r.status)
            )));
        }
        let other = |e: String| ParseError::Other(e);
        let null = || other("Object reference not set to an instance of an object.".into());
        let page = Page::parse(&r.content());
        let mut out = Vec::new();
        for row in page.qa(page.root(), "div#content table > tbody > tr") {
            let attr = |sel: &str, name: &str| page.q_attr(row, sel, name);
            let download = format!(
                "{}{}",
                self.base_url,
                attr("a[href^=\"/dl/\"]", "href").unwrap_or_default()
            );
            let info = format!(
                "{}{}",
                self.base_url,
                attr("td:nth-child(3) a", "href").unwrap_or_default()
            );
            let mut title = attr("td:nth-child(3) span", "title").map(|t| t.trim().to_string());
            if let Some(language) = attr("td:nth-child(1) img", "title")
                .map(|l| l.trim().to_string())
                .filter(|l| !l.trim().is_empty())
            {
                title = Some(format!("{} [{language}]", title.unwrap_or_default()));
            }
            let cat_link = page.q(row, "td:nth-child(1) a").ok_or_else(null)?;
            let cat_link = page.attr(cat_link, "href").ok_or_else(null)?;
            let cat = parseutil::get_argument_from_query_string(&cat_link, "id").map_err(other)?;
            let text = |sel: &str| page.q_text(row, sel).unwrap_or_default();
            let seeders = parseutil::coerce_int(&text("td:nth-child(9)")).map_err(other)?;
            let leechers = parseutil::coerce_int(text("td:nth-child(10)").trim()).map_err(other)?;
            let added = page
                .q(row, "td:nth-child(8)")
                .and_then(|n| page.attr(n, "title"))
                .ok_or_else(null)?;
            let published =
                NaiveDateTime::parse_from_str(added.trim(), "%Y-%m-%d %H:%M:%S UTC").map_err(|_| {
                    other(format!(
                        "String '{}' was not recognized as a valid DateTime.",
                        added.trim()
                    ))
                })?;
            let mut release = Release::new(Protocol::Torrent);
            release.guid = Some(info.clone());
            release.info_url = Some(info);
            release.download_url = Some(download);
            release.title = title;
            release.categories = caps.categories.map_tracker_to_newznab(&cat);
            release.size = Some(parseutil::get_bytes(text("td:nth-child(7)").trim()).map_err(other)?);
            release.grabs = Some(parseutil::coerce_int(&text("td:nth-child(11)")).map_err(other)?);
            release.publish_date = Some(Utc.from_utc_datetime(&published));
            release.torrent = Some(Torrent {
                magnet_url: attr("a[href^=\"magnet:?\"]", "href"),
                seeders: Some(seeders),
                peers: Some(seeders + leechers),
                download_volume_factor: Some(0.0),
                upload_volume_factor: Some(1.0),
                ..Torrent::default()
            });
            out.push(release);
        }
        Ok(out)
    }

    /// The link as the original's client sends it: the empty segment its
    /// `BaseUrl + "/dl/..."` makes after the host is dropped on the wire.
    fn download_request(
        &self,
        link: &str,
        cookies: Option<&[(String, String)]>,
    ) -> Result<Request, ParseError> {
        let url = match link.split_once("://") {
            Some((scheme, rest)) => match rest.split_once('/') {
                Some((host, path)) => format!("{scheme}://{host}/{}", path.trim_start_matches('/')),
                None => link.to_string(),
            },
            None => link.to_string(),
        };
        let mut r = Request::new(Method::Get, url);
        if let Some(c) = cookies {
            r.set_cookies(c);
        }
        Ok(r)
    }
}
