//! Headphones VIP (`Definitions/Headphones`): a private Usenet indexer for
//! music, a Newznab API behind HTTP basic authentication.

use base64::Engine as _;
use serde_json::Value;

use super::util::{self, ACCEPT_RSS};
use super::{map_all, params, Chain, ParseError, Side, Site, Spec};
use crate::prowlarr::caps::Capabilities;
use crate::prowlarr::cardigann::http::{Request, Response};
use crate::prowlarr::release::{self, FeedError, Protocol, Release};
use crate::prowlarr::search::{Criteria, Kind};

static SPEC: Spec = Spec {
    protocol: Protocol::Usenet,
    supports_pagination: true,
    ..Spec::torrent("Headphones", &["https://indexer.codeshy.com"])
};

/// `HeadphonesSettings`' API key, the one every installation sends.
const API_KEY: &str = "964d601959918a578a670984bdee9357";

pub struct Headphones {
    base_url: String,
    username: String,
    password: String,
    api_path: String,
    api_key: String,
}

pub fn site(implementation: &str, settings: &Value) -> Option<Box<dyn Site>> {
    if implementation != "Headphones" {
        return None;
    }
    let s = |k: &str| settings[k].as_str().map(str::to_string);
    Some(Box::new(Headphones {
        base_url: super::base_url_of(&SPEC, settings),
        username: s("username").unwrap_or_default(),
        password: s("password").unwrap_or_default(),
        api_path: s("apiPath").unwrap_or_else(|| "/api".into()),
        api_key: s("apiKey").unwrap_or_else(|| API_KEY.into()),
    }))
}

impl Headphones {
    /// `BasicNetworkCredential`, sent at once.
    fn authorize(&self, r: &mut Request) {
        let token =
            base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", self.username, self.password));
        r.set_header("Authorization", Some(&format!("Basic {token}")));
    }

    /// `GetPagedRequests`.
    fn request(&self, c: &Criteria, search_type: &str, mut p: util::Nvc) -> Chain {
        let mut url = format!(
            "{}{}?t={search_type}&extended=1",
            self.base_url.trim_end_matches('/'),
            self.api_path.trim_end_matches('/')
        );
        if !c.categories.is_empty() {
            let mut cats: Vec<String> = Vec::new();
            for cat in &c.categories {
                let s = cat.to_string();
                if !cats.contains(&s) {
                    cats.push(s);
                }
            }
            url.push_str(&format!("&cat={}", cats.join(",")));
        }
        if !self.api_key.trim().is_empty() {
            url.push_str(&format!("&apikey={}", self.api_key));
        }
        if let Some(limit) = c.limit.filter(|l| *l > 0) {
            p.add("limit", limit.to_string());
        }
        if let Some(offset) = c.offset {
            p.add("offset", offset.to_string());
        }
        let mut r = util::indexer_request(&format!("{url}&{}", p.query_string()), Some(ACCEPT_RSS));
        self.authorize(&mut r);
        Chain::single(r)
    }
}

/// `NewsnabifyTitle`.
fn newznabify(title: &str) -> String {
    title.replace('+', "%20")
}

impl Site for Headphones {
    fn spec(&self) -> &Spec {
        &SPEC
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn capabilities(&self) -> Capabilities {
        let mut caps = Capabilities {
            music: params(&["q"]),
            ..Capabilities::default()
        };
        map_all(
            &mut caps,
            &[
                ("3000", "Audio", ""),
                ("3010", "AudioMP3", ""),
                ("3040", "AudioLossless", ""),
            ],
        );
        caps
    }

    fn requests(&self, c: &Criteria, caps: &Capabilities) -> Chain {
        let term = c.search_term.as_deref().filter(|t| !t.trim().is_empty());
        match c.kind {
            Kind::Music => {
                let mut p = util::Nvc::new();
                if let Some(a) = c.artist.as_deref().filter(|a| !a.trim().is_empty()) {
                    if caps.music_has("artist") {
                        p.add("artist", a);
                    }
                }
                if let Some(a) = c.album.as_deref().filter(|a| !a.trim().is_empty()) {
                    if caps.music_has("album") {
                        p.add("album", a);
                    }
                }
                // Sphinx's garbage on some indexers: without ids, `t=search`.
                if p.0.is_empty() {
                    if let Some(t) = term.filter(|_| caps.search_available()) {
                        p.add("q", newznabify(t));
                    }
                    self.request(c, "search", p)
                } else {
                    if let Some(t) = term.filter(|_| caps.music_available()) {
                        p.add("q", newznabify(t));
                    }
                    self.request(c, &c.search_type, p)
                }
            }
            Kind::Basic => {
                let mut p = util::Nvc::new();
                if let Some(t) = term.filter(|_| caps.search_available()) {
                    p.add("q", newznabify(t));
                }
                self.request(c, &c.search_type, p)
            }
            _ => Chain::default(),
        }
    }

    /// A music search without artist or album is sent, and kept, as
    /// `search`.
    fn search_type(&self, c: &Criteria, caps: &Capabilities) -> Option<String> {
        let artist = c.artist.as_deref().is_some_and(|a| !a.trim().is_empty()) && caps.music_has("artist");
        let album = c.album.as_deref().is_some_and(|a| !a.trim().is_empty()) && caps.music_has("album");
        (c.kind == Kind::Music && !artist && !album).then(|| "search".to_string())
    }

    fn parse(&self, r: &Response, caps: &Capabilities, _side: &mut Side) -> Result<Vec<Release>, ParseError> {
        // `PreProcess`: an error answer that is not XML.
        if r.has_http_error() && r.content_type().is_none_or(|t| !t.contains("xml")) {
            return Err(ParseError::Indexer(format!(
                "Indexer API call resulted in an unexpected StatusCode [{}]",
                super::gazelle::status_name(r.status)
            )));
        }
        let url = r.request.url.clone();
        release::parse_feed(&r.content(), Protocol::Usenet, &url, caps).map_err(|e| match e {
            FeedError::Auth(m) => ParseError::Auth(m),
            FeedError::RequestLimit => ParseError::RequestLimit("API limit reached".into()),
            FeedError::Indexer(m) => ParseError::Indexer(m),
            FeedError::Unsupported(m) | FeedError::Xml(m) => ParseError::Other(m),
        })
    }

    fn download_request(
        &self,
        link: &str,
        _cookies: Option<&[(String, String)]>,
    ) -> Result<Request, ParseError> {
        let mut r = util::built_request(crate::prowlarr::cardigann::http::Method::Get, link);
        self.authorize(&mut r);
        Ok(r)
    }
}
