#!/usr/bin/env bash
# GOLDEN_SETUP of the engine suite: `scripts/prowlarr-fixture.sh golden`
# runs it on the original's copy before the start, with the data folder
# and the database's name. Adds the indexers of setup.sql and puts the
# hand-made definitions in Definitions/Custom, where the original reads
# a user's own.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
data="$1" db="${2:-prowlarr.db}"
python3 -I -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.executescript(open(sys.argv[2], encoding='utf-8').read()); c.commit(); c.close()" "$data/$db" "$here/setup.sql"
mkdir -p "$data/Definitions/Custom"
cp "$here"/definitions/*.yml "$data/Definitions/Custom/"
