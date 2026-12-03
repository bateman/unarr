-- The pixelhd family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (881, 'PiXELHD', 'PixelHD', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "cookie": "session=fixture-pxhd",
  "userAgent": "Mozilla/5.0 (X11; Linux x86_64) Fixture/1.0"
}', 'PixelHDSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
