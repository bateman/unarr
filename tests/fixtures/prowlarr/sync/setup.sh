#!/usr/bin/env bash
# The sync suite's copy of the fixture (milestone 5e), before the original
# (or Unarr's contract test) starts on it: the three applications point at
# the hosts the recording's mock passes on, `sonarr.test` and `radarr.test`
# (the real Sonarr and Radarr, each on its own fixture) and `lidarr.test`
# (the mock's Lidarr), with the fixtures' API key; Prowlarr is
# `prowlarr.test` to them. Usage: setup.sh <data dir> <database file name>.
set -euo pipefail
python3 -I - "$1/$2" <<'PY'
import sqlite3, sys
c = sqlite3.connect(sys.argv[1])
key = "0123456789abcdef0123456789abcdef"
for app_id, url in ((1, "http://radarr.test:7878"), (2, "http://sonarr.test:8989"), (3, "http://lidarr.test:8686")):
    c.execute("UPDATE Applications SET Settings = json_set(Settings, '$.baseUrl', ?, '$.prowlarrUrl', ?, '$.apiKey', ?) WHERE Id = ?",
              (url, "http://prowlarr.test:9696", key, app_id))
c.commit()
c.close()
PY
