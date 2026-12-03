//! HDBits (`Definitions/HDBits`): a JSON API, one `POST` of the query
//! (user name and passkey in it) to `api/torrents` per search.

use serde_json::Value;

use super::util::{self, add_query_param, combine_path};
use super::{map_all, params, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Method, Request, Response};
use crate::prowlarr::release::{Protocol, Release, Torrent, EXCLUSIVE, INTERNAL};
use crate::prowlarr::search::{imdb_number, Criteria, Kind};

static HDBITS: Spec = Spec {
    page_size: 100,
    supports_pagination: true,
    legacy_urls: &["https://hdbits.org"],
    ..Spec::torrent("HDBits", &["https://hdbits.org/"])
};

/// `HdBitsMedium` of the mediums whose downloads count half.
const HALF_LEECH_MEDIUMS: [i64; 3] = [1, 5, 4];

/// HDBits with its settings (`HDBitsSettings`).
pub struct HdBits {
    base_url: String,
    username: String,
    api_key: String,
    codecs: Vec<i64>,
    mediums: Vec<i64>,
    origins: Vec<i64>,
    freeleech_only: bool,
    use_filenames: bool,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "HDBits" {
        return None;
    }
    let s = |k: &str| settings[k].as_str().unwrap_or("").to_string();
    let ints = |k: &str| {
        settings[k]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_i64).collect())
            .unwrap_or_default()
    };
    Some(Box::new(HdBits {
        base_url: super::base_url_of(&HDBITS, settings),
        username: s("username"),
        api_key: s("apiKey"),
        codecs: ints("codecs"),
        mediums: ints("mediums"),
        origins: ints("origins"),
        freeleech_only: settings["freeleechOnly"].as_bool().unwrap_or(false),
        use_filenames: settings["useFilenames"].as_bool().unwrap_or(true),
    }))
}

/// A JSON value with its keys in the order written, printed as
/// Newtonsoft's `Formatting.Indented` prints it.
pub(crate) enum J {
    Raw(String),
    List(Vec<J>),
    Object(Vec<(&'static str, J)>),
}

impl J {
    pub(crate) fn text(s: &str) -> J {
        J::Raw(Value::String(s.to_string()).to_string())
    }

    pub(crate) fn write(&self, out: &mut String, indent: usize) {
        let pad = |n: usize| "  ".repeat(n);
        match self {
            J::Raw(r) => out.push_str(r),
            J::List(items) if items.is_empty() => out.push_str("[]"),
            J::List(items) => {
                out.push_str("[\n");
                for (i, item) in items.iter().enumerate() {
                    out.push_str(&pad(indent + 1));
                    item.write(out, indent + 1);
                    out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(indent));
                out.push(']');
            }
            J::Object(fields) if fields.is_empty() => out.push_str("{}"),
            J::Object(fields) => {
                out.push_str("{\n");
                for (i, (k, v)) in fields.iter().enumerate() {
                    out.push_str(&format!("{}\"{k}\": ", pad(indent + 1)));
                    v.write(out, indent + 1);
                    out.push_str(if i + 1 < fields.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(indent));
                out.push('}');
            }
        }
    }
}

/// `TorrentQuery`, the fields of a search.
#[derive(Default)]
struct Query {
    search: Option<String>,
    imdb: Option<i32>,
    tvdb: Option<i32>,
    season: Option<i32>,
    episode: Option<String>,
}

impl HdBits {
    /// `GetRequest`.
    fn request(&self, q: Query, c: &Criteria, caps: &Capabilities) -> Chain {
        let ints = |v: &[i64]| J::List(v.iter().map(|n| J::Raw(n.to_string())).collect());
        let mut fields: Vec<(&'static str, J)> = vec![
            ("username", J::text(&self.username)),
            ("passkey", J::text(&self.api_key)),
        ];
        if let Some(s) = &q.search {
            fields.push(("search", J::text(s)));
        }
        if !c.categories.is_empty() {
            let mut cats: Vec<i64> = Vec::new();
            for m in caps.categories.map_to_trackers(&c.categories) {
                if let Ok(n) = m.parse() {
                    if !cats.contains(&n) {
                        cats.push(n);
                    }
                }
            }
            fields.push(("category", ints(&cats)));
        }
        if !self.codecs.is_empty() {
            fields.push(("codec", ints(&self.codecs)));
        }
        if !self.mediums.is_empty() {
            fields.push(("medium", ints(&self.mediums)));
        }
        if !self.origins.is_empty() {
            fields.push(("origin", ints(&self.origins)));
        }
        if let Some(id) = q.imdb {
            fields.push(("imdb", J::Object(vec![("id", J::Raw(id.to_string()))])));
        }
        if let Some(id) = q.tvdb {
            let mut t = vec![("id", J::Raw(id.to_string()))];
            if let Some(s) = q.season {
                t.push(("season", J::Raw(s.to_string())));
            }
            if let Some(e) = &q.episode {
                t.push(("episode", J::text(e)));
            }
            fields.push(("tvdb", J::Object(t)));
        }
        fields.push(("limit", J::Raw("100".into())));
        if let (Some(l), Some(o)) = (c.limit.filter(|l| *l > 0), c.offset.filter(|o| *o > 0)) {
            fields.push(("page", J::Raw((o / l).to_string())));
        }
        let mut body = String::new();
        J::Object(fields).write(&mut body, 0);
        // `HttpRequestBuilder.Resource("/api/torrents")`: the site's root.
        let url = reqwest::Url::parse(&self.base_url)
            .and_then(|u| u.join("/api/torrents"))
            .map(|u| u.to_string())
            .unwrap_or_else(|_| combine_path(&self.base_url, "/api/torrents"));
        let mut r = Request::new(Method::Post, url);
        r.set_header("Accept", Some("application/json"));
        r.body = Some(("application/json".into(), body.into_bytes()));
        r.set_header("Content-Type", Some("application/json"));
        Chain::single(r)
    }

    fn title(&self, row: &Value) -> Option<String> {
        let file = util::text(row, "filename").filter(|f| !f.trim().is_empty());
        match file {
            Some(f)
                if util::int(row, "type_category") != 7
                    && util::int(row, "type_medium") != 1
                    && self.use_filenames =>
            {
                static TORRENT: util::Re = util::Re::new(|| util::regex(r"(?i)\.torrent"));
                Some(util::replace_all(&TORRENT, &f, ""))
            }
            _ => util::text(row, "name"),
        }
    }

    fn download_factor(row: &Value) -> f64 {
        if util::text(row, "freeleech").as_deref() == Some("yes") {
            return 0.0;
        }
        let category = util::int(row, "type_category");
        if category == 7 {
            return 0.0;
        }
        if HALF_LEECH_MEDIUMS.contains(&util::int(row, "type_medium"))
            || util::int(row, "type_origin") == 1
            || matches!(category, 2 | 3)
        {
            return 0.5;
        }
        1.0
    }
}

/// `HDBits.StatusCode`'s names.
fn status_code(n: i64) -> String {
    [
        "Success",
        "Failure",
        "SslRequired",
        "JsonMalformed",
        "AuthDataMissing",
        "AuthFailed",
        "MissingRequiredParameters",
        "InvalidParameter",
        "ImdbImportFail",
        "ImdbTvNotAllowed",
    ]
    .get(n as usize)
    .map(|s| s.to_string())
    .unwrap_or_else(|| n.to_string())
}

/// A date as Newtonsoft's reader takes it, then `ToUniversalTime()`: an
/// offset (`+0000` too) converted, none read in the machine's zone.
fn added(text: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let t = text.trim();
    let b = t.as_bytes();
    let fixed = if b.len() > 5
        && matches!(b[b.len() - 5], b'+' | b'-')
        && b[b.len() - 4..].iter().all(u8::is_ascii_digit)
    {
        format!("{}:{}", &t[..t.len() - 2], &t[t.len() - 2..])
    } else {
        t.to_string()
    };
    util::local_to_utc(&fixed)
}

impl Site for HdBits {
    fn spec(&self) -> &Spec {
        &HDBITS
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            tv: params(&["q", "season", "ep", "tvdbId"]),
            movie: params(&["q", "imdbId"]),
            flags: vec![INTERNAL, EXCLUSIVE],
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("1", "Movies", "Movie"),
                ("2", "TV", "TV"),
                ("3", "TVDocumentary", "Documentary"),
                ("4", "Audio", "Music"),
                ("5", "TVSport", "Sport"),
                ("6", "Audio", "Audio Track"),
                ("7", "XXX", "XXX"),
                ("8", "Other", "Misc/Demo"),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        let mut q = Query::default();
        match c.kind {
            Kind::Movie => {
                let imdb = imdb_number(c.imdb_id.as_deref()).unwrap_or(0);
                if imdb == 0 && util::is_set(&c.search_term) {
                    static WORDS: util::Re = util::Re::new(|| util::regex(r"[\W]+"));
                    q.search = Some(
                        util::replace_all(&WORDS, &util::sanitized(c.search_term.as_deref()), " ")
                            .trim()
                            .to_string(),
                    );
                }
                if imdb != 0 {
                    q.imdb = Some(imdb);
                }
            }
            Kind::Tv => {
                let tvdb = c.tvdb_id.unwrap_or(0);
                let imdb = imdb_number(c.imdb_id.as_deref()).unwrap_or(0);
                if tvdb == 0 && imdb == 0 && util::is_set(&c.search_term) {
                    q.search = Some(util::sanitized_tv(c));
                }
                if tvdb != 0 {
                    q.tvdb = Some(tvdb);
                    match super::filelist::daily_date(c) {
                        Some(d) => q.search = Some(d.format("%Y-%m-%d").to_string()),
                        None => {
                            q.season = c.season;
                            q.episode = c.episode.clone();
                        }
                    }
                }
                if imdb != 0 {
                    q.imdb = Some(imdb);
                }
            }
            Kind::Music | Kind::Book => return Chain::default(),
            Kind::Basic => {
                if util::is_set(&c.search_term) {
                    q.search = Some(util::sanitized(c.search_term.as_deref()));
                }
            }
        }
        self.request(q, c, caps)
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        if r.status == 403 {
            return Err(ParseError::RequestLimit(
                "HDBits Query Limit Reached. Please try again later.".into(),
            ));
        }
        if r.status != 200 {
            return Err(ParseError::Indexer(format!(
                "Unexpected response status {} code from indexer request",
                super::gazelle::status_name(r.status)
            )));
        }
        let json = util::json_of(&r.data).map_err(ParseError::Other)?;
        let status = match util::prop(&json, "status") {
            Some(Value::Number(n)) => n.as_i64().unwrap_or(-1),
            Some(Value::String(s)) => [
                "success",
                "failure",
                "sslrequired",
                "jsonmalformed",
                "authdatamissing",
                "authfailed",
                "missingrequiredparameters",
                "invalidparameter",
                "imdbimportfail",
                "imdbtvnotallowed",
            ]
            .iter()
            .position(|n| n.eq_ignore_ascii_case(s))
            .map_or(-1, |p| p as i64),
            _ => {
                return Err(ParseError::Other(
                    "Required property 'Status' not found in JSON.".into(),
                ))
            }
        };
        if status != 0 {
            return Err(ParseError::Indexer(format!(
                "HDBits API request returned status code {}: {}",
                status_code(status),
                util::text(&json, "message").unwrap_or_default()
            )));
        }
        let Some(rows) = util::prop(&json, "data").and_then(Value::as_array) else {
            return Err(ParseError::Indexer(
                "Indexer API call response missing result data".into(),
            ));
        };
        let mut out = Vec::new();
        for row in rows {
            if self.freeleech_only && util::text(row, "freeleech").as_deref() != Some("yes") {
                continue;
            }
            let id = util::text(row, "id").unwrap_or_default();
            let seeders = util::int(row, "seeders");
            let imdb = util::prop(row, "imdb");
            let tvdb = util::prop(row, "tvdb");
            let mut rel = Release::new(Protocol::Torrent);
            rel.guid = Some(format!("HDBits-{id}"));
            rel.title = self.title(row);
            rel.size = Some(util::int(row, "size"));
            rel.categories = caps
                .categories
                .map_tracker_to_newznab(&util::int(row, "type_category").to_string());
            let download = add_query_param(&combine_path(&self.base_url, "/download.php"), "id", &id);
            rel.download_url = Some(add_query_param(&download, "passkey", &self.api_key));
            rel.info_url = Some(add_query_param(
                &combine_path(&self.base_url, "/details.php"),
                "id",
                &id,
            ));
            rel.grabs = Some(util::int(row, "times_completed") as i32);
            rel.files = Some(util::int(row, "numfiles") as i32);
            rel.publish_date = util::text(row, "added").and_then(|a| added(&a));
            rel.year = imdb.and_then(|i| util::opt_int(i, "year")).unwrap_or(0);
            rel.imdb_id = imdb.map(|i| util::int(i, "id")).unwrap_or(0);
            rel.tvdb_id = tvdb.and_then(|t| util::opt_int(t, "id")).unwrap_or(0);
            if util::int(row, "type_origin") == 1 {
                rel.flags.push(INTERNAL);
            }
            if util::int(row, "type_exclusive") == 1 {
                rel.flags.push(EXCLUSIVE);
            }
            rel.torrent = Some(Torrent {
                info_hash: util::text(row, "hash"),
                seeders: Some(seeders as i32),
                peers: Some((util::int(row, "leechers") + seeders) as i32),
                download_volume_factor: Some(Self::download_factor(row)),
                upload_volume_factor: Some(if util::int(row, "type_category") == 7 {
                    0.0
                } else {
                    1.0
                }),
                ..Torrent::default()
            });
            out.push(rel);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prowlarr::natives::testing;

    fn movie_criteria() -> Criteria {
        Criteria {
            kind: Kind::Movie,
            search_type: "movie".into(),
            categories: vec![2000, 2010],
            imdb_id: Some("0076759".into()),
            ..Criteria::default()
        }
    }

    /// `HDBitsFixture.should_parse_recent_feed_from_HDBits`, both files.
    #[test]
    fn hdbits_parses_its_recent_feed() {
        let settings = serde_json::json!({"apiKey": "fakekey"});
        let site = site("HDBits", &settings).expect("the class");
        for file in ["HdBits/RecentFeedLongIDs.json", "HdBits/RecentFeedStringIDs.json"] {
            let releases = testing::fetch(site.as_ref(), file, "", &movie_criteria());
            assert_eq!(releases.len(), 2, "{file}");
            let r = &releases[0];
            assert_eq!(r.guid.as_deref(), Some("HDBits-257142"));
            assert_eq!(
                r.title.as_deref(),
                Some("Supernatural.S10E17.1080p.WEB-DL.DD5.1.H.264-ECI")
            );
            assert_eq!(
                r.download_url.as_deref(),
                Some("https://hdbits.org/download.php?id=257142&passkey=fakekey")
            );
            assert_eq!(
                r.info_url.as_deref(),
                Some("https://hdbits.org/details.php?id=257142")
            );
            assert_eq!(
                r.publish_date.map(|d| d.to_rfc3339()).as_deref(),
                Some("2015-04-04T20:30:46+00:00")
            );
            assert_eq!(r.size, Some(1718009717));
            let t = r.torrent.as_ref().expect("a torrent");
            assert_eq!(
                t.info_hash.as_deref(),
                Some("EABC50AEF9F53CEDED84ADF14144D3368E586F3A")
            );
            assert_eq!(t.magnet_url, None);
            assert_eq!(t.peers, Some(47));
            assert_eq!(t.seeders, Some(46));
        }
    }

    /// `HDBitsFixture.should_warn_on_wrong_passkey`.
    #[test]
    fn a_wrong_passkey_is_the_indexers_error() {
        let settings = serde_json::json!({"apiKey": "fakekey"});
        let site = site("HDBits", &settings).expect("the class");
        let body = br#"{"status": 5, "message": "Invalid authentication credentials"}"#.to_vec();
        let answer = testing::response("https://hdbits.org/api/torrents", "", body);
        let e = site
            .parse(&answer, &site.capabilities(), &mut Side::default())
            .expect_err("an error");
        assert_eq!(
            e,
            ParseError::Indexer(
                "HDBits API request returned status code AuthFailed: Invalid authentication credentials"
                    .into()
            )
        );
    }

    fn body(c: &Criteria) -> Value {
        let site = site(
            "HDBits",
            &serde_json::json!({"apiKey": "abcd", "username": "somename"}),
        )
        .expect("the class");
        let chain = site.requests(c, &site.capabilities());
        let r = chain.first().expect("a request");
        serde_json::from_slice(&r.body.as_ref().expect("a body").1).expect("JSON")
    }

    /// `HDBitsRequestGeneratorFixture`.
    #[test]
    fn the_generator_asks_as_the_original() {
        let q = body(&movie_criteria());
        assert_eq!(q["category"].as_array().map(Vec::len), Some(1));
        assert_eq!(q["imdb"]["id"], 76759);
        let mut tv = Criteria {
            kind: Kind::Tv,
            search_type: "tvsearch".into(),
            categories: vec![5000, 5010],
            tvdb_id: Some(392256),
            season: Some(1),
            episode: Some("3".into()),
            ..Criteria::default()
        };
        let q = body(&tv);
        assert_eq!(q["category"].as_array().map(Vec::len), Some(3));
        assert_eq!(q["tvdb"]["id"], 392256);
        assert!(q["search"].is_null());
        assert_eq!(q["tvdb"]["season"], 1);
        assert_eq!(q["tvdb"]["episode"], "3");
        tv.tvdb_id = Some(289574);
        tv.season = Some(2023);
        tv.episode = Some("01/03".into());
        let q = body(&tv);
        assert_eq!(q["category"].as_array().map(Vec::len), Some(3));
        assert_eq!(q["tvdb"]["id"], 289574);
        assert_eq!(q["search"], "2023-01-03");
        assert!(q["tvdb"]["season"].is_null() && q["tvdb"]["episode"].is_null());
    }
}
