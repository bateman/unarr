-- The bakabt family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (741, 'BakaBT', 'BakaBT', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "password": "fixture",
  "freeleechOnly": false,
  "addRomajiTitle": true,
  "appendSeason": true,
  "adultContent": false
}', 'BakaBTSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (742, 'BakaBT Refused', 'BakaBT', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "password": "wrong",
  "freeleechOnly": true,
  "addRomajiTitle": false,
  "appendSeason": false,
  "adultContent": true
}', 'BakaBTSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
