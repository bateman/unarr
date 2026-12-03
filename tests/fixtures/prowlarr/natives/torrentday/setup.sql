-- The torrentday family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (611, 'TorrentDay', 'TorrentDay', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://tday.love/",
  "cookie": "uid=4242; pass=fixture-pass",
  "freeLeechOnly": false
}', 'TorrentDaySettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (612, 'TorrentDay Expired', 'TorrentDay', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://tday.love/",
  "cookie": "uid=4242; pass=expired",
  "freeLeechOnly": true
}', 'TorrentDaySettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
