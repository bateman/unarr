//! Port of Lidarr's `ReleaseSearchService` and of the RSS side of its
//! `ReleaseController`: the indexers asked about an album or an artist, or
//! for what is new, and the answers decided.

use chrono::{DateTime, Utc};

use crate::db::Db;
use crate::indexers::rss::ReleaseInfo;
use crate::indexers::IndexerService;
use crate::music::decision::{self, library_albums, BatchLookup, MusicCatalog, MusicDecision, MusicSearch};
use crate::music::downloads::MusicQueueSource;
use crate::music::request::{AlbumQuery, MusicSearchCriteria};
use crate::music::store;

#[derive(Debug)]
pub enum MusicSearchError {
    AlbumNotFound(i64),
    ArtistNotFound(i64),
    Other(anyhow::Error),
}

impl From<anyhow::Error> for MusicSearchError {
    fn from(e: anyhow::Error) -> Self {
        MusicSearchError::Other(e)
    }
}

impl std::fmt::Display for MusicSearchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MusicSearchError::AlbumNotFound(id) => write!(f, "Album with ID {id} does not exist"),
            MusicSearchError::ArtistNotFound(id) => write!(f, "Artist with ID {id} does not exist"),
            MusicSearchError::Other(e) => write!(f, "{e}"),
        }
    }
}

#[derive(Clone)]
pub struct MusicSearchService {
    db: Db,
    indexers: IndexerService,
    queue: Option<MusicQueueSource>,
}

impl MusicSearchService {
    pub fn new(db: Db, indexers: IndexerService) -> MusicSearchService {
        MusicSearchService {
            db,
            indexers,
            queue: None,
        }
    }

    pub fn with_queue(mut self, queue: MusicQueueSource) -> MusicSearchService {
        self.queue = Some(queue);
        self
    }

    fn queue(&self) -> Vec<crate::music::decision::QueuedAlbum> {
        self.queue.as_ref().map(|q| q()).unwrap_or_default()
    }

    /// `AlbumSearch(albumId, missingOnly, userInvokedSearch, interactiveSearch)`.
    pub async fn album_search(
        &self,
        album_id: i64,
        user_invoked: bool,
        interactive: bool,
        now: DateTime<Utc>,
    ) -> Result<Vec<MusicDecision>, MusicSearchError> {
        let found = self
            .db
            .call(move |conn| {
                let Some(album) = store::get_album(conn, album_id)? else {
                    return Ok(None);
                };
                let artist = store::get_artist(conn, album.artist_id)?;
                let albums = library_albums(conn, vec![album])?;
                Ok(Some((albums, artist)))
            })
            .await?;
        let Some((albums, artist)) = found else {
            return Err(MusicSearchError::AlbumNotFound(album_id));
        };
        let Some(artist) = artist else {
            return Err(MusicSearchError::ArtistNotFound(0));
        };
        let album = &albums[0].album;
        let criteria = MusicSearchCriteria {
            artist_name: artist.metadata.name.clone(),
            album: Some(AlbumQuery {
                title: album.title.clone(),
                year: crate::music::decision::mapping::year_of(album.release_date.as_deref()).unwrap_or(0),
                disambiguation: album.disambiguation.clone().unwrap_or_default(),
            }),
        };
        let search = MusicSearch {
            album_title: Some(album.title.clone()),
            artist: artist.into(),
            albums: albums.into(),
            user_invoked,
            interactive,
        };
        self.dispatch(criteria, search, now).await
    }

    /// `ArtistSearch(artistId, missingOnly, userInvokedSearch, interactiveSearch)`:
    /// the artist's monitored albums.
    pub async fn artist_search(
        &self,
        artist_id: i64,
        user_invoked: bool,
        interactive: bool,
        now: DateTime<Utc>,
    ) -> Result<Vec<MusicDecision>, MusicSearchError> {
        let found = self
            .db
            .call(move |conn| {
                let Some(artist) = store::get_artist(conn, artist_id)? else {
                    return Ok(None);
                };
                let albums = store::albums_of_metadata(conn, artist.metadata.id)?
                    .into_iter()
                    .filter(|a| a.monitored)
                    .collect();
                Ok(Some((artist, library_albums(conn, albums)?)))
            })
            .await?;
        let Some((artist, albums)) = found else {
            return Err(MusicSearchError::ArtistNotFound(artist_id));
        };
        let criteria = MusicSearchCriteria {
            artist_name: artist.metadata.name.clone(),
            album: None,
        };
        let search = MusicSearch {
            album_title: None,
            artist: artist.into(),
            albums: albums.into(),
            user_invoked,
            interactive,
        };
        self.dispatch(criteria, search, now).await
    }

    /// `Dispatch`: the indexers asked, the albums' last search time set
    /// when any was, the answers decided, one decision per guid.
    async fn dispatch(
        &self,
        criteria: MusicSearchCriteria,
        search: MusicSearch,
        now: DateTime<Utc>,
    ) -> Result<Vec<MusicDecision>, MusicSearchError> {
        let result = self
            .indexers
            .search_music(&criteria, search.interactive, &search.artist.tags, now)
            .await?;
        if result.indexers_searched > 0 {
            let ids: Vec<i64> = search.albums.iter().map(|a| a.album.id).collect();
            let at = crate::time::format_utc_precise(now);
            self.db
                .call(move |conn| {
                    for id in ids {
                        conn.execute(
                            "UPDATE albums SET last_search_time = ?2 WHERE id = ?1",
                            rusqlite::params![id, at],
                        )?;
                    }
                    Ok(())
                })
                .await?;
        }
        let decisions = self.decide(result.releases, Some(search), false, now).await?;
        Ok(dedupe(decisions))
    }

    /// `GetSearchDecision` and `GetRssDecision`: the releases decided off
    /// the database thread, on what `BatchLookup` reads of the library in
    /// a few short calls, so that other requests are served meanwhile.
    async fn decide(
        &self,
        releases: Vec<ReleaseInfo>,
        search: Option<MusicSearch>,
        pushed: bool,
        now: DateTime<Utc>,
    ) -> anyhow::Result<Vec<MusicDecision>> {
        let queue = self.queue();
        let db = self.db.clone();
        tokio::task::spawn_blocking(move || {
            let (catalog, lookup) = BatchLookup::load(&db, now, search.as_ref())?;
            let catalog = catalog.with_queue(queue);
            Ok(decision::decide(
                &catalog,
                &lookup,
                &releases,
                search.as_ref(),
                pushed,
            ))
        })
        .await?
    }

    /// What the indexers list as new.
    pub async fn fetch_recent(&self, now: DateTime<Utc>) -> anyhow::Result<Vec<ReleaseInfo>> {
        self.indexers.fetch_recent(now).await
    }

    /// `GetRssDecision`.
    pub async fn decide_rss(
        &self,
        releases: Vec<ReleaseInfo>,
        pushed: bool,
        now: DateTime<Utc>,
    ) -> anyhow::Result<Vec<MusicDecision>> {
        self.decide(releases, None, pushed, now).await
    }

    /// `PrioritizeDecisions` on the catalogue as it is now.
    pub async fn prioritize(
        &self,
        decisions: Vec<MusicDecision>,
        now: DateTime<Utc>,
    ) -> anyhow::Result<Vec<MusicDecision>> {
        self.db
            .call(move |conn| {
                let catalog = MusicCatalog::load(conn, now)?;
                Ok(decision::prioritize(&catalog, decisions))
            })
            .await
    }
}

/// `DeDupeDecisions`: one decision per guid, the one with the fewest
/// rejections and then the indexer of higher priority.
pub fn dedupe(decisions: Vec<MusicDecision>) -> Vec<MusicDecision> {
    let mut best: Vec<MusicDecision> = Vec::new();
    for decision in decisions {
        match best
            .iter_mut()
            .find(|d| d.remote.release.guid == decision.remote.release.guid)
        {
            None => best.push(decision),
            Some(current) => {
                let key = |d: &MusicDecision| (d.rejections.len(), d.remote.release.indexer_priority);
                if key(&decision) < key(current) {
                    *current = decision;
                }
            }
        }
    }
    best
}
