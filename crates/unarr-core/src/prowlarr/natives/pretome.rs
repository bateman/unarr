//! PreToMe (`Definitions/PreToMe.cs`): a ratioless private tracker read
//! from its `browse.php` page, logged in by a form with a PIN; its
//! categories are a category and a tag together.

use serde_json::Value;

use super::html::Page;
use super::torrentbytes::{bytes, inner_html, int, must, time_ago};
use super::util::{self, ACCEPT_HTML};
use super::{map_all, params, Chain, Login, LoginState, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{encoding_for, query_string, Method, Request, Response};
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: std::sync::LazyLock<Spec> = std::sync::LazyLock::new(|| Spec {
    encoding: encoding_for("iso-8859-1"),
    ..Spec::torrent("PreToMe", &["https://pretome.info/"])
});

pub struct PreToMe {
    base_url: String,
    username: String,
    password: String,
    pin: String,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "PreToMe" {
        return None;
    }
    let s = |k: &str| settings[k].as_str().unwrap_or("").to_string();
    Some(Box::new(PreToMe {
        base_url: super::base_url_of(&SPEC, settings),
        username: s("username"),
        password: s("password"),
        pin: s("pin"),
    }))
}

impl PreToMe {
    /// `GetPagedRequests`.
    fn request(&self, term: &str, categories: &[i32], imdb: Option<&str>, caps: &Capabilities) -> Chain {
        let mut p: Vec<(String, String)> = vec![("st".into(), "1".into())];
        match imdb.filter(|i| !i.trim().is_empty()) {
            Some(imdb) => {
                p.push(("search".into(), imdb.into()));
                p.push(("sd".into(), "1".into()));
            }
            None => p.push(("search".into(), term.into())),
        }
        let mut cat_groups: Vec<String> = Vec::new();
        let mut tag_groups: Vec<String> = Vec::new();
        for cat in caps.categories.map_to_trackers(categories) {
            let c_split: Vec<&str> = cat.split('&').collect();
            let g_split: Vec<&str> = c_split[0].split('=').collect();
            if g_split.len() > 1 && !cat_groups.iter().any(|g| g == g_split[1]) {
                cat_groups.push(g_split[1].to_string());
            }
            if c_split.len() > 1 {
                let t_split: Vec<&str> = c_split[1].split('=').collect();
                if t_split.len() > 1 && !tag_groups.iter().any(|t| t == t_split[1]) {
                    tag_groups.push(t_split[1].to_string());
                }
            }
        }
        for cat in cat_groups {
            p.push(("cat[]".into(), cat));
        }
        if tag_groups.len() < 7 {
            let any = !tag_groups.is_empty();
            p.push(("tags".into(), tag_groups.join(",")));
            p.push(("tf".into(), if any { "any" } else { "all" }.into()));
        }
        let url = format!(
            "{}browse.php?{}",
            self.base_url,
            query_string(&p, encoding_rs::UTF_8, "&")
        );
        let mut r = util::indexer_request(&url, Some(ACCEPT_HTML));
        r.allow_auto_redirect = false;
        r.encoding = SPEC.encoding;
        Chain::single(r)
    }
}

impl Site for PreToMe {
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
                ("cat[]=22", "PC", "Applications"),
                ("cat[]=22&tags=Windows", "PC0day", "Applications/Windows"),
                ("cat[]=22&tags=MAC", "PCMac", "Applications/MAC"),
                ("cat[]=22&tags=Linux", "PC", "Applications/Linux"),
                ("cat[]=27", "BooksEBook", "Ebooks"),
                ("cat[]=4", "Console", "Games"),
                ("cat[]=4&tags=PC", "PCGames", "Games/PC"),
                ("cat[]=4&tags=RIP", "PCGames", "Games/RIP"),
                ("cat[]=4&tags=ISO", "PCGames", "Games/ISO"),
                ("cat[]=4&tags=XBOX360", "ConsoleXBox360", "Games/XBOX360"),
                ("cat[]=4&tags=PS3", "ConsolePS3", "Games/PS3"),
                ("cat[]=4&tags=Wii", "ConsoleWii", "Games/Wii"),
                ("cat[]=4&tags=PSP", "ConsolePSP", "Games/PSP"),
                ("cat[]=4&tags=GAMES-NSW", "ConsoleOther", "Games/NSW"),
                ("cat[]=4&tags=NDS", "ConsoleNDS", "Games/NDS"),
                ("cat[]=4&tags=Xbox", "ConsoleXBox", "Games/Xbox"),
                ("cat[]=4&tags=NSW", "ConsoleOther", "Games/NSW"),
                ("cat[]=4&tags=PS2", "ConsoleOther", "Games/PS2"),
                ("cat[]=31", "Other", "Miscellaneous"),
                ("cat[]=31&tags=Ebook", "BooksEBook", "Miscellaneous/Ebook"),
                ("cat[]=31&tags=RARFiX", "Other", "Miscellaneous/RARFiX"),
                ("cat[]=19", "Movies", "Movies"),
                ("cat[]=19&tags=x264", "MoviesHD", "Movies/x264"),
                ("cat[]=19&tags=720p", "MoviesHD", "Movies/720p"),
                ("cat[]=19&tags=XviD", "MoviesSD", "Movies/XviD"),
                ("cat[]=19&tags=BluRay", "MoviesHD", "Movies/BluRay"),
                ("cat[]=19&tags=DVDRiP", "MoviesSD", "Movies/DVDRiP"),
                ("cat[]=19&tags=1080p", "MoviesHD", "Movies/1080p"),
                ("cat[]=19&tags=DVD", "MoviesSD", "Movies/DVD"),
                ("cat[]=19&tags=DVDR", "MoviesSD", "Movies/DVDR"),
                ("cat[]=19&tags=WMV", "Movies", "Movies/WMV"),
                ("cat[]=19&tags=CAM", "Movies", "Movies/CAM"),
                ("cat[]=19&tags=2160p", "MoviesUHD", "Movies/2160p"),
                ("cat[]=19&tags=DolbyVision", "Movies", "Movies/DolbyVision"),
                ("cat[]=19&tags=x265", "MoviesHD", "Movies/x265"),
                ("cat[]=6", "Audio", "Music"),
                ("cat[]=6&tags=MP3", "AudioMP3", "Music/MP3"),
                ("cat[]=6&tags=V2", "AudioMP3", "Music/V2"),
                ("cat[]=6&tags=FLAC", "AudioLossless", "Music/FLAC"),
                ("cat[]=6&tags=320kbps", "AudioMP3", "Music/320kbps"),
                ("cat[]=52", "TVSport", "Sport"),
                ("cat[]=52&tags=1080p", "TVSport", "Sport/1080p"),
                ("cat[]=52&tags=720p", "TVSport", "Sport/720p"),
                ("cat[]=52&tags=2160p", "TVSport", "Sport/2160p"),
                ("cat[]=7", "TV", "TV"),
                ("cat[]=7&tags=x264", "TVHD", "TV/x264"),
                ("cat[]=7&tags=720p", "TVHD", "TV/720p"),
                ("cat[]=7&tags=HDTV", "TVHD", "TV/HDTV"),
                ("cat[]=7&tags=XviD", "TVSD", "TV/XviD"),
                ("cat[]=7&tags=BluRay", "TVHD", "TV/BluRay"),
                ("cat[]=7&tags=DVDRiP", "TVSD", "TV/DVDRiP"),
                ("cat[]=7&tags=DVD", "TVSD", "TV/DVD"),
                ("cat[]=7&tags=Documentary", "TVDocumentary", "TV/Documentary"),
                ("cat[]=7&tags=PDTV", "TVSD", "TV/PDTV"),
                ("cat[]=7&tags=HD-DVD", "TVSD", "TV/HD-DVD"),
                ("cat[]=7&tags=1080p", "TVHD", "TV/1080p"),
                ("cat[]=7&tags=2160p", "TVUHD", "TV/2160p"),
                ("cat[]=7&tags=DolbyVision", "TVUHD", "TV/DolbyVision"),
                ("cat[]=7&tags=x265", "TVHD", "TV/x265"),
                ("cat[]=51", "XXX", "XXX"),
                ("cat[]=51&tags=XviD", "XXXXviD", "XXX/XviD"),
                ("cat[]=51&tags=DVDRiP", "XXXDVD", "XXX/DVDRiP"),
                ("cat[]=51&tags=1080p", "XXXx264", "XXX/1080p"),
                ("cat[]=51&tags=2160p", "XXXUHD", "XXX/2160p"),
                ("cat[]=51&tags=720p", "XXXx264", "XXX/720p"),
                ("cat[]=51&tags=VR180", "XXXOther", "XXX/VR180"),
                ("cat[]=51&tags=x264", "XXXx264", "XXX/x264"),
                ("cat[]=51&tags=x265", "XXXx264", "XXX/x265"),
                ("cat[]=51&tags=XXX-VR180", "XXXOther", "XXX/VR180"),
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
            _ => self.request(&term, &c.categories, None, caps),
        }
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        static BR: util::Re = util::Re::new(|| util::regex(r"\<br[\s]{0,1}[\/]{0,1}\>"));
        let page = Page::parse(&r.content());
        let mut out = Vec::new();
        for row in page.qa(page.root(), "table > tbody > tr.browse") {
            let details = must(&page, row, "a[href^=\"details.php?id=\"]")?;
            let title = page.attr(details, "title");
            let info = format!(
                "{}{}",
                self.base_url,
                page.attr(details, "href").unwrap_or_default()
            );
            let download = format!(
                "{}{}",
                self.base_url,
                page.q_attr(row, "a[href^=\"download.php\"]", "href")
                    .unwrap_or_default()
            );
            let added = util::replace_all(
                &BR,
                &inner_html(&page, must(&page, row, "td:nth-of-type(6)")?),
                " ",
            )
            .trim()
            .to_string();
            let cell = |n: usize| -> Result<String, ParseError> {
                Ok(page.text(must(&page, row, &format!("td:nth-of-type({n})"))?))
            };
            let seeders = int(&cell(10)?)?;
            let leechers = int(&cell(11)?)?;
            let cat = page
                .q_attr(row, "td:nth-of-type(1) a[href^=\"browse.php\"]", "href")
                .map(|h| h.rsplit('?').next().unwrap_or("").to_string())
                .unwrap_or_default();
            let mut release = Release::new(Protocol::Torrent);
            release.guid = Some(info.clone());
            release.info_url = Some(info);
            release.download_url = Some(download);
            release.title = title;
            release.categories = caps.categories.map_tracker_to_newznab(&cat);
            release.publish_date = Some(time_ago(&added)?);
            release.size = Some(bytes(&cell(8)?)?);
            release.files = Some(int(&cell(4)?)?);
            release.grabs = Some(int(&cell(9)?)?);
            release.torrent = Some(Torrent {
                seeders: Some(seeders),
                peers: Some(leechers + seeders),
                download_volume_factor: Some(0.0),
                upload_volume_factor: Some(1.0),
                minimum_ratio: Some(0.75),
                minimum_seed_time: Some(216000),
                ..Torrent::default()
            });
            out.push(release);
        }
        Ok(out)
    }

    fn login_needed(&self, r: &Response) -> bool {
        r.has_redirect() || !r.content().contains("logout.php")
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
                r.encoding = SPEC.encoding;
                r.set_cookies(&page.cookies);
                r.set_form(&[
                    ("username".into(), self.username.clone()),
                    ("password".into(), self.password.clone()),
                    ("login_pin".into(), self.pin.clone()),
                    ("returnto".into(), "%2F".into()),
                    ("login".into(), "Login".into()),
                ]);
                r.set_header("Content-Type", Some("application/x-www-form-urlencoded"));
                Ok(Login::Send {
                    request: r,
                    auth: true,
                })
            }
            [.., last] => {
                if self.login_needed(last) {
                    let page = Page::parse(&last.content());
                    let message = page
                        .q_text(page.root(), "table.body_table font[color~=\"red\"]")
                        .map(|t| t.trim().to_string())
                        .unwrap_or_else(|| "Unknown error message, please report.".into());
                    return Err(ParseError::Auth(message));
                }
                Ok(Login::Done(Some(last.cookies.clone())))
            }
        }
    }
}
