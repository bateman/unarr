-- The engine suite (milestone 5c): five indexers on the hand-made
-- definitions of engine/definitions, which setup.sh puts in the
-- Definitions/Custom folder, made-up credentials the mock accepts.
-- Applied after golden/setup.sql, to the original's copy and to Unarr's.
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (101, 'Unarr Engine XML', 'Cardigann', '{
  "definitionFile": "unarr-engine-xml",
  "extraFieldData": {
    "username": "fixture",
    "password": "fixture"
  },
  "baseUrl": "https://engine.test/xml/",
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  }
}', 'CardigannSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (102, 'Unarr Engine Post', 'Cardigann', '{
  "definitionFile": "unarr-engine-post",
  "extraFieldData": {
    "username": "fixture",
    "password": "fixture",
    "2facode": "123456",
    "sort": 0,
    "freeleech": false
  },
  "baseUrl": "https://engine.test/post/",
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  }
}', 'CardigannSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (103, 'Unarr Engine JSON', 'Cardigann', '{
  "definitionFile": "unarr-engine-json",
  "extraFieldData": {
    "cookie": "session=mock-cookie-1; uid=7"
  },
  "baseUrl": "https://engine.test/json/",
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  }
}', 'CardigannSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (104, 'Unarr Engine Form', 'Cardigann', '{
  "definitionFile": "unarr-engine-form",
  "extraFieldData": {
    "username": "fixture",
    "password": "fixture"
  },
  "baseUrl": "https://engine.test/form/",
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  }
}', 'CardigannSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) VALUES (105, 'Unarr Engine Captcha', 'Cardigann', '{
  "definitionFile": "unarr-engine-captcha",
  "extraFieldData": {
    "username": "fixture",
    "password": "fixture"
  },
  "baseUrl": "https://engine.test/captcha/",
  "baseSettings": {
    "limitsUnit": 0
  },
  "torrentBaseSettings": {
    "preferMagnetUrl": false
  }
}', 'CardigannSettings', 1, 25, '2026-12-01 00:00:00Z', 0, 1, '[]', 0);
