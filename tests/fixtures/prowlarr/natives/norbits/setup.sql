-- The norbits family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (801, 'NorBits', 'NorBits', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "password": "fixture",
  "twoFactorAuthCode": "123456",
  "useFullSearch": false,
  "freeLeechOnly": false
}', 'NorBitsSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (802, 'NorBits Wrong Password', 'NorBits', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "username": "fixture",
  "password": "wrong",
  "useFullSearch": true,
  "freeLeechOnly": true
}', 'NorBitsSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
