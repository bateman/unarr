-- The myanonamouse family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (511, 'MyAnonamouse', 'MyAnonamouse', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "mamId": "fixture-mam-id",
  "searchType": 0,
  "searchInDescription": true,
  "searchInSeries": false,
  "searchInFilenames": false,
  "searchLanguages": [
    1
  ],
  "useFreeleechWedge": true
}', 'MyAnonamouseSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (512, 'MyAnonamouse Expired', 'MyAnonamouse', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "mamId": "fixture-expired",
  "searchType": 2
}', 'MyAnonamouseSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
