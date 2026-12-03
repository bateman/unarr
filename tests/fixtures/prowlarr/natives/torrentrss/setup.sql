-- The torrentrss family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (651, 'EZTV RSS', 'TorrentRssIndexer', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://eztv.unarr.test/ezrss.xml",
  "allowZeroSize": false
}', 'TorrentRssIndexerSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (652, 'Generic RSS', 'TorrentRssIndexer', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://rss.unarr.test/feed.rss/",
  "allowZeroSize": false
}', 'TorrentRssIndexerSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (653, 'Described RSS', 'TorrentRssIndexer', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://rss.unarr.test/described.rss",
  "allowZeroSize": false
}', 'TorrentRssIndexerSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (654, 'Private RSS', 'TorrentRssIndexer', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://private.unarr.test/rss",
  "cookie": "session=fixture-session",
  "allowZeroSize": true,
  "defaultReleaseSize": 512
}', 'TorrentRssIndexerSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (655, 'Private RSS No Cookie', 'TorrentRssIndexer', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://private.unarr.test/rss",
  "allowZeroSize": true
}', 'TorrentRssIndexerSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
