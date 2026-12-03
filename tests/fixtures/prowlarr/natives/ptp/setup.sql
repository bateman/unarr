-- The ptp family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (421, 'PassThePopcorn', 'PassThePopcorn', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "aPIUser": "fixture-user",
  "aPIKey": "fixture-ptp-key",
  "freeleechOnly": false,
  "goldenPopcornOnly": false
}', 'PassThePopcornSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
