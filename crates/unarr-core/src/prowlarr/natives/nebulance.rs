//! Nebulance (`Definitions/Nebulance.cs`): a ratioless TV tracker whose
//! `api.php` takes the key in the query; a release's category comes from
//! its name (`TvCategoryFromQualityParser`).

use serde_json::Value;

use super::util::{self, Nvc, ACCEPT_JSON};
use super::{params, std_cat, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Method, Request, Response};
use crate::prowlarr::categories::IndexerCategory;
use crate::prowlarr::release::{Protocol, Release, Torrent};
use crate::prowlarr::search::{Criteria, Kind};

static NEBULANCE: Spec = Spec {
    supports_pagination: true,
    ..Spec::torrent("Nebulance", &["https://nebulance.io/"])
};

/// Nebulance with its settings.
pub struct Nebulance {
    base_url: String,
    api_key: String,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "Nebulance" {
        return None;
    }
    Some(Box::new(Nebulance {
        base_url: super::base_url_of(&NEBULANCE, settings),
        api_key: settings["apiKey"].as_str().unwrap_or("").to_string(),
    }))
}

/// `TvCategoryFromQualityParser.ParseTvShowQuality`: TV, TV/SD, TV/HD or
/// TV/UHD from a release's name.
pub fn tv_category_from_quality(name: &str) -> IndexerCategory {
    static SOURCE: util::Re = util::Re::new(|| {
        util::regex(
            r"(?i)\b(?:(?<bluray>BluRay|Blu-Ray|HDDVD|BD)|(?<webdl>WEB[-_. ]DL|WEBDL|WebRip|iTunesHD|WebHD)|(?<hdtv>HDTV)|(?<bdrip>BDRip)|(?<brrip>BRRip)|(?<dvd>DVD|DVDRip|NTSC|PAL|xvidvd)|(?<dsr>WS[-_. ]DSR|DSR)|(?<pdtv>PDTV)|(?<sdtv>SDTV)|(?<tvrip>TVRip))\b",
        )
    });
    static RAW_HD: util::Re = util::Re::new(|| {
        util::regex(r"(?i)\b(?<rawhd>TrollHD|RawHD|1080i[-_. ]HDTV|Raw[-_. ]HD|MPEG[-_. ]?2)\b")
    });
    static RESOLUTION: util::Re = util::Re::new(|| {
        util::regex(
            r"(?i)\b(?:(?<q480p>480p|640x480|848x480)|(?<q576p>576p)|(?<q720p>720p|1280x720)|(?<q1080p>1080p|1920x1080)|(?<q2160p>2160p))\b",
        )
    });
    static CODEC: util::Re = util::Re::new(|| {
        util::regex(r"(?i)\b(?:(?<x264>x264)|(?<h264>h264)|(?<xvidhd>XvidHD)|(?<xvid>Xvid)|(?<divx>divx))\b")
    });
    static HIGH_DEF_PDTV: util::Re = util::Re::new(|| util::regex(r"(?i)hr[-_. ]ws"));
    let normalized = name.trim().replace('_', " ").trim().to_lowercase();
    // The groups of the first match that took part in it.
    let groups = |re: &fancy_regex::Regex| -> Vec<String> {
        match re.captures(&normalized).ok().flatten() {
            Some(c) => re
                .capture_names()
                .flatten()
                .filter(|n| c.name(n).is_some())
                .map(str::to_string)
                .collect(),
            None => Vec::new(),
        }
    };
    let source = groups(&SOURCE);
    let resolution = groups(&RESOLUTION);
    let codec = groups(&CODEC);
    let has = |list: &[String], n: &str| list.iter().any(|g| g == n);
    if has(&source, "webdl") {
        if has(&resolution, "q2160p") {
            return std_cat("TVUHD");
        }
        if has(&resolution, "q1080p") || has(&resolution, "q720p") {
            return std_cat("TVHD");
        }
        if has(&resolution, "q480p") {
            return std_cat("TVSD");
        }
    }
    if has(&source, "hdtv") {
        if has(&resolution, "q2160p") {
            return std_cat("TVUHD");
        }
        if has(&resolution, "q1080p") || has(&resolution, "q720p") {
            return std_cat("TVHD");
        }
        return std_cat("TVSD");
    }
    if has(&source, "bluray") || has(&source, "bdrip") || has(&source, "brrip") {
        if has(&codec, "xvid") || has(&codec, "divx") {
            return std_cat("TVSD");
        }
        if has(&resolution, "q2160p") {
            return std_cat("TVUHD");
        }
        if has(&resolution, "q1080p") || has(&resolution, "q720p") {
            return std_cat("TVHD");
        }
        if has(&resolution, "q480p") || has(&resolution, "q576p") {
            return std_cat("TVSD");
        }
    }
    if has(&source, "dvd") {
        return std_cat("TVSD");
    }
    if has(&source, "pdtv") || has(&source, "sdtv") || has(&source, "dsr") || has(&source, "tvrip") {
        if util::is_match(&HIGH_DEF_PDTV, &normalized) {
            return std_cat("TVHD");
        }
        return std_cat("TVSD");
    }
    if util::is_match(&RAW_HD, &normalized) {
        return std_cat("TVHD");
    }
    std_cat("TV")
}

impl Nebulance {
    /// `GetPagedRequests`.
    fn paged(&self, mut p: Nvc, c: &Criteria) -> Chain {
        p.set("api_key", &self.api_key);
        p.set("per_page", c.limit.unwrap_or(100).to_string());
        if let (Some(limit), Some(offset)) = (c.limit.filter(|l| *l > 0), c.offset.filter(|o| *o > 0)) {
            p.set("page", (offset / limit).to_string());
        }
        let url = format!("{}api.php?{}", self.base_url, p.query_string());
        Chain::single(util::indexer_request(&url, Some(ACCEPT_JSON)))
    }

    fn tv(&self, c: &Criteria) -> Chain {
        let mut p = Nvc::of(&[("action", "search"), ("age", ">0")]);
        if let Some(id) = c.tvmaze_id.filter(|i| *i > 0) {
            p.set("tvmaze", id.to_string());
        } else if util::is_set(&c.imdb_id) {
            p.set("imdb", c.full_imdb_id().unwrap_or_default());
        }
        let query = util::sanitized(c.search_term.as_deref()).trim().to_string();
        if !query.trim().is_empty() {
            p.set("release", &query);
        }
        let show_date = match (c.season, c.episode.as_deref().filter(|e| !e.trim().is_empty())) {
            (Some(season), Some(ep)) => {
                chrono::NaiveDate::parse_from_str(&format!("{season} {ep}"), "%Y %m/%d")
                    .ok()
                    .filter(|_| {
                        // `yyyy MM/dd`: exactly four, two and two digits.
                        let b = ep.as_bytes();
                        season.to_string().len() == 4
                            && b.len() == 5
                            && b[2] == b'/'
                            && b.iter().enumerate().all(|(i, ch)| i == 2 || ch.is_ascii_digit())
                    })
            }
            _ => None,
        };
        if let Some(date) = show_date {
            if !query.trim().is_empty() {
                p.set("name", &query);
            }
            p.set("release", date.format("%Y.%m.%d").to_string());
        } else {
            if let Some(season) = c.season {
                p.set("season", season.to_string());
            }
            if let Some(ep) = c.episode.as_deref().filter(|e| !e.trim().is_empty()) {
                if let Ok(n) = ep.trim().parse::<i32>() {
                    p.set("episode", n.to_string());
                }
            }
        }
        let set = |k: &str| p.get(k).is_some_and(|v| !v.trim().is_empty());
        if (set("season") || set("episode"))
            && !set("name")
            && !set("release")
            && !set("tvmaze")
            && !set("imdb")
        {
            tracing::warn!(
                "NBL API does not support season calls without name, series, id, imdb, tvmaze, or time keys."
            );
            return Chain::default();
        }
        let short = |k: &str| p.get(k).is_some_and(|v| (1..3).contains(&v.chars().count()));
        if short("name") || short("release") {
            tracing::warn!("NBL API does not support release calls that are 2 characters or fewer.");
            return Chain::default();
        }
        self.paged(p, c)
    }
}

impl Site for Nebulance {
    fn spec(&self) -> &Spec {
        &NEBULANCE
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            tv: params(&["q", "season", "ep", "imdbId", "tvMazeId"]),
            supports_raw_search: true,
            ..Capabilities::default()
        };
        for (id, name) in [("1", "TV"), ("2", "TVSD"), ("3", "TVHD"), ("4", "TVUHD")] {
            caps.categories.add_mapping(id, &std_cat(name), None);
        }
        caps
    }

    fn requests(&self, c: &Criteria, _caps: &Capabilities) -> Chain {
        match c.kind {
            Kind::Tv => self.tv(c),
            Kind::Basic => {
                let mut p = Nvc::of(&[("action", "search"), ("age", ">0")]);
                let query = util::sanitized(c.search_term.as_deref()).trim().to_string();
                if !query.trim().is_empty() {
                    p.set("release", &query);
                }
                if p.get("release")
                    .is_some_and(|v| (1..3).contains(&v.chars().count()))
                {
                    return Chain::default();
                }
                self.paged(p, c)
            }
            _ => Chain::default(),
        }
    }

    fn login_needed(&self, _response: &Response) -> bool {
        false
    }

    fn parse(
        &self,
        r: &Response,
        _caps: &Capabilities,
        _side: &mut Side,
    ) -> Result<Vec<Release>, ParseError> {
        if r.status != 200 {
            return Err(ParseError::Indexer(format!(
                "Unexpected response status '{}' code from indexer request. Check the logs for more information.",
                super::gazelle::status_name(r.status)
            )));
        }
        let json = match util::json_of(&r.data) {
            Ok(j) if j.is_object() => j,
            Ok(_) => {
                return Err(ParseError::Indexer(
                    "Unexpected response from indexer request: The JSON value could not be converted to NzbDrone.Core.Indexers.Definitions.NebulanceResponse.".into(),
                ))
            }
            Err(e) => return Err(ParseError::Indexer(format!("Unexpected response from indexer request: {e}"))),
        };
        if let Some(error) = json.get("error").filter(|e| !e.is_null()) {
            return Err(ParseError::Indexer(format!(
                "Indexer API call returned an error [{}]",
                util::text(error, "message").unwrap_or_default()
            )));
        }
        let mut out = Vec::new();
        let items = util::items(&json, "items");
        if util::int(&json, "total_results") == 0 || items.is_empty() {
            return Ok(out);
        }
        for row in items {
            let details = format!("{}torrents.php?id={}", self.base_url, util::int(row, "group_id"));
            let release_title = util::text(row, "rls_name");
            let title = release_title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .or_else(|| util::text(row, "group_name"))
                .unwrap_or_default();
            let seed = util::int(row, "seed");
            let mut rel = Release::new(Protocol::Torrent);
            rel.guid = Some(details.clone());
            rel.info_url = Some(details);
            rel.download_url = util::text(row, "download");
            rel.title = Some(title.trim().to_string());
            rel.categories = vec![tv_category_from_quality(&release_title.ok_or_else(|| {
                ParseError::Other("Object reference not set to an instance of an object.".into())
            })?)];
            rel.size = Some(util::int(row, "size"));
            rel.files = Some(util::items(row, "file_list").len() as i32);
            rel.publish_date = util::utc_of_text(&util::text(row, "rls_utc").unwrap_or_default());
            rel.grabs = Some(util::int(row, "snatch") as i32);
            if let Some(imdb) = util::text(row, "imdb_id").filter(|i| !i.trim().is_empty()) {
                rel.imdb_id = crate::prowlarr::search::imdb_number(Some(imdb.trim())).unwrap_or(0) as i64;
            }
            if let Some(id) = util::opt_int(row, "tvmaze_id").filter(|i| *i > 0) {
                rel.tvmaze_id = id;
            }
            let scene = util::prop(row, "tags").and_then(Value::as_array).map(|tags| {
                tags.iter()
                    .any(|t| t.as_str().is_some_and(|s| s.eq_ignore_ascii_case("scene")))
            });
            let season = util::text(row, "cat").unwrap_or_default().to_uppercase() == "SEASON";
            rel.torrent = Some(Torrent {
                seeders: Some(seed as i32),
                peers: Some((seed + util::int(row, "leech")) as i32),
                scene,
                minimum_ratio: Some(0.0),
                minimum_seed_time: Some(if season { 432000 } else { 86400 }),
                download_volume_factor: Some(0.0),
                upload_volume_factor: Some(1.0),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(out)
    }

    fn download_request(
        &self,
        link: &str,
        _cookies: Option<&[(String, String)]>,
    ) -> Result<Request, ParseError> {
        Ok(Request::new(Method::Get, link))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_name_gives_its_tv_category() {
        assert_eq!(
            tv_category_from_quality("Show.S01E01.2160p.WEB-DL.x265-GRP").id,
            5045
        );
        assert_eq!(
            tv_category_from_quality("Show.S01E01.720p.HDTV.x264-GRP").id,
            5040
        );
        assert_eq!(tv_category_from_quality("Show.S01E01.HDTV.x264-GRP").id, 5030);
        assert_eq!(tv_category_from_quality("Show.S01E01.BluRay.XviD-GRP").id, 5030);
        assert_eq!(
            tv_category_from_quality("Show.S01E01.DSR.HR.WS.x264-GRP").id,
            5040
        );
        assert_eq!(tv_category_from_quality("Show.S01E01-GRP").id, 5000);
    }
}
