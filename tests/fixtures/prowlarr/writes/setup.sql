-- The writes suite (milestone 5e), applied after golden/setup.sql to the
-- copy the original records on and to the one Unarr's contract test
-- imports: the applications disabled, so that an indexer written here is
-- synced nowhere (the sync has a suite of its own, sync/).
UPDATE Applications SET SyncLevel = 0;
