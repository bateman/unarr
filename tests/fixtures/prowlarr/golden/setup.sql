-- Applied to the copy of prowlarr.db the original records on, and to the
-- copy Unarr's contract test imports: the two download clients point at
-- the mock (scripts/mock-servarr.py), so that a grab from Prowlarr's
-- search reaches a client. Their kinds and the rest of their settings stay.
UPDATE DownloadClients SET Settings = json_set(Settings, '$.host', '127.0.0.1', '$.port', 18989, '$.urlBase', '/nzbget', '$.username', 'mock', '$.password', 'mock') WHERE Id = 1;
UPDATE DownloadClients SET Settings = json_set(Settings, '$.host', '127.0.0.1', '$.port', 18989, '$.urlBase', '/qbittorrent', '$.username', 'mock', '$.password', 'mock') WHERE Id = 2;
