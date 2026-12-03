-- The hdbits family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (331, 'HDBits', 'HDBits', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "apiKey": "fixture-passkey",
  "codecs": [],
  "mediums": [],
  "origins": [],
  "freeleechOnly": false,
  "useFilenames": true
}', 'HDBitsSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (332, 'HDBits Wrong Key', 'HDBits', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "apiKey": "wrong",
  "codecs": [
    1,
    5
  ],
  "mediums": [],
  "origins": [],
  "freeleechOnly": false,
  "useFilenames": false
}', 'HDBitsSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
