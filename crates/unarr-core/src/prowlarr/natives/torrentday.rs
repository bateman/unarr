//! TorrentDay (`Definitions/TorrentDay.cs`): a private tracker read by its
//! `t.json` listing, with the browser's cookie.

use serde_json::Value;

use super::util::{self, ACCEPT_RSS};
use super::{map_all, params, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{cookie_header_to_pairs, url_encode, Response};
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: Spec = Spec::torrent(
    "TorrentDay",
    &[
        "https://tday.love/",
        "https://torrentday.cool/",
        "https://secure.torrentday.com/",
        "https://classic.torrentday.com/",
        "https://www.torrentday.com/",
        "https://www.torrentday.me/",
        "https://torrentday.it/",
        "https://td.findnemo.net/",
        "https://td.getcrazy.me/",
        "https://td.venom.global/",
        "https://td.workisboring.net/",
        "https://tday.findnemo.net/",
        "https://tday.getcrazy.me/",
        "https://tday.venom.global/",
        "https://tday.workisboring.net/",
    ],
);

pub struct TorrentDay {
    base_url: String,
    cookie: String,
    freeleech_only: bool,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "TorrentDay" {
        return None;
    }
    Some(Box::new(TorrentDay {
        base_url: super::base_url_of(&SPEC, settings),
        cookie: settings["cookie"].as_str().unwrap_or("").to_string(),
        freeleech_only: settings["freeLeechOnly"].as_bool().unwrap_or(false),
    }))
}

impl TorrentDay {
    /// `GetPagedRequests`.
    fn request(&self, term: &str, categories: &[i32], imdb: Option<&str>, caps: &Capabilities) -> Chain {
        let mut cats = caps.categories.map_to_trackers(categories);
        if cats.is_empty() {
            cats = caps.categories.tracker_categories();
        }
        let mut url = format!("{}t.json?{}", self.base_url, cats.join(";"));
        if self.freeleech_only {
            url.push_str(";free");
        }
        url.push_str(";q=");
        if let Some(imdb) = imdb.filter(|i| !i.trim().is_empty()) {
            url.push_str(imdb);
            url.push_str(&url_encode(" ", encoding_rs::UTF_8));
        }
        url.push_str(&url_encode(term, encoding_rs::UTF_8));
        Chain::single(util::indexer_request(&url, Some(ACCEPT_RSS)))
    }
}

impl Site for TorrentDay {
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
                ("25", "MoviesSD", "Movies/480p"),
                ("96", "MoviesUHD", "Movie/4K"),
                ("11", "MoviesBluRay", "Movies/Bluray"),
                ("5", "MoviesBluRay", "Movies/Bluray-Full"),
                ("103", "MoviesSD", "Movies/Cam"),
                ("3", "MoviesDVD", "Movies/DVD-R"),
                ("21", "MoviesSD", "Movies/MP4"),
                ("22", "MoviesForeign", "Movies/Non-English"),
                ("13", "Movies", "Movies/Packs"),
                ("44", "MoviesSD", "Movies/SD/x264"),
                ("48", "Movies", "Movies/x265"),
                ("1", "MoviesSD", "Movies/XviD"),
                ("24", "TVSD", "TV/480p"),
                ("104", "TVUHD", "TV/4K"),
                ("32", "TVHD", "TV/Bluray"),
                ("31", "TVSD", "TV/DVD-R"),
                ("33", "TVSD", "TV/DVD-Rip"),
                ("46", "TVSD", "TV/Mobile"),
                ("82", "TVForeign", "TV/Non-English"),
                ("14", "TV", "TV/Packs"),
                ("26", "TVSD", "TV/SD/x264"),
                ("7", "TVHD", "TV/x264"),
                ("34", "TVx265", "TV/x265"),
                ("2", "TVSD", "TV/XviD"),
                ("10", "ConsoleNDS", "Nintendo"),
                ("4", "PCGames", "PC/Games"),
                ("18", "ConsolePS3", "PS"),
                ("8", "ConsolePSP", "PSP"),
                ("9", "ConsoleXBox", "Xbox"),
                ("17", "AudioMP3", "Music/Audio"),
                ("27", "Audio", "Music/Flac"),
                ("23", "AudioForeign", "Music/Non-English"),
                ("41", "Audio", "Music/Packs"),
                ("16", "AudioVideo", "Music/Video"),
                ("29", "TVAnime", "Anime"),
                ("42", "AudioAudiobook", "Audio Books"),
                ("20", "Books", "Books"),
                ("102", "BooksForeign", "Books/Non-English"),
                ("30", "TVDocumentary", "Documentary"),
                ("95", "TVDocumentary", "Educational"),
                ("47", "Other", "Fonts"),
                ("43", "PCMac", "Mac"),
                ("45", "AudioOther", "Podcast"),
                ("28", "PC", "Softwa/Packs"),
                ("12", "PC", "Software"),
                ("19", "XXX", "XXX/0Day"),
                ("6", "XXX", "XXX/Movies"),
                ("15", "XXXPack", "XXX/Packs"),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        let term = c.search_term.clone().unwrap_or_default();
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
        if r.has_redirect() {
            let to = r.redirect_url();
            if to.to_lowercase().contains("/login.php") {
                return Err(ParseError::Indexer("We are being redirected to the login page. Most likely your session expired or was killed. Recheck your cookie and try testing the indexer.".into()));
            }
            return Err(ParseError::Indexer(format!(
                "Redirected to {to} from indexer request"
            )));
        }
        let rows = util::json_of(r.content().as_bytes()).map_err(ParseError::Other)?;
        let mut out = Vec::new();
        for row in rows.as_array().map(Vec::as_slice).unwrap_or(&[]) {
            let id = util::int(row, "t");
            let details = format!("{}details.php?id={id}", self.base_url);
            let seeders = util::int(row, "seeders");
            let factor = util::float(row, "download-multiplier").unwrap_or(1.0);
            let category = match row.get("c") {
                Some(Value::String(s)) => s.clone(),
                Some(other) => other.to_string(),
                None => String::new(),
            };
            let mut rel = Release::new(Protocol::Torrent);
            rel.title = util::text(row, "name");
            rel.guid = Some(details.clone());
            rel.download_url = Some(format!("{}download.php/{id}/{id}.torrent", self.base_url));
            rel.info_url = Some(details);
            rel.publish_date = util::from_unix(util::int(row, "ctime"));
            rel.categories = caps.categories.map_tracker_to_newznab(&category);
            rel.size = Some(util::int(row, "size"));
            rel.files = Some(util::int(row, "files") as i32);
            rel.grabs = Some(util::int(row, "completed") as i32);
            rel.imdb_id = crate::prowlarr::search::imdb_number(util::text(row, "imdb-id").as_deref())
                .unwrap_or(0) as i64;
            rel.torrent = Some(Torrent {
                seeders: Some(seeders as i32),
                peers: Some((seeders + util::int(row, "leechers")) as i32),
                download_volume_factor: Some(factor),
                upload_volume_factor: Some(1.0),
                minimum_ratio: Some(1.0),
                minimum_seed_time: Some(259200),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(out)
    }

    /// `GetCookies`: the settings' cookie, always.
    fn cookies(&self, _stored: Option<Vec<(String, String)>>) -> Option<Vec<(String, String)>> {
        Some(cookie_header_to_pairs(&self.cookie))
    }
}
