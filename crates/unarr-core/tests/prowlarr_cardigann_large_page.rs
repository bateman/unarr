//! A tracker that sends all its torrents on one page (issue #12: Il
//! Corsaro Blu's, 7.3 MB, kept the NAS's core busy for minutes): its
//! search is parsed in time, every row a release, and its test passes.
//! The original parses such a page in well under a second; Unarr's release
//! build does too (about 0.5 s here), this debug build in seconds, and a
//! parsing that grows with the square of the page takes minutes.

mod common;

use std::time::{Duration, Instant};

use chrono::Utc;
use common::xbtit;
use unarr_core::prowlarr::search::Criteria;

/// About 7.5 MB, the size of Il Corsaro Blu's page.
const ROWS: usize = 3000;

/// Far below the minutes of a parsing that is not linear, far above what
/// a debug build takes.
const LIMIT: Duration = Duration::from_secs(40);

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_of_thousands_of_rows_is_searched_in_time() {
    let page = xbtit::torrents(ROWS);
    assert!(page.len() > 7_000_000, "{}", page.len());
    let (service, indexer) = xbtit::setup(ROWS, 100).await;

    let started = Instant::now();
    let failures = tokio::time::timeout(LIMIT, service.test(&indexer, chrono::Utc::now()))
        .await
        .expect("the test ends in time");
    assert_eq!(failures, Vec::<String>::new());
    eprintln!("test: {:?}", started.elapsed());

    let started = Instant::now();
    let criteria = Criteria {
        search_type: "search".into(),
        search_term: Some("Film".into()),
        ..Criteria::default()
    };
    let fetched = tokio::time::timeout(LIMIT, service.fetch(&indexer, &criteria, Utc::now()))
        .await
        .expect("the search ends in time")
        .unwrap();
    eprintln!("search: {:?}", started.elapsed());
    assert_eq!(fetched.releases.len(), ROWS);
    let first = &fetched.releases[0];
    assert_eq!(
        first.title.as_deref().map(str::trim),
        Some("Film 0 2021 1080p H264 ITA ENG AC3 5.1 S01 E1 WEB-DL")
    );
}
