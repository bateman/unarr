-- The speedapp family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (311, 'SpeedApp.io', 'SpeedApp', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "email": "fixture@example.invalid",
  "password": "fixture",
  "apiKey": ""
}', 'SpeedAppSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (312, 'RetroFlix', 'RetroFlix', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "email": "fixture@example.invalid",
  "password": "fixture",
  "apiKey": ""
}', 'SpeedAppSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
