#!/usr/bin/env bash
# Milestone 6c, second half: the fixture with renaming on, for
# golden-rename (scripts/lidarr-fixture.sh runs it on the copy with the data
# directory and the database's file name; the replay makes the same change).
set -euo pipefail
python3 -I -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute('UPDATE NamingConfig SET RenameTracks = 1'); c.commit(); c.close()" "$1/$2"
