//! Port of Lidarr's `NewznabRequestGenerator` and of its search criteria:
//! what an indexer is asked about music. RSS is `t=music` over the
//! configured categories; a search goes by artist (and album) where the
//! indexer's `audio-search` takes `q`, `artist` and `album`, and by text as
//! a second tier, tried only when the first found nothing. The URLs
//! themselves (categories, key, paging) are built by the shared generator.

use crate::indexers::request::{newznabify_title, RequestChain, RequestGenerator};
use crate::net_regex;
use crate::parser::netregex::Lazy;
use crate::parser::title::remove_accent;

static NON_WORD_RE: Lazy = net_regex!(r"[^\w']+");
static BEGINNING_THE_RE: Lazy = net_regex!(r"^the\s");
static SINGLE_QUOTES_RE: Lazy = net_regex!("[\u{0060}\u{00B4}\u{2018}\u{2019}]");
static REPEATED_PLUS_RE: Lazy = net_regex!(r"\+{2,}", case_sensitive);

/// `SearchCriteriaBase.GetQueryTitle`: a title as an indexer is asked for
/// it, its words joined by `+`.
pub fn query_title(title: &str) -> String {
    let title = if title == "Various Artists" { "VA" } else { title };
    let clean = BEGINNING_THE_RE.replace_all(title, "");
    let clean = SINGLE_QUOTES_RE.replace_all(&clean, "'");
    let clean = NON_WORD_RE.replace_all(&clean, "+");
    let clean = REPEATED_PLUS_RE.replace_all(&clean, "+");
    let clean = remove_accent(&clean);
    let clean = clean.trim_matches(['+', ' ']);
    if clean.is_empty() {
        title.to_string()
    } else {
        clean.to_string()
    }
}

/// What a music search asks: an artist, and for an album search the album.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MusicSearchCriteria {
    pub artist_name: String,
    /// `None` for an artist search.
    pub album: Option<AlbumQuery>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AlbumQuery {
    pub title: String,
    /// 0 when the album has no release date.
    pub year: i64,
    pub disambiguation: String,
}

impl MusicSearchCriteria {
    /// `ArtistQuery`.
    pub fn artist_query(&self) -> &str {
        &self.artist_name
    }

    /// `CleanArtistQuery`.
    pub fn clean_artist_query(&self) -> String {
        query_title(&self.artist_name)
    }

    /// `AlbumQuery`: the title, and its disambiguation after a `+`.
    pub fn album_query(&self) -> String {
        match &self.album {
            Some(a) if a.disambiguation.trim().is_empty() => a.title.clone(),
            Some(a) => format!("{}+{}", a.title, a.disambiguation),
            None => String::new(),
        }
    }

    /// `CleanAlbumQuery`.
    pub fn clean_album_query(&self) -> String {
        query_title(&self.album_query())
    }
}

/// `GetRecentRequests`: `t=music` when the indexer has an audio search,
/// else the plain one.
pub fn recent_requests(generator: &RequestGenerator<'_>) -> RequestChain {
    let search_type = if generator.caps.supported_audio_search_parameters.is_some() {
        "music"
    } else if generator.caps.supported_search_parameters.is_some() {
        "search"
    } else {
        return vec![Vec::new()];
    };
    vec![generator
        .paged_requests(&generator.settings.categories, search_type, "")
        .into_iter()
        .collect()]
}

/// `GetSearchRequests(AlbumSearchCriteria)` and
/// `GetSearchRequests(ArtistSearchCriteria)`.
pub fn search_requests(generator: &RequestGenerator<'_>, criteria: &MusicSearchCriteria) -> RequestChain {
    let caps = generator.caps;
    let categories = &generator.settings.categories;
    let supports_audio = caps.supports_audio_param("q")
        && caps.supports_audio_param("artist")
        && caps.supports_audio_param("album");
    let mut chain: RequestChain = Vec::new();
    if supports_audio {
        let raw = caps.audio_text_search_engine == "raw";
        let artist = if raw {
            criteria.artist_query().to_string()
        } else {
            criteria.clean_artist_query()
        };
        let parameters = match &criteria.album {
            Some(album) => {
                let album_query = if raw {
                    criteria.album_query()
                } else {
                    criteria.clean_album_query()
                };
                let mut q = format!(
                    "&artist={}&album={}",
                    newznabify_title(&artist),
                    newznabify_title(&album_query)
                );
                if artist == album_query && album.year > 0 {
                    q.push_str(&format!("&year={}", album.year));
                }
                q
            }
            None => format!("&artist={}", newznabify_title(&artist)),
        };
        // `AddAudioPageableRequests`: the original puts the parameters
        // after an empty `q=`.
        chain.push(
            generator
                .paged_requests(categories, "music", &format!("&q={parameters}"))
                .into_iter()
                .collect(),
        );
    }
    if caps.supports_search_param("q") {
        let raw = caps.text_search_engine == "raw";
        let artist = if raw {
            criteria.artist_query().to_string()
        } else {
            criteria.clean_artist_query()
        };
        let query = match &criteria.album {
            Some(album) => {
                let album_query = if raw {
                    criteria.album_query()
                } else {
                    criteria.clean_album_query()
                };
                if artist == album_query {
                    format!("{artist}+{album_query}+{}", album.year)
                } else {
                    format!("{artist}+{album_query}")
                }
            }
            None => artist,
        };
        chain.push(
            generator
                .paged_requests(categories, "search", &format!("&q={}", newznabify_title(&query)))
                .into_iter()
                .collect(),
        );
    }
    chain
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::indexers::caps::parse_caps;
    use crate::indexers::settings::NewznabSettings;

    fn settings() -> NewznabSettings {
        NewznabSettings {
            base_url: "http://127.0.0.1:18989/music/newznab".into(),
            api_key: "k".into(),
            categories: vec![3000, 3010, 3030, 3040],
            ..NewznabSettings::default()
        }
    }

    // The shapes are those the real Lidarr sent the mock while the goldens
    // were recorded (`.cache/lidarr/mock-requests.jsonl`).
    #[test]
    fn an_album_search_goes_by_artist_and_album_then_by_text() {
        let s = settings();
        let c = parse_caps(
            r#"<caps><searching><search available="yes" supportedParams="q"/>
            <audio-search available="yes" supportedParams="q,artist,album"/></searching></caps>"#,
            "http://x/api?t=caps",
        )
        .unwrap();
        let g = RequestGenerator {
            settings: &s,
            caps: &c,
            page_size: 100,
            max_pages: 1,
        };
        let criteria = MusicSearchCriteria {
            artist_name: "Franz Ferdinand".into(),
            album: Some(AlbumQuery {
                title: "Tonight: Franz Ferdinand".into(),
                year: 2009,
                disambiguation: String::new(),
            }),
        };
        let chain = search_requests(&g, &criteria);
        assert_eq!(
            chain[0][0][0],
            "http://127.0.0.1:18989/music/newznab/api?t=music&cat=3000,3010,3030,3040&extended=1&apikey=k&offset=0&limit=100&q=&artist=Franz%20Ferdinand&album=Tonight%20Franz%20Ferdinand"
        );
        assert_eq!(
            chain[1][0][0],
            "http://127.0.0.1:18989/music/newznab/api?t=search&cat=3000,3010,3030,3040&extended=1&apikey=k&offset=0&limit=100&q=Franz%20Ferdinand%20Tonight%20Franz%20Ferdinand"
        );
        let rss = recent_requests(&g);
        assert_eq!(
            rss[0][0][0],
            "http://127.0.0.1:18989/music/newznab/api?t=music&cat=3000,3010,3030,3040&extended=1&apikey=k&offset=0&limit=100"
        );
    }

    #[test]
    fn query_titles_are_the_originals() {
        assert_eq!(query_title("The Glove"), "Glove");
        assert_eq!(query_title("Good God’s Urge"), "Good+God's+Urge");
        assert_eq!(query_title("Various Artists"), "VA");
        assert_eq!(query_title("???"), "???");
    }
}
