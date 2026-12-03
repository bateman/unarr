//! BitHDTV (`Definitions/BitHDTV.cs`): a private HD tracker read from its
//! `torrents.php` page with the browser's cookie.

use serde_json::Value;

use super::html;
use super::html::Page;
use super::util::{self, Nvc, ACCEPT_HTML};
use super::{map_all, params, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{cookie_header_to_pairs, encoding_for, Response};
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: std::sync::LazyLock<Spec> = std::sync::LazyLock::new(|| Spec {
    encoding: encoding_for("iso-8859-1"),
    ..Spec::torrent("BitHDTV", &["https://www.bit-hdtv.com/"])
});

pub struct BitHdtv {
    base_url: String,
    cookie: String,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "BitHDTV" {
        return None;
    }
    Some(Box::new(BitHdtv {
        base_url: super::base_url_of(&SPEC, settings),
        cookie: settings["cookie"].as_str().unwrap_or("").to_string(),
    }))
}

/// `MapTorznabCapsToTrackers(categories, mapChildrenCatsToParent: true)`:
/// a subcategory asked for also asks for its parent.
fn map_with_parents(caps: &Capabilities, query: &[i32]) -> Vec<String> {
    let mut asked: Vec<i32> = query.to_vec();
    for &q in query {
        if q >= 100_000 || caps.categories.tree().iter().any(|c| c.id == q) {
            continue;
        }
        if let Some(parent) = caps
            .categories
            .tree()
            .iter()
            .find(|c| c.sub_categories.iter().any(|s| s.id == q))
        {
            asked.push(parent.id);
        }
    }
    caps.categories.map_to_trackers(&asked)
}

/// `new UriBuilder(url).ToString()` without its query: the port written
/// even when it is the scheme's own.
fn uri_builder(url: &str) -> String {
    match reqwest::Url::parse(url) {
        Ok(u) => format!(
            "{}://{}:{}{}",
            u.scheme(),
            u.host_str().unwrap_or(""),
            u.port_or_known_default().unwrap_or(0),
            u.path()
        ),
        Err(_) => url.to_string(),
    }
}

impl BitHdtv {
    /// `GetPagedRequests`: by an IMDb id, its link first, then title and
    /// description.
    fn request(&self, term: &str, categories: &[i32], imdb: Option<&str>, caps: &Capabilities) -> Chain {
        let cats = map_with_parents(caps, categories);
        let cat = if cats.len() == 1 {
            cats[0].clone()
        } else {
            "0".into()
        };
        let mut qc = Nvc::of(&[("cat", &cat)]);
        let url = uri_builder(&format!("{}/torrents.php", self.base_url.trim_end_matches('/')));
        let request = |qc: &Nvc| {
            let mut r = util::indexer_request(&format!("{url}?{}", qc.query_string()), Some(ACCEPT_HTML));
            r.encoding = SPEC.encoding;
            r
        };
        let mut pages = Vec::new();
        match imdb.filter(|i| !i.trim().is_empty()) {
            Some(imdb) => {
                qc.add("search", imdb);
                qc.add("options", "4");
                pages.push(request(&qc));
                qc.set("Options", "1");
                pages.push(request(&qc));
            }
            None => {
                qc.add("search", term);
                qc.add("options", "0");
                pages.push(request(&qc));
            }
        }
        let mut chain = Chain::default();
        chain.add(pages);
        chain
    }
}

impl Site for BitHdtv {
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
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("1", "TVAnime", "Anime"),
                ("2", "MoviesBluRay", "Movies/Blu-ray"),
                ("4", "TVDocumentary", "Documentaries"),
                ("6", "AudioLossless", "HQ Audio"),
                ("7", "Movies", "Movies"),
                ("8", "AudioVideo", "Music Videos"),
                ("9", "Other", "Other"),
                ("5", "TVSport", "Sports"),
                ("10", "TV", "TV"),
                ("12", "TV", "TV/Seasonpack"),
                ("11", "XXX", "XXX"),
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
        let mut page = Page::parse(&r.content());
        for id in page.qa(page.root(), "#needseed") {
            page.doc.remove(id);
        }
        let mut out: Vec<Release> = Vec::new();
        let Some(table) = page.q(page.root(), "table[align=center] + br + table > tbody") else {
            return Ok(out);
        };
        for row in page.children(table).into_iter().skip(1) {
            let cell = |i: usize| html::child(&page, row, i);
            let q_link = page.q(cell(2)?, "a").ok_or_else(|| {
                ParseError::Other("Object reference not set to an instance of an object.".into())
            })?;
            let title = page.attr(q_link, "title");
            let details = util::absolute(&page.attr(q_link, "href").unwrap_or_default())?;
            if out.iter().any(|r| r.guid.as_deref() == Some(details.as_str())) {
                continue;
            }
            let files = util::coerce_int(&page.text(cell(3)?))?;
            let grabs = util::coerce_int(&page.text(cell(7)?))?;
            let download = page
                .q_attr(row, "a[href^=\"download.php\"]", "href")
                .ok_or_else(|| {
                    ParseError::Other("Object reference not set to an instance of an object.".into())
                })?;
            let download = util::absolute(&format!("{}{download}", self.base_url))?;
            let cat_href = page
                .children(cell(1)?)
                .first()
                .and_then(|a| page.attr(*a, "href"))
                .unwrap_or_default();
            let cat_url = reqwest::Url::parse(&format!("{}{cat_href}", self.base_url)).map_err(|_| {
                ParseError::Other("Invalid URI: The format of the URI could not be determined.".into())
            })?;
            let cat = cat_url
                .query_pairs()
                .find(|(k, _)| k.eq_ignore_ascii_case("cat"))
                .map(|(_, v)| v.into_owned())
                .unwrap_or_default();
            let date = page.text(cell(5)?).trim().to_string();
            let published = util::local_wall(util::parse_exact(&date, "yyyy-MM-ddHH:mm:ss")?);
            let size = util::get_bytes(&page.text(cell(6)?))?;
            let seeders = util::coerce_int(page.text(cell(8)?).trim())?;
            let leechers = util::coerce_int(page.text(cell(9)?).trim())?;
            let (down, up) = match page.attr(row, "bgcolor").as_deref() {
                Some("#DDDDDD") => (1.0, 2.0),
                Some("#FFFF99") => (0.0, 1.0),
                Some("#CCFF99") => (0.0, 2.0),
                _ => (1.0, 1.0),
            };
            let mut release = Release::new(Protocol::Torrent);
            release.title = title;
            release.files = Some(files);
            release.grabs = Some(grabs);
            release.guid = Some(details.clone());
            release.info_url = Some(details);
            release.download_url = Some(download);
            release.categories = caps.categories.map_tracker_to_newznab(&cat);
            release.publish_date = Some(published);
            release.size = Some(size);
            release.torrent = Some(Torrent {
                seeders: Some(seeders),
                peers: Some(leechers + seeders),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(172800),
                download_volume_factor: Some(down),
                upload_volume_factor: Some(up),
                ..Torrent::default()
            });
            out.push(release);
        }
        Ok(out)
    }

    fn login_needed(&self, _r: &Response) -> bool {
        false
    }

    fn cookies(&self, _stored: Option<Vec<(String, String)>>) -> Option<Vec<(String, String)>> {
        Some(cookie_header_to_pairs(&self.cookie))
    }
}
