//! Prowlarr's search cache (a deviation from the original, which asks the
//! indexer each time): a search repeated within its lifetime is answered
//! without the indexer, and written to the history as cached; a search
//! that differs, an RSS fetch, a failed answer, an expired entry, an
//! edited indexer or a cache turned off go to the indexer.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration as StdDuration;

use axum::extract::{Query as AxumQuery, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use chrono::Utc;
use serde_json::json;
use unarr_core::model::{Provider, ProviderKind};
use unarr_core::prowlarr::search::Criteria;
use unarr_core::prowlarr::service::{NabIndexer, Service};
use unarr_core::store;
use unarr_core::{Db, Personality};

const CAPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<caps>
  <limits max="100" default="100"/>
  <searching><search available="yes" supportedParams="q"/></searching>
  <categories><category id="5000" name="TV"/></categories>
</caps>"#;

const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:newznab="http://www.newznab.com/DTD/2010/feeds/attributes/">
  <channel>
    <item>
      <title>The.Pitt.S01E01.1080p.WEB-DL</title>
      <guid>pitt-1</guid>
      <link>http://127.0.0.1:1/get/pitt-1.nzb</link>
      <pubDate>Tue, 01 Dec 2026 00:00:00 +0000</pubDate>
      <enclosure url="http://127.0.0.1:1/get/pitt-1.nzb" length="1000" type="application/x-nzb"/>
      <newznab:attr name="category" value="5000"/>
      <newznab:attr name="size" value="1000"/>
    </item>
  </channel>
</rss>"#;

#[derive(Default)]
struct Site {
    feed_fail: AtomicBool,
    feeds: AtomicUsize,
}

async fn api(
    State(site): State<Arc<Site>>,
    AxumQuery(q): AxumQuery<std::collections::HashMap<String, String>>,
) -> Response {
    let xml = |body: &'static str| ([(header::CONTENT_TYPE, "application/rss+xml")], body).into_response();
    if q.get("t").map(String::as_str) == Some("caps") {
        return xml(CAPS);
    }
    site.feeds.fetch_add(1, Ordering::SeqCst);
    if site.feed_fail.load(Ordering::SeqCst) {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    xml(FEED)
}

struct Fixture {
    service: Arc<Service>,
    db: Db,
    site: Arc<Site>,
}

impl Fixture {
    fn feeds(&self) -> usize {
        self.site.feeds.load(Ordering::SeqCst)
    }

    async fn search(&self, criteria: &Criteria) -> usize {
        self.service.search(criteria, Utc::now()).await.unwrap().len()
    }

    async fn history(&self) -> Vec<store::prowlarr::HistoryRow> {
        self.db
            .call(|c| store::prowlarr::history_of_indexer(c, 1, None, None))
            .await
            .unwrap()
    }
}

/// One Newznab indexer (id 1) on a local stand-in, the cache at `ttl`.
async fn setup(ttl: StdDuration, attributes: serde_json::Value) -> Fixture {
    let site = Arc::new(Site::default());
    let app = Router::new().route("/api", get(api)).with_state(site.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let db = Db::open_in_memory_for(Personality::Prowlarr).unwrap();
    let http = unarr_core::http::Clients::new(Personality::Prowlarr);
    let service = Arc::new(Service::new(db.clone(), http.client, http.no_redirect));
    service.set_rate_limit(StdDuration::ZERO);
    service.set_search_cache(ttl);
    let p = Provider {
        kind: ProviderKind::Indexer,
        id: 1,
        name: "Stand-in".into(),
        implementation: "Newznab".into(),
        config_contract: "NewznabSettings".into(),
        settings: json!({
            "baseUrl": base,
            "apiPath": "/api",
            "apiKey": "key",
            "baseSettings": attributes,
        }),
        tags: Vec::new(),
        attributes: json!({"enable": true, "priority": 25, "redirect": false, "appProfileId": 1, "downloadClientId": 0}),
    };
    db.call(move |c| store::providers::insert_provider(c, &p))
        .await
        .unwrap();
    Fixture { service, db, site }
}

const TTL: StdDuration = StdDuration::from_secs(900);

fn query(term: &str) -> Criteria {
    Criteria {
        search_type: "search".into(),
        search_term: Some(term.into()),
        ..Criteria::default()
    }
}

#[tokio::test]
async fn a_repeated_search_is_answered_from_the_cache_and_recorded_as_cached() {
    let f = setup(TTL, json!({})).await;
    assert_eq!(f.search(&query("The Pitt")).await, 1);
    // Another caller, the same question: the indexer is not asked again.
    let mut again = query("The Pitt");
    again.source = "Radarr".into();
    again.host = "elsewhere".into();
    assert_eq!(f.search(&again).await, 1);
    assert_eq!(f.feeds(), 1);

    let history = f.history().await;
    assert_eq!(history.len(), 2);
    let cached: Vec<_> = history.iter().map(|h| h.data_value("cached")).collect();
    assert!(
        cached.contains(&Some("0")) && cached.contains(&Some("1")),
        "{cached:?}"
    );
    let hit = history
        .iter()
        .find(|h| h.data_value("cached") == Some("1"))
        .unwrap();
    assert_eq!(hit.data_value("elapsedTime"), Some("0"));
    assert_eq!(hit.data_value("queryResults"), Some("1"));
    assert!(hit.successful);
}

#[tokio::test]
async fn searches_that_differ_in_any_parameter_miss() {
    let f = setup(TTL, json!({})).await;
    f.search(&query("The Pitt")).await;
    let variants: Vec<Box<dyn Fn(&mut Criteria)>> = vec![
        Box::new(|c| c.search_term = Some("The Bear".into())),
        Box::new(|c| c.categories = vec![5000]),
        Box::new(|c| c.offset = Some(100)),
        Box::new(|c| c.limit = Some(50)),
        Box::new(|c| c.season = Some(1)),
        Box::new(|c| c.imdb_id = Some("tt1234567".into())),
        Box::new(|c| c.interactive = true),
    ];
    for (n, change) in variants.iter().enumerate() {
        let mut c = query("The Pitt");
        change(&mut c);
        f.search(&c).await;
        assert_eq!(f.feeds(), n + 2, "variant {n} asked the indexer");
    }
}

#[tokio::test]
async fn rss_is_never_cached() {
    let f = setup(TTL, json!({})).await;
    let rss = Criteria {
        search_type: "search".into(),
        ..Criteria::default()
    };
    f.search(&rss).await;
    f.search(&rss).await;
    assert_eq!(f.feeds(), 2);
}

#[tokio::test]
async fn the_indexer_test_bypasses_the_cache() {
    let f = setup(TTL, json!({})).await;
    let p =
        f.db.call(|c| store::providers::get_provider(c, ProviderKind::Indexer, 1))
            .await
            .unwrap()
            .unwrap();
    let indexer = NabIndexer::from_provider(&p).unwrap();
    // The test's own search is a plain query: whatever is kept, it asks.
    f.search(&Criteria {
        search_type: "search".into(),
        search_term: Some("test".into()),
        ..Criteria::default()
    })
    .await;
    assert!(f.service.test(&indexer).await.is_empty());
    assert!(f.service.test(&indexer).await.is_empty());
    assert_eq!(f.feeds(), 3);
}

#[tokio::test]
async fn a_failed_answer_is_not_cached_and_a_hit_leaves_the_status_alone() {
    let f = setup(TTL, json!({})).await;
    f.site.feed_fail.store(true, Ordering::SeqCst);
    // The failure puts the indexer in a back-off: lifted to search again.
    let first = f.feeds();
    assert_eq!(f.search(&query("The Pitt")).await, 0);
    assert!(f.feeds() > first);
    f.db.call(|c| store::provider_status::delete_provider_status(c, ProviderKind::Indexer, 1))
        .await
        .unwrap();
    f.site.feed_fail.store(false, Ordering::SeqCst);
    let before = f.feeds();
    assert_eq!(f.search(&query("The Pitt")).await, 1);
    assert_eq!(f.feeds(), before + 1, "the failure was not kept");

    // The indexer fails now, but the kept answer is served and no failure
    // is recorded: the indexer was not asked.
    f.site.feed_fail.store(true, Ordering::SeqCst);
    let before = f.feeds();
    assert_eq!(f.search(&query("The Pitt")).await, 1);
    assert_eq!(f.feeds(), before);
    let status =
        f.db.call(|c| store::provider_status::provider_status(c, ProviderKind::Indexer, 1))
            .await
            .unwrap();
    assert_eq!(status.escalation_level, 0);
    assert_eq!(status.disabled_till, None);
}

#[tokio::test]
async fn an_entry_expires() {
    let f = setup(StdDuration::from_millis(300), json!({})).await;
    f.search(&query("The Pitt")).await;
    f.search(&query("The Pitt")).await;
    assert_eq!(f.feeds(), 1);
    tokio::time::sleep(StdDuration::from_millis(400)).await;
    f.search(&query("The Pitt")).await;
    assert_eq!(f.feeds(), 2);
}

#[tokio::test]
async fn an_edited_indexer_loses_its_entries() {
    let f = setup(TTL, json!({})).await;
    f.search(&query("The Pitt")).await;
    f.service.forget_searches(2);
    f.search(&query("The Pitt")).await;
    assert_eq!(f.feeds(), 1, "another indexer's edit leaves them");
    f.service.forget_searches(1);
    f.search(&query("The Pitt")).await;
    assert_eq!(f.feeds(), 2);
}

#[tokio::test]
async fn zero_turns_the_cache_off() {
    let f = setup(StdDuration::ZERO, json!({})).await;
    f.search(&query("The Pitt")).await;
    f.search(&query("The Pitt")).await;
    assert_eq!(f.feeds(), 2);
    assert!(f
        .history()
        .await
        .iter()
        .all(|h| h.data_value("cached") == Some("0")));
}

#[tokio::test]
async fn a_cached_answer_does_not_count_against_the_query_limit() {
    let f = setup(TTL, json!({"queryLimit": 2})).await;
    let p =
        f.db.call(|c| store::providers::get_provider(c, ProviderKind::Indexer, 1))
            .await
            .unwrap()
            .unwrap();
    let indexer = NabIndexer::from_provider(&p).unwrap();
    f.search(&query("The Pitt")).await;
    f.search(&query("The Pitt")).await;
    f.search(&query("The Pitt")).await;
    assert_eq!(f.feeds(), 1);
    assert_eq!(f.history().await.len(), 3);
    assert!(!f.service.at_query_limit(&indexer, Utc::now()).await);
    f.search(&query("The Bear")).await;
    assert!(f.service.at_query_limit(&indexer, Utc::now()).await);
}
