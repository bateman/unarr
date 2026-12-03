-- The headphones family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (641, 'Headphones VIP', 'Headphones', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://indexer.codeshy.com",
  "username": "fixture",
  "password": "fixture"
}', 'HeadphonesSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (642, 'Headphones Wrong', 'Headphones', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://indexer.codeshy.com",
  "username": "fixture",
  "password": "wrong"
}', 'HeadphonesSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
