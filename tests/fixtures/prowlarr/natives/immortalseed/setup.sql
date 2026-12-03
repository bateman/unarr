-- The immortalseed family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (811, 'ImmortalSeed', 'ImmortalSeed', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "password": "fixture",
  "freeleechOnly": false
}', 'ImmortalSeedSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (812, 'ImmortalSeed Wrong Password', 'ImmortalSeed', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "password": "wrong",
  "freeleechOnly": false
}', 'ImmortalSeedSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
