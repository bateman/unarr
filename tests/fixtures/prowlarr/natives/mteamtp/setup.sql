-- The mteamtp family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (531, 'M-Team - TP', 'MTeamTp', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "apiKey": "fixture-mteam-api-key",
  "freeleechOnly": false
}', 'MTeamTpSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (532, 'M-Team - TP Wrong Key', 'MTeamTp', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://tp.m-team.cc/",
  "apiKey": "wrong",
  "freeleechOnly": true
}', 'MTeamTpSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
