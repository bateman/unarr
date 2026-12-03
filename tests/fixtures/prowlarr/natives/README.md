# The natives suites (milestone 5d)

One suite per family of Prowlarr's native indexer classes, each in a folder
of its own: `setup.sql` adds one indexer per class to a copy of the fixture
(after `../golden/setup.sql`), with made-up credentials the mock accepts;
`golden/` holds the requests and the original's answers. The pages the mock
serves for them are under `../trackers/natives/`, with the routes of each
family in `<family>.routes.json` (included by `../trackers/routes.json`).
No tracker is contacted and no account is used: each page is hand-made
from the fields, selectors and errors the class's own parser reads.

- `generate/`: the scripts that write a family's pages, routes, rows and
  request list (`python3 generate/gen_<family>.py`); the pages are
  committed, the scripts are how they were made.
- `unit/`: the answers of the original's indexer unit tests
  (`NzbDrone.Core.Test/Files/Indexers`), which the ports of those tests
  read.

Record a family from the original: `make golden-prowlarr-natives
GROUP=<family>`. Replay: `crates/unarr-api/tests/contract_prowlarr.rs`
replays every folder that has a `setup.sql` on a copy of its own
(`UNARR_CONTRACT_SUITES=natives-<family>` for one).
