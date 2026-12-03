-- The scenehd family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (621, 'SceneHD', 'SceneHD', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://scenehd.org/",
  "passkey": "0123456789abcdef0123456789abcdef"
}', 'SceneHDSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (622, 'SceneHD Wrong Passkey', 'SceneHD', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://scenehd.org/",
  "passkey": "ffffffffffffffffffffffffffffffff"
}', 'SceneHDSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
