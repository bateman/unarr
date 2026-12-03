-- The gazellegames family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (411, 'GazelleGames', 'GazelleGames', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "apikey": "fixture-ggn-key",
  "passkey": "fixture-passkey",
  "searchGroupNames": false,
  "freeleechOnly": false
}', 'GazelleGamesSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
