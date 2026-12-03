//! A page whose parsing outlasts the indexer's timeout (issue #12): the
//! search answers with the original's timeout error, and the parsing
//! stops with it, the thread free within a second, rather than going on
//! after the answer. In a test binary of its own: the count of steps
//! running is the process's.

mod common;

use std::time::{Duration, Instant};

use chrono::Utc;
use common::xbtit;
use unarr_core::prowlarr::cardigann::budget;
use unarr_core::prowlarr::search::Criteria;

/// A page this build takes far longer than the timeout to parse.
const ROWS: usize = 12_000;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_parsing_stops_when_the_request_times_out() {
    let (service, indexer) = xbtit::setup(ROWS, 2).await;
    let criteria = Criteria {
        search_type: "search".into(),
        search_term: Some("Film".into()),
        ..Criteria::default()
    };
    let started = Instant::now();
    let fetched = tokio::time::timeout(
        Duration::from_secs(20),
        service.fetch(&indexer, &criteria, Utc::now()),
    )
    .await
    .expect("the search answers at its timeout")
    .unwrap();
    let answered = started.elapsed();
    assert!(fetched.releases.is_empty());
    assert!(answered < Duration::from_secs(5), "{answered:?}");

    // The step that timed out is no longer running a second later.
    let freed = Instant::now();
    while budget::running() > 0 {
        assert!(
            freed.elapsed() < Duration::from_secs(1),
            "still parsing {:?} after the answer",
            freed.elapsed()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
