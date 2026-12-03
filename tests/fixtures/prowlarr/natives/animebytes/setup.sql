-- The animebytes family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (501, 'AnimeBytes', 'AnimeBytes', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "passkey": "fixturepasskeyfixturepasskeyfixt",
  "freeleechOnly": false,
  "excludeRaw": false,
  "excludeHentai": true,
  "searchByYear": false,
  "enableSonarrCompatibility": true,
  "useFilenameForSingleEpisodes": true,
  "addJapaneseTitle": true,
  "addRomajiTitle": true,
  "addAlternativeTitle": true
}', 'AnimeBytesSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (502, 'AnimeBytes Wrong Key', 'AnimeBytes', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "passkey": "wrongpasskeywrongpasskeywrongpas",
  "excludeRaw": true,
  "enableSonarrCompatibility": false,
  "useFilenameForSingleEpisodes": false
}', 'AnimeBytesSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
