//! Torrent Bytes (`Definitions/TorrentBytes.cs`): a private tracker read
//! from its `browse.php` page, logged in by a form. Also the few helpers
//! the HTML scrapers of this file's neighbours share (dates and numbers
//! as `ParseUtil` and `DateTime.ParseExact` read them).

use serde_json::Value;

use super::html;
use super::html::Page;
use super::util::{self, Nvc, ACCEPT_HTML};
use super::{map_all, params, Chain, Login, LoginState, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{encoding_for, Response};
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: std::sync::LazyLock<Spec> = std::sync::LazyLock::new(|| Spec {
    encoding: encoding_for("iso-8859-1"),
    ..Spec::torrent("TorrentBytes", &["https://www.torrentbytes.net/"])
});

// --- the class

pub struct TorrentBytes {
    base_url: String,
    username: String,
    password: String,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "TorrentBytes" {
        return None;
    }
    let s = |k: &str| settings[k].as_str().unwrap_or("").to_string();
    Some(Box::new(TorrentBytes {
        base_url: super::base_url_of(&SPEC, settings),
        username: s("username"),
        password: s("password"),
    }))
}

impl TorrentBytes {
    fn login_url(&self) -> String {
        format!("{}takelogin.php", self.base_url)
    }

    /// `GetPagedRequests`.
    fn request(&self, term: &str, categories: &[i32], imdb: Option<&str>, caps: &Capabilities) -> Chain {
        let mut qc = Nvc::of(&[("incldead", "1")]);
        match imdb.filter(|i| !i.trim().is_empty()) {
            Some(imdb) => {
                qc.add("search", imdb);
                qc.add("sc", "2");
            }
            None => {
                qc.add("search", term);
                qc.add("sc", "1");
            }
        }
        for cat in caps.categories.map_to_trackers(categories) {
            qc.add(&format!("c{cat}"), "1");
        }
        let url = format!(
            "{}/browse.php?{}",
            self.base_url.trim_end_matches('/'),
            qc.query_string()
        );
        let mut r = util::indexer_request(&url, Some(ACCEPT_HTML));
        r.encoding = SPEC.encoding;
        Chain::single(r)
    }
}

impl Site for TorrentBytes {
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
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("23", "TVAnime", "Anime"),
                ("52", "PCMac", "Apple/All"),
                ("22", "PC", "Apps/misc"),
                ("1", "PC", "Apps/PC"),
                ("28", "TVForeign", "Foreign Titles"),
                ("50", "Console", "Games/Consoles"),
                ("42", "PCGames", "Games/Pack"),
                ("4", "PCGames", "Games/PC"),
                ("51", "PC", "Linux/All"),
                ("31", "OtherMisc", "Misc"),
                ("20", "MoviesDVD", "Movies/DVD-R"),
                ("12", "MoviesBluRay", "Movies/Full Blu-ray"),
                ("5", "MoviesHD", "Movies/HD"),
                ("40", "Movies", "Movies/Pack"),
                ("19", "MoviesSD", "Movies/SD"),
                ("49", "MoviesUHD", "Movies/UHD"),
                ("25", "Audio", "Music/DVDR"),
                ("48", "AudioLossless", "Music/Flac"),
                ("6", "AudioMP3", "Music/MP3"),
                ("43", "Audio", "Music/Pack"),
                ("34", "AudioVideo", "Music/Videos"),
                ("45", "MoviesBluRay", "NonScene/BRrip"),
                ("46", "MoviesHD", "NonScene/x264"),
                ("44", "MoviesSD", "NonScene/Xvid"),
                ("37", "TVHD", "TV/BRrip"),
                ("38", "TVHD", "TV/HD"),
                ("41", "TV", "TV/Pack"),
                ("33", "TVSD", "TV/SD"),
                ("32", "TVUHD", "TV/UHD"),
                ("39", "XXXx264", "XXX/HD"),
                ("24", "XXXImageSet", "XXX/IMGSET"),
                ("21", "XXXPack", "XXX/Pack"),
                ("9", "XXXXviD", "XXX/SD"),
                ("29", "XXX", "XXX/Web"),
            ],
        );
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
            Kind::Book => Chain::default(),
            _ => self.request(&term, &c.categories, None, caps),
        }
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        let page = Page::parse(&r.content());
        let mut out = Vec::new();
        for row in page.qa(
            page.root(),
            "table > tbody:has(tr > td.colhead) > tr:not(:has(td.colhead))",
        ) {
            let link = html::must(&page, row, "td:nth-of-type(2) a:nth-of-type(2)")?;
            let guid = format!("{}{}", self.base_url, page.attr(link, "href").unwrap_or_default());
            let mut title = page.attr(link, "title").unwrap_or_default();
            if title.trim().is_empty() {
                title = page
                    .doc
                    .children(link)
                    .first()
                    .map(|n| page.text(*n).trim().to_string())
                    .ok_or_else(|| {
                        ParseError::Other("Object reference not set to an instance of an object.".into())
                    })?;
            }
            if title.trim().is_empty() {
                break;
            }
            let mut release = Release::new(Protocol::Torrent);
            release.guid = Some(guid.clone());
            release.info_url = Some(guid);
            release.title = Some(title.clone());
            release.description = Some(title);
            if let Some(cat) = page.q(row, "td:nth-of-type(1) a") {
                let href = page.attr(cat, "href").unwrap_or_default();
                let id: String = href.chars().skip(15).collect();
                release.categories = caps.categories.map_tracker_to_newznab(&id);
            }
            let q_link = html::must(&page, row, "td:nth-of-type(2) a")?;
            release.download_url = Some(format!(
                "{}{}",
                self.base_url,
                page.attr(q_link, "href").unwrap_or_default()
            ));
            let added = page
                .text(html::must(&page, row, "td:nth-of-type(5)")?)
                .trim()
                .to_string();
            release.publish_date = Some(util::parse_exact(&added, "yyyy-MM-ddHH:mm:ss")?);
            release.size = Some(util::get_bytes(
                page.text(html::must(&page, row, "td:nth-of-type(7)")?).trim(),
            )?);
            let seeders = util::coerce_int(page.text(html::must(&page, row, "td:nth-of-type(9)")?).trim())?;
            let leechers = util::coerce_int(page.text(html::must(&page, row, "td:nth-of-type(10)")?).trim())?;
            release.files = Some(util::coerce_int(&page.text(html::must(
                &page,
                row,
                "td:nth-child(3)",
            )?))?);
            let grabs = page.text(html::must(&page, row, "td:nth-child(8)")?);
            if grabs != "----" {
                release.grabs = Some(util::coerce_int(&grabs)?);
            }
            let free = page
                .q(row, "font[color=\"green\"]:contains(\"F\"):contains(\"L\")")
                .is_some();
            release.torrent = Some(Torrent {
                seeders: Some(seeders),
                peers: Some(leechers + seeders),
                download_volume_factor: Some(if free { 0.0 } else { 1.0 }),
                upload_volume_factor: Some(1.0),
                ..Torrent::default()
            });
            out.push(release);
        }
        Ok(out)
    }

    fn login_needed(&self, r: &Response) -> bool {
        !r.content().contains("my.php")
    }

    fn login(&self, state: &LoginState<'_>) -> Result<Login, ParseError> {
        match state.answers {
            [] => {
                let mut r = util::form_post_in(
                    SPEC.encoding,
                    &self.login_url(),
                    &[
                        ("username", &self.username),
                        ("password", &self.password),
                        ("returnto", "/"),
                        ("login", "Log in!"),
                    ],
                );
                r.set_header("Referer", Some(&self.login_url()));
                Ok(Login::Send {
                    request: r,
                    auth: true,
                })
            }
            [.., last] => {
                if self.login_needed(last) {
                    let page = Page::parse(&last.content());
                    let message = page
                        .q_text(page.root(), "td.embedded")
                        .map(|t| t.trim().to_string())
                        .unwrap_or_else(|| "Unknown error message, please report.".into());
                    return Err(ParseError::Auth(message));
                }
                Ok(Login::Done(Some(last.cookies.clone())))
            }
        }
    }
}
