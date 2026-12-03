-- The rutracker family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (701, 'RuTracker', 'RuTracker', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "password": "fixture",
  "russianLetters": false,
  "useMagnetLinks": false,
  "addRussianToTitle": false,
  "moveFirstTagsToEndOfReleaseTitle": false,
  "moveAllTagsToEndOfReleaseTitle": false
}', 'RuTrackerSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (702, 'RuTracker Magnets', 'RuTracker', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "password": "fixture",
  "russianLetters": true,
  "useMagnetLinks": true,
  "addRussianToTitle": true,
  "moveFirstTagsToEndOfReleaseTitle": true,
  "moveAllTagsToEndOfReleaseTitle": false
}', 'RuTrackerSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (703, 'RuTracker Tags', 'RuTracker', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "baseUrl": "https://rutracker.org/",
  "username": "fixture",
  "password": "fixture",
  "russianLetters": true,
  "useMagnetLinks": false,
  "addRussianToTitle": false,
  "moveFirstTagsToEndOfReleaseTitle": false,
  "moveAllTagsToEndOfReleaseTitle": true
}', 'RuTrackerSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (704, 'RuTracker Wrong', 'RuTracker', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "password": "wrong"
}', 'RuTrackerSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
