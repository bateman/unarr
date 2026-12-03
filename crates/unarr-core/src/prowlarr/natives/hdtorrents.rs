//! HD-Torrents (`Definitions/HDTorrents.cs`): a private HD tracker read
//! from its `torrents.php` page, logged in by a form.

use serde_json::Value;

use super::html::Page;
use super::torrentbytes::{absolute, bytes, child, must, parse_exact};
use super::util::{self, Nvc, ACCEPT_HTML};
use super::{map_all, params, Chain, Login, LoginState, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Method, Request, Response};
use crate::prowlarr::cardigann::parseutil;
use crate::prowlarr::release::{Protocol, Release, Torrent, INTERNAL};
use crate::prowlarr::search::{imdb_number, Criteria, Kind};

static SPEC: Spec = Spec::torrent(
    "HDTorrents",
    &[
        "https://hdts.ru/",
        "https://hd-torrents.org/",
        "https://hd-torrents.net/",
        "https://hd-torrents.me/",
    ],
);

/// The ranks whose every download is free.
const FREELEECH_RANKS: [&str; 6] = [
    "VIP",
    "Uploader",
    "HD Internal",
    "Moderator",
    "Administrator",
    "Owner",
];

pub struct HdTorrents {
    base_url: String,
    username: String,
    password: String,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "HDTorrents" {
        return None;
    }
    let s = |k: &str| settings[k].as_str().unwrap_or("").to_string();
    Some(Box::new(HdTorrents {
        base_url: super::base_url_of(&SPEC, settings),
        username: s("username"),
        password: s("password"),
    }))
}

impl HdTorrents {
    /// `GetPagedRequests`.
    fn request(&self, term: &str, categories: &[i32], imdb: Option<&str>, caps: &Capabilities) -> Chain {
        let mut url = format!("{}torrents.php?", self.base_url);
        for cat in caps.categories.map_to_trackers(categories) {
            url.push_str(&format!("category[]={cat}&"));
        }
        let search: Vec<&str> = [imdb.unwrap_or(""), term]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        let qc = Nvc::of(&[("search", &search.join(" ")), ("active", "0"), ("options", "0")]);
        url.push_str(
            &qc.query_string()
                .replace('(', "%28")
                .replace(')', "%29")
                .replace('.', " "),
        );
        Chain::single(util::indexer_request(&url, Some(ACCEPT_HTML)))
    }
}

impl Site for HdTorrents {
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
            flags: vec![INTERNAL],
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("70", "MoviesBluRay", "Movie/UHD/Blu-Ray"),
                ("1", "MoviesBluRay", "Movie/Blu-Ray"),
                ("71", "MoviesUHD", "Movie/UHD/Remux"),
                ("2", "MoviesHD", "Movie/Remux"),
                ("5", "MoviesHD", "Movie/1080p/i"),
                ("3", "MoviesHD", "Movie/720p"),
                ("64", "MoviesUHD", "Movie/2160p"),
                ("63", "Audio", "Movie/Audio Track"),
                ("72", "TVUHD", "TV Show/UHD/Blu-ray"),
                ("59", "TVHD", "TV Show/Blu-ray"),
                ("73", "TVUHD", "TV Show/UHD/Remux"),
                ("60", "TVHD", "TV Show/Remux"),
                ("30", "TVHD", "TV Show/1080p/i"),
                ("38", "TVHD", "TV Show/720p"),
                ("65", "TVUHD", "TV Show/2160p"),
                ("44", "Audio", "Music/Album"),
                ("61", "AudioVideo", "Music/Blu-Ray"),
                ("62", "AudioVideo", "Music/Remux"),
                ("57", "AudioVideo", "Music/1080p/i"),
                ("45", "AudioVideo", "Music/720p"),
                ("66", "AudioVideo", "Music/2160p"),
                ("58", "XXX", "XXX/Blu-ray"),
                ("74", "XXX", "XXX/UHD/Blu-ray"),
                ("48", "XXX", "XXX/1080p/i"),
                ("47", "XXX", "XXX/720p"),
                ("67", "XXX", "XXX/2160p"),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        let term = util::sanitized(c.search_term.as_deref());
        match c.kind {
            Kind::Movie => self.request(
                c.search_term.as_deref().unwrap_or(""),
                &c.categories,
                c.full_imdb_id().as_deref(),
                caps,
            ),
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
        static POSTER: util::Re = util::Re::new(|| util::regex(r"(?i)src=\\'./([^']+)\\'"));
        let page = Page::parse(&r.content());
        let rank = match page.q(page.root(), "table.navus tr") {
            Some(info) => Some(
                page.text(child(&page, info, 1)?)
                    .replace("Rank:", "")
                    .trim()
                    .to_string(),
            ),
            None => None,
        };
        let has_freeleech = rank.is_some_and(|r| FREELEECH_RANKS.iter().any(|f| f.eq_ignore_ascii_case(&r)));
        let mut out = Vec::new();
        for row in page
            .qa(
                page.root(),
                "table.mainblockcontenttt tr:has(td.mainblockcontent)",
            )
            .into_iter()
            .skip(1)
        {
            let cells = page.children(row);
            let cell = |i: usize| child(&page, row, i);
            let main = must(&page, cell(2)?, "a")?;
            let title = page.text(main);
            let details = absolute(&format!(
                "{}{}",
                self.base_url,
                page.attr(main, "href").unwrap_or_default()
            ))?;
            let over = page
                .attr(main, "onmouseover")
                .ok_or_else(|| ParseError::Other("Value cannot be null. (Parameter 'input')".into()))?;
            let poster =
                util::group(&POSTER, &over, 1).map(|g| format!("{}{}", self.base_url, g.replace('\\', "/")));
            let first = |id| {
                page.children(id).first().copied().ok_or_else(|| {
                    ParseError::Other("Object reference not set to an instance of an object.".into())
                })
            };
            let link = absolute(&format!(
                "{}{}",
                self.base_url,
                page.attr(first(cell(4)?)?, "href").unwrap_or_default()
            ))?;
            let description = page.q_text(cell(2)?, "span").map(|t| t.trim().to_string());
            let size = bytes(&page.text(cell(7)?))?;
            let date_holder = first(cell(6)?)?;
            let date: Vec<&str> = page
                .doc
                .attributes(date_holder)
                .iter()
                .map(|a| a.name.as_str())
                .take(4)
                .collect();
            let published = parse_exact(&date.join(" "), "dd MMM yyyy HH:mm:ss")?;
            let category_link = page
                .attr(first(first(row)?)?, "href")
                .ok_or_else(|| ParseError::Other("Value cannot be null. (Parameter 'url')".into()))?;
            let cat = parseutil::get_argument_from_query_string(&category_link, "category")
                .map_err(ParseError::Other)?;
            let mut end = cells.len();
            let text_at = |i: usize| cells.get(i).map(|c| page.text(*c)).unwrap_or_default();
            if end >= 1 && text_at(end - 1) == "Edit" {
                end -= 1;
            } else if end >= 4 && text_at(end - 4) == "Edit" {
                end -= 4;
            }
            let try_int = |s: String| parseutil::coerce_int(&s).ok();
            let (mut seeders, mut peers) = (None, None);
            if let Some(s) = end.checked_sub(3).and_then(|i| try_int(text_at(i))) {
                seeders = Some(s);
                if let Some(l) = end.checked_sub(2).and_then(|i| try_int(text_at(i))) {
                    peers = Some(l + s);
                }
            }
            let grabs = end.checked_sub(1).and_then(|i| try_int(text_at(i)));
            let (mut down, mut up) = (1.0, 1.0);
            if page.q(row, "img[src$=\"no_ratio.png\"]").is_some() {
                down = 0.0;
                up = 0.0;
            } else if has_freeleech || page.q(row, "img[src$=\"free.png\"]").is_some() {
                down = 0.0;
            } else if page.q(row, "img[src$=\"50.png\"]").is_some() {
                down = 0.5;
            } else if page.q(row, "img[src$=\"25.png\"]").is_some() {
                down = 0.75;
            } else if page.q(row, "img[src$=\"75.png\"]").is_some() {
                down = 0.25;
            }
            let imdb = page
                .q_attr(row, "a[href*=\"www.imdb.com/title/\"]", "href")
                .and_then(|h| imdb_number(h.trim_end_matches('/').split('/').next_back()));
            let mut release = Release::new(Protocol::Torrent);
            release.title = Some(title);
            release.description = description;
            release.guid = Some(details.clone());
            release.download_url = Some(link);
            release.info_url = Some(details);
            release.poster_url = poster;
            release.publish_date = Some(published);
            release.categories = caps.categories.map_tracker_to_newznab(&cat);
            release.imdb_id = imdb.unwrap_or(0) as i64;
            release.size = Some(size);
            release.grabs = grabs;
            if page.q(row, "img[src$=\"internal.png\"]").is_some() {
                release.add_flag(INTERNAL);
            }
            release.torrent = Some(Torrent {
                seeders,
                peers,
                download_volume_factor: Some(down),
                upload_volume_factor: Some(up),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(172800),
                ..Torrent::default()
            });
            out.push(release);
        }
        Ok(out)
    }

    fn login_needed(&self, r: &Response) -> bool {
        r.content().contains("Error:You're not authorized")
    }

    fn has_login(&self) -> bool {
        true
    }

    fn login(&self, state: &LoginState<'_>) -> Result<Login, ParseError> {
        let login_url = format!("{}login.php", self.base_url);
        match state.answers {
            [] => {
                let mut r = Request::new(Method::Post, &login_url);
                r.set_form(&[
                    ("uid".into(), self.username.clone()),
                    ("pwd".into(), self.password.clone()),
                ]);
                r.set_header("Content-Type", Some("application/x-www-form-urlencoded"));
                r.set_header("Referer", Some(&login_url));
                Ok(Login::Send {
                    request: r,
                    auth: true,
                })
            }
            [.., last] => {
                let content = last.content();
                if !content
                    .to_lowercase()
                    .contains(&"If your browser doesn't have javascript enabled".to_lowercase())
                {
                    let page = Page::parse(&content);
                    let message = page
                        .q_text(page.root(), "div > font[color=\"#FF0000\"]")
                        .map(|t| t.trim().to_string())
                        .unwrap_or_else(|| "Couldn't login".into());
                    return Err(ParseError::Auth(message));
                }
                Ok(Login::Done(Some(last.cookies.clone())))
            }
        }
    }
}
