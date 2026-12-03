-- The beyondhd family of the natives suites (milestone 5d): one indexer
-- per native class, made-up credentials the mock accepts. Applied after
-- golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (521, 'BeyondHD', 'BeyondHD', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "apiKey": "fixtureapikeyfixtureapikeyfixtur",
  "rssKey": "fixturersskeyfixturersskeyfixtur",
  "freeleechOnly": false,
  "limitedOnly": false,
  "refundOnly": false,
  "rewindOnly": false,
  "searchTypes": [
    3,
    8,
    3
  ]
}', 'BeyondHDSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (522, 'BeyondHD Bad RSS Key', 'BeyondHD', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "apiKey": "fixtureapikeyfixtureapikeyfixtur",
  "rssKey": "badrsskeybadrsskeybadrsskeybadrs"
}', 'BeyondHDSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (523, 'BeyondHD Bad API Key', 'BeyondHD', '{
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  },
  "apiKey": "badapikeybadapikeybadapikeybadap",
  "rssKey": "fixturersskeyfixturersskeyfixtur"
}', 'BeyondHDSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
