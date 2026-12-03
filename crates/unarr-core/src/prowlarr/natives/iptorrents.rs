//! IPTorrents (`Definitions/IPTorrents.cs`): a private tracker scraped
//! from its `t` listing, with the browser's cookie and user agent.

use serde_json::Value;

use super::html::Page;
use super::util::{self, Nvc, ACCEPT_HTML};
use super::{map_all, params, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{cookie_header_to_pairs, Response};
use crate::prowlarr::cardigann::{dates, parseutil};
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: Spec = Spec {
    supports_pagination: true,
    ..Spec::torrent(
        "IPTorrents",
        &[
            "https://iptorrents.com/",
            "https://iptorrents.me/",
            "https://nemo.iptorrents.com/",
            "https://ipt.getcrazy.me/",
            "https://ipt.findnemo.net/",
            "https://ipt.beelyrics.net/",
            "https://ipt.venom.global/",
            "https://ipt.workisboring.net/",
            "https://ipt.lol/",
            "https://ipt.cool/",
            "https://ipt.world/",
            "https://ipt.octopus.town/",
        ],
    )
};

/// `IPTorrentsSort`'s `o` parameter, by the setting's value.
const SORTS: [Option<&str>; 6] = [
    None,
    Some("seeders"),
    Some("leechers"),
    Some("completed"),
    Some("size"),
    Some("name"),
];

pub struct IpTorrents {
    base_url: String,
    cookie: String,
    user_agent: String,
    freeleech_only: bool,
    sort_by: i64,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "IPTorrents" {
        return None;
    }
    Some(Box::new(IpTorrents {
        base_url: super::base_url_of(&SPEC, settings),
        cookie: settings["cookie"].as_str().unwrap_or("").to_string(),
        user_agent: settings["userAgent"].as_str().unwrap_or("").to_string(),
        freeleech_only: settings["freeLeechOnly"].as_bool().unwrap_or(false),
        sort_by: settings["searchSortBy"].as_i64().unwrap_or(0),
    }))
}

impl IpTorrents {
    /// `IPTorrentsRequestGenerator.GetPagedRequests`.
    fn request(&self, term: &str, c: &Criteria, imdb: Option<String>, caps: &Capabilities) -> Chain {
        let mut url = format!("{}t", self.base_url);
        let mut qc = Nvc::new();
        let mut cats = caps.categories.map_to_trackers(&c.categories);
        cats.dedup();
        for cat in cats {
            qc.add(&cat, "");
        }
        if self.freeleech_only {
            qc.add("free", "on");
        }
        if !c.is_rss() {
            if let Some(Some(o)) = SORTS.get(self.sort_by as usize) {
                qc.add("o", *o);
            }
        }
        if let Some(imdb) = imdb.filter(|i| !i.trim().is_empty()) {
            qc.add("q", format!("+({imdb})"));
            qc.add("qf", "all");
        }
        if !term.trim().is_empty() {
            qc.add("q", format!("+({term})"));
        }
        if let (Some(limit), Some(offset)) = (c.limit.filter(|l| *l > 0), c.offset.filter(|o| *o > 0)) {
            qc.add("p", (offset / limit + 1).to_string());
        }
        if !qc.0.is_empty() {
            url.push('?');
            url.push_str(&qc.query_string());
        }
        let mut r = util::indexer_request(&url, Some(ACCEPT_HTML));
        if !self.user_agent.trim().is_empty() {
            r.set_header("User-Agent", Some(&self.user_agent));
        }
        Chain::single(r)
    }
}

/// `CleanTitle`.
fn clean_title(title: &str) -> String {
    static INVALID: util::Re = util::Re::new(|| {
        util::regex(r"[\x{0000}-\x{0008}\x{000A}-\x{001F}\x{0100}-\x{FFFF}\x{10000}-\x{10FFFF}]")
    });
    static REQUEST: util::Re = util::Re::new(|| util::regex(r"(?i)[\(\[\{]REQ(UEST(ED)?)?[\)\]\}]"));
    static LANGUAGE: util::Re =
        util::Re::new(|| util::regex(r"(?i)^\[[a-z0-9 ._-]+\][-._ ](?<title>.*-[a-z0-9]+)$"));
    let t = util::replace_all(&INVALID, title, "");
    let t = util::replace_all(&REQUEST, &t, "");
    let t = util::replace_all(&LANGUAGE, &t, "$title");
    t.trim_matches(|c| c == ' ' || c == '-' || c == ':').to_string()
}

/// `new Uri(text).AbsoluteUri`.
fn absolute(text: &str) -> String {
    reqwest::Url::parse(text)
        .map(|u| u.to_string())
        .unwrap_or_else(|_| text.to_string())
}

fn column(headers: &[String], name: &str, default: i64) -> i64 {
    headers
        .iter()
        .position(|h| h == name)
        .map(|i| i as i64)
        .unwrap_or(default)
}

impl Site for IpTorrents {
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
                ("72", "Movies", "Movies"),
                ("87", "Movies3D", "Movie/3D"),
                ("77", "MoviesSD", "Movie/480p"),
                ("101", "MoviesUHD", "Movie/4K"),
                ("89", "MoviesHD", "Movie/BD-R"),
                ("90", "MoviesSD", "Movie/BD-Rip"),
                ("96", "MoviesSD", "Movie/Cam"),
                ("6", "MoviesDVD", "Movie/DVD-R"),
                ("48", "MoviesBluRay", "Movie/HD/Bluray"),
                ("54", "Movies", "Movie/Kids"),
                ("62", "MoviesSD", "Movie/MP4"),
                ("38", "MoviesForeign", "Movie/Non-English"),
                ("68", "Movies", "Movie/Packs"),
                ("20", "MoviesWEBDL", "Movie/Web-DL"),
                ("7", "MoviesSD", "Movie/Xvid"),
                ("100", "Movies", "Movie/x265"),
                ("73", "TV", "TV"),
                ("26", "TVDocumentary", "TV/Documentaries"),
                ("55", "TVSport", "Sports"),
                ("78", "TVSD", "TV/480p"),
                ("23", "TVHD", "TV/BD"),
                ("24", "TVSD", "TV/DVD-R"),
                ("25", "TVSD", "TV/DVD-Rip"),
                ("66", "TVSD", "TV/Mobile"),
                ("82", "TVForeign", "TV/Non-English"),
                ("65", "TV", "TV/Packs"),
                ("83", "TVForeign", "TV/Packs/Non-English"),
                ("79", "TVSD", "TV/SD/x264"),
                ("22", "TVWEBDL", "TV/Web-DL"),
                ("5", "TVHD", "TV/x264"),
                ("99", "TVHD", "TV/x265"),
                ("4", "TVSD", "TV/Xvid"),
                ("74", "Console", "Games"),
                ("2", "ConsoleOther", "Games/Mixed"),
                ("47", "ConsoleNDS", "Games/Nintendo DS"),
                ("43", "PCISO", "Games/PC-ISO"),
                ("45", "PCGames", "Games/PC-Rip"),
                ("71", "ConsolePS3", "Games/PS3"),
                ("50", "ConsoleWii", "Games/Wii"),
                ("44", "ConsoleXBox360", "Games/Xbox-360"),
                ("75", "Audio", "Music"),
                ("3", "AudioMP3", "Music/Audio"),
                ("80", "AudioLossless", "Music/Flac"),
                ("93", "Audio", "Music/Packs"),
                ("37", "AudioVideo", "Music/Video"),
                ("21", "AudioVideo", "Podcast"),
                ("76", "Other", "Other/Miscellaneous"),
                ("60", "TVAnime", "Anime"),
                ("1", "PC0day", "Appz"),
                ("86", "PC0day", "Appz/Non-English"),
                ("64", "AudioAudiobook", "AudioBook"),
                ("35", "Books", "Books"),
                ("102", "Books", "Books/Non-English"),
                ("94", "BooksComics", "Books/Comics"),
                ("95", "BooksOther", "Books/Educational"),
                ("98", "Other", "Other/Fonts"),
                ("69", "PCMac", "Appz/Mac"),
                ("92", "BooksMags", "Books/Magazines & Newspapers"),
                ("58", "PCMobileOther", "Appz/Mobile"),
                ("36", "Other", "Other/Pics/Wallpapers"),
                ("88", "XXX", "XXX"),
                ("85", "XXXOther", "XXX/Magazines"),
                ("8", "XXX", "XXX/Movie"),
                ("81", "XXX", "XXX/Movie/0Day"),
                ("91", "XXXPack", "XXX/Packs"),
                ("84", "XXXImageSet", "XXX/Pics/Wallpapers"),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        match c.kind {
            Kind::Movie => self.request(c.search_term.as_deref().unwrap_or(""), c, c.full_imdb_id(), caps),
            Kind::Tv => {
                let mut term = util::sanitized_tv(c);
                if c.season.is_some_and(|s| s > 0) && !util::is_set(&c.episode) {
                    term.push('*');
                }
                self.request(term.trim(), c, c.full_imdb_id(), caps)
            }
            _ => self.request(&util::sanitized(c.search_term.as_deref()), c, None, caps),
        }
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        let page = Page::parse(&r.content());
        let root = page.root();
        let headers: Vec<String> = page
            .qa(root, "table[id=\"torrents\"] > thead > tr > th")
            .into_iter()
            .map(|h| page.text(h).trim().to_string())
            .collect();
        let size_index = column(&headers, "Sort by size", 5);
        let files_index = column(&headers, "Sort by files", -1);
        let mut out = Vec::new();
        let other = |e: String| ParseError::Other(e);
        for row in page.qa(root, "table[id=\"torrents\"] > tbody > tr") {
            let Some(title_link) = page.q(row, "a.hv") else {
                continue;
            };
            let title = clean_title(&page.text(title_link));
            let href = |n| page.attr(n, "href").unwrap_or_default();
            let details = absolute(&format!(
                "{}{}",
                self.base_url,
                href(title_link).trim_start_matches('/')
            ));
            let link_node = page
                .q(row, "a[href^=\"/download.php/\"]")
                .ok_or_else(|| other("Object reference not set to an instance of an object.".into()))?;
            let link = absolute(&format!(
                "{}{}",
                self.base_url,
                href(link_node).trim_start_matches('/')
            ));
            let descr = page
                .q_text(row, "div.sub")
                .ok_or_else(|| other("Object reference not set to an instance of an object.".into()))?;
            let parts: Vec<&str> = descr.split('|').collect();
            let last = parts.last().copied().unwrap_or("");
            let date_text = last.split(" by ").next().unwrap_or("");
            let now = crate::prowlarr::cardigann::dates_now();
            let published = dates::from_time_ago(date_text, now)
                .map_err(|e| other(e.to_string()))?
                .to_universal_time();
            let description = if parts.len() > 1 {
                format!("Tags: {}", parts[0].trim())
            } else {
                String::new()
            };
            let Some(icon) = page.q(row, "td:nth-of-type(1) a[href^=\"?\"]") else {
                return Err(other("Please, change the 'Torrents - Category column' option to 'Icons' in the website Settings. Wait a minute (cache) and then try again.".into()));
            };
            let cat_href = page.attr(icon, "href").unwrap_or_default();
            let categories = caps
                .categories
                .map_tracker_to_newznab(cat_href.get(1..).unwrap_or(""));
            let cells = page.children(row);
            let cell_text = |i: i64| -> Result<String, ParseError> {
                usize::try_from(i)
                    .ok()
                    .and_then(|i| cells.get(i))
                    .map(|n| page.text(*n))
                    .ok_or_else(|| other("Index was outside the bounds of the array.".into()))
            };
            let size = parseutil::get_bytes(&cell_text(size_index)?).map_err(other)?;
            let files = if files_index != -1 {
                Some(
                    parseutil::coerce_int(&cell_text(files_index)?.replace("Go to files", ""))
                        .map_err(other)?,
                )
            } else {
                None
            };
            let mut col = if cells.len() == 10 { 7 } else { 6 };
            let grabs_index = column(&headers, "Sort by snatches", col);
            col += 1;
            let seeders_index = column(&headers, "Sort by seeders", col);
            col += 1;
            let leechers_index = column(&headers, "Sort by leechers", col);
            let grabs = parseutil::coerce_int(&cell_text(grabs_index)?).map_err(other)?;
            let seeders = parseutil::coerce_int(&cell_text(seeders_index)?).map_err(other)?;
            let leechers = parseutil::coerce_int(&cell_text(leechers_index)?).map_err(other)?;
            let mut release = Release::new(Protocol::Torrent);
            release.guid = Some(details.clone());
            release.download_url = Some(link);
            release.info_url = Some(details);
            release.title = Some(title);
            release.description = Some(description);
            release.categories = categories;
            release.size = Some(size);
            release.files = files;
            release.grabs = Some(grabs);
            release.publish_date = Some(chrono::TimeZone::from_utc_datetime(
                &chrono::Utc,
                &published.naive(),
            ));
            release.torrent = Some(Torrent {
                seeders: Some(seeders),
                peers: Some(seeders + leechers),
                download_volume_factor: Some(if page.q(row, "span.free").is_some() {
                    0.0
                } else {
                    1.0
                }),
                upload_volume_factor: Some(1.0),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(1209600),
                ..Torrent::default()
            });
            out.push(release);
        }
        Ok(out)
    }

    fn check_login(&self, r: &Response) -> Result<bool, ParseError> {
        if !r.content().contains("lout.php") {
            return Err(ParseError::Auth(
                "IPTorrents authentication with cookies failed.".into(),
            ));
        }
        Ok(false)
    }

    fn cookies(&self, _stored: Option<Vec<(String, String)>>) -> Option<Vec<(String, String)>> {
        Some(cookie_header_to_pairs(&self.cookie))
    }

    fn cleanup(&self, releases: Vec<Release>, c: &Criteria) -> Vec<Release> {
        util::filter_by_query(releases, c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prowlarr::natives::{map_all, Site};

    /// `IPTorrentsRequestGeneratorFixture`'s settings and capabilities.
    fn fixture(sort: i64) -> (IpTorrents, Capabilities, Criteria) {
        let site = IpTorrents {
            base_url: "https://iptorrents.com/".into(),
            cookie: "uid=123; pass=abc".into(),
            user_agent: "Mozilla/5.0".into(),
            freeleech_only: false,
            sort_by: sort,
        };
        let mut caps = Capabilities {
            movie: params(&["q", "imdbId"]),
            ..Capabilities::default()
        };
        map_all(&mut caps, &[("72", "Movies", "Movies")]);
        let movie = Criteria {
            kind: Kind::Movie,
            categories: vec![2000],
            imdb_id: Some("0076759".into()),
            ..Criteria::default()
        };
        (site, caps, movie)
    }

    fn url(site: &IpTorrents, c: &Criteria, caps: &Capabilities) -> String {
        site.requests(c, caps).first().expect("a request").url.clone()
    }

    #[test]
    fn should_not_sort_by_seeders_by_default() {
        let (site, caps, movie) = fixture(0);
        assert!(!url(&site, &movie, &caps).contains("o=seeders"));
    }

    #[test]
    fn should_sort_by_seeders_when_enabled() {
        let (site, caps, movie) = fixture(1);
        assert!(url(&site, &movie, &caps).contains("o=seeders"));
    }

    #[test]
    fn should_not_sort_rss_feed_even_when_enabled() {
        let (site, caps, _) = fixture(1);
        let rss = Criteria {
            categories: vec![2000],
            ..Criteria::default()
        };
        assert!(!url(&site, &rss, &caps).contains("o=seeders"));
    }

    #[test]
    fn titles_are_cleaned_as_the_original_cleans_them() {
        assert_eq!(clean_title("[REQ] Some.Show.S01E01-GRP "), "Some.Show.S01E01-GRP");
        assert_eq!(clean_title("[eng] Some.Show-GRP"), "Some.Show-GRP");
        // .NET matches UTF-16 code units: an emoji's surrogates go too.
        assert_eq!(clean_title("Some.Show.\u{1F600}-GRP"), "Some.Show.-GRP");
    }
}
