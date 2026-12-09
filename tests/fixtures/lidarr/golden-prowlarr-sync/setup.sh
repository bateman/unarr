#!/usr/bin/env bash
# Prowlarr's copy for its sync into the real Lidarr (milestone 6d): the
# sync suite's setup (tests/fixtures/prowlarr/sync/setup.sh: the
# applications at the hosts the mock passes on, with the fixtures' API
# key), then Radarr's and Sonarr's applications disabled, so that only
# `lidarr.test`, the real Lidarr on a copy of its own fixture, is synced.
# Usage: setup.sh <data dir> <database file name>.
set -euo pipefail
bash "$(dirname "$0")/../../prowlarr/sync/setup.sh" "$1" "$2"
python3 -I - "$1/$2" <<'PY'
import sqlite3, sys
c = sqlite3.connect(sys.argv[1])
c.execute("UPDATE Applications SET SyncLevel = 0 WHERE Id IN (1, 2)")
c.commit()
c.close()
PY
