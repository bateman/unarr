#!/usr/bin/env bash
# Milestone 6d, first half: golden-trackfile deletes golden-retag's track
# files, so its copy is prepared as golden-retag's is: that list's
# setup.sh, run as it is (scripts/lidarr-fixture.sh passes the data
# directory and the database's file name). Here so that the list, like the
# others, has its own (`make golden-lidarr-trackfile`, scripts/pin-bump.py).
set -euo pipefail
exec bash "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../golden-retag/setup.sh" "$@"
