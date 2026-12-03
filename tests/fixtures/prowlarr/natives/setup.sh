#!/usr/bin/env bash
# GOLDEN_SETUP of the natives suites: `scripts/prowlarr-fixture.sh golden`
# runs it on the original's copy before the start, with the data folder
# and the database's name. Adds the indexers of the family named by
# NATIVES_GROUP (its folder's setup.sql), one per native class.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
data="$1" db="${2:-prowlarr.db}"
group="${NATIVES_GROUP:?NATIVES_GROUP names the family folder under natives/}"
python3 -I -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.executescript(open(sys.argv[2], encoding='utf-8').read()); c.commit(); c.close()" "$data/$db" "$here/$group/setup.sql"
