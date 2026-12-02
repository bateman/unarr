-- Prowlarr's own tables (phase 5). Its indexers, applications, indexer
-- proxies, download clients and notifications are `providers` rows of
-- their kind; what is Prowlarr's alone is here.

-- The originals' AppSyncProfiles: which searches an application may run
-- through an indexer, and the seeders it asks for.
CREATE TABLE app_sync_profiles (
    id                      INTEGER PRIMARY KEY,
    name                    TEXT NOT NULL UNIQUE,
    enable_rss              INTEGER NOT NULL,
    enable_interactive_search INTEGER NOT NULL,
    enable_automatic_search INTEGER NOT NULL,
    minimum_seeders         INTEGER NOT NULL DEFAULT 1
);

-- ApplicationIndexerMapping: Prowlarr's indexer id to each application's
-- own id for the indexer it was synced as.
CREATE TABLE application_indexer_mapping (
    id                  INTEGER PRIMARY KEY,
    indexer_id          INTEGER NOT NULL,
    app_id              INTEGER NOT NULL,
    remote_indexer_id   INTEGER NOT NULL,
    remote_indexer_name TEXT
);

-- IndexerDefinitionVersions: which version of a definition was fetched.
CREATE TABLE indexer_definition_versions (
    id            INTEGER PRIMARY KEY,
    definition_id TEXT NOT NULL UNIQUE,
    file          TEXT NOT NULL UNIQUE,
    sha           TEXT,
    last_updated  TEXT
);

-- Prowlarr's History: one row per query, RSS fetch, grab, login or info
-- request to an indexer. `date` keeps the original's seven decimals,
-- `YYYY-MM-DDTHH:MM:SS.fffffffZ`, so that rows of one second sort as the
-- original sorts them; `data` is the original's string map, as JSON.
CREATE TABLE history (
    id          INTEGER PRIMARY KEY,
    indexer_id  INTEGER NOT NULL,
    date        TEXT NOT NULL,
    data        TEXT NOT NULL DEFAULT '{}',
    event_type  INTEGER,
    download_id TEXT,
    successful  INTEGER NOT NULL
);
CREATE INDEX history_date ON history (date);
CREATE INDEX history_indexer ON history (indexer_id, date);
CREATE INDEX history_download_id ON history (download_id);

-- IndexerStatus keeps the cookies a login left and when they expire.
ALTER TABLE provider_status ADD COLUMN cookies TEXT;
ALTER TABLE provider_status ADD COLUMN cookies_expiration_date TEXT;
