#!/usr/bin/env bash
# The writes suite's copy (milestone 5e): writes/setup.sql applied to it.
# Usage: setup.sh <data dir> <database file name>.
set -euo pipefail
python3 -I -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.executescript(open(sys.argv[2], encoding='utf-8').read()); c.commit(); c.close()" \
    "$1/$2" "$(dirname "$0")/setup.sql"
