# Development

How to build and test Unarr. [DESIGN.md](DESIGN.md) holds the reasoning
and every decision, [releasing.md](releasing.md) how a version is cut,
[../ROADMAP.md](../ROADMAP.md) where the work stands.

## Make targets

`make help` lists them all. The usual ones:

    make ui            # fetch the official Sonarr, Radarr and Prowlarr UIs and Prowlarr's definitions (needed by make check)
    make check         # fmt check, clippy, tests, the scripts' tests (what CI runs)
    make panic-test    # what a panic costs, on a release build with the test-only switch (CI runs it too)
    make ui-smoke      # every page of the embedded UIs in a headless browser, on the fixtures (CI runs it too)
    make run           # run unarrd from source on the Sonarr fixture
    make run-both      # Sonarr on 8989, Radarr on 7878 and Prowlarr on 9696, on the fixtures
    make golden        # re-record the Sonarr contract-test goldens (golden-radarr, golden-prowlarr for the others)
    make bazarr        # replay Bazarr's requests against a running unarrd (bazarr-radarr for movies)
    make anonymize     # anonymised copy of a backup zip or config dir (FROM=..., APP=sonarr|radarr|prowlarr, OUT=...)
    make docker        # build ghcr.io/unarr-hq/unarr:dev locally
    make check-name    # name availability across registries (NAME=...)

## The web UIs

The official web UIs are embedded at build time. `make ui` fetches them
from the pinned releases (`upstream/<app>.pin`) into
`crates/unarr-api/ui/<app>/`, and Prowlarr's indexer definitions into
`crates/unarr-core/definitions/prowlarr/`, before `cargo build`. Without
them the binary serves the API and a placeholder page.

## Contract tests

The contract tests replay requests recorded from the real originals
(`tests/fixtures/<app>/golden/`) against Unarr on the imported fixture, an
anonymised real database (`make anonymize` produces one from a backup).
`make golden` re-records the responses by running the pinned official
release.

## Workspace

- `unarr-core`: the domain.
- `unarr-api`: the compatible HTTP surface.
- `unarr-import`: reads the originals' databases.
- `unarr-mock`: test doubles for indexers, download clients and metadata
  servers.
- `unarrd`: the daemon.
