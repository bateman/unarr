<p align="center">
  <img src="docs/logo/unarr.svg" alt="Unarr logo" width="160">
</p>

# Unarr

[![CI](https://github.com/bateman/unarr/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/bateman/unarr/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)

Unarr is one small binary that replaces Sonarr, Radarr and Prowlarr: the
same APIs, the official web UIs and the same API keys, with your existing
databases imported at first start, so the tools around them keep working
unchanged. Lidarr is planned, not there yet. The name reads as *un arr*
("one arr" in Italian) and *un-arr*.

It needs a fraction of the memory. At rest, Sonarr and Radarr took 522 MiB
together and Unarr serving both 40 MiB (a library of 38 series and 193
movies, 2026-12-07); Prowlarr, Sonarr and Radarr took 914 MiB and Unarr
serving all three 50 MiB (Prowlarr's test fixture, 2026-12-03), each pair
measured on the same machine: see
[docs/originals-comparison.md](docs/originals-comparison.md).

> **Preview.** No version is released yet. The first, 0.1.0, will be a
> preview until the soak of [#10](https://github.com/bateman/unarr/issues/10)
> is over. See [CHANGELOG.md](CHANGELOG.md) and [ROADMAP.md](ROADMAP.md).

## Getting started

The image is `ghcr.io/bateman/unarr`, for amd64 and arm64.

| Tag | Follows |
|---|---|
| `main` | every push to `main`: use this one until the first release |
| `latest` | the newest release (from 0.1.0 on) |
| `0.1.0` | that release, never moved: the way back after a bad upgrade |
| `0.1` | the newest patch of 0.1 |

Each personality listens on the port of the application it replaces, read
from its `config.xml`: Sonarr 8989, Radarr 7878, Prowlarr 9696 by default.
`/config` holds Unarr's own data, one folder per personality. The container
runs as user 65532: when `/config` is a host folder, set `user:` to its
owner.

### A fresh install

```yaml
services:
  unarr:
    image: ghcr.io/bateman/unarr:main
    user: "1000:1000"            # owner of ./unarr
    environment:
      UNARR_PERSONALITIES: sonarr
    ports:
      - "8989:8989"
    volumes:
      - ./unarr:/config
      - /data:/data              # your media and downloads
    restart: unless-stopped
```

Only Sonarr runs unless `UNARR_PERSONALITIES` says otherwise
(`sonarr,radarr,prowlarr` for all three). A blank start generates a new API
key, as the originals do.

### Moving from Sonarr, Radarr and Prowlarr

Unarr imports each original at its first start: the database
(`sonarr.db`, `radarr.db`, `prowlarr.db`) and `config.xml`, with the port,
URL base, API key, login and authentication settings, and copies the
posters in `MediaCover`. It opens the original's files read-only and never
writes to them.

1. Stop the originals. Back up their config folders.
2. Mount each config folder read-only, and your media and downloads at the
   same paths the originals saw: the imported root folders and download
   client paths are used as they are.
3. Start Unarr, here with all three:

   ```yaml
   services:
     unarr:
       image: ghcr.io/bateman/unarr:main
       user: "1000:1000"
       environment:
         UNARR_PERSONALITIES: sonarr,radarr,prowlarr
         UNARR_IMPORT_FROM: /import/sonarr,/import/radarr,/import/prowlarr
       ports:
         - "8989:8989"
         - "7878:7878"
         - "9696:9696"
       volumes:
         - ./unarr:/config
         - ./sonarr:/import/sonarr:ro
         - ./radarr:/import/radarr:ro
         - ./prowlarr:/import/prowlarr:ro
         - /data:/data
       networks:
         media:
           aliases: [sonarr, radarr, prowlarr]
       restart: unless-stopped
   networks:
     media: {}
   ```

   Each personality takes the folder that holds its database. A folder
   without one stops the start with a message, rather than starting blank.
4. Open the web UIs and log in as before.

What keeps working unchanged: every client holding an original's API key
and address. Prowlarr, Bazarr and Recyclarr were run against Unarr's
Sonarr and Radarr and needed no change. The network aliases above keep the host names
(`sonarr`, `radarr`, `prowlarr`) other containers already use; the
indexers Prowlarr synced into Sonarr and Radarr keep pointing at
`http://prowlarr:9696/<id>/`.

**The way back**: stop Unarr and start the original on its own folder,
which Unarr has not touched. The original does not know what Unarr did
meanwhile (grabs, imports, new series or movies, changed settings).

[docs/configuration.md](docs/configuration.md) lists every option and
variable, the originals' environment overrides, the log files and the
health check.

## Major features

- Sonarr, Radarr and Prowlarr at the versions pinned in
  [upstream/](upstream), as their clients see them: `/api/v3` and
  `/api/v1`, the SignalR feed, the official web UIs, every settings page.
- Search on Newznab and Torznab indexers, with the originals' decision
  rules (qualities, profiles, custom formats).
- Download clients: SABnzbd, NZBGet, qBittorrent, Transmission.
- Completed downloads imported and renamed, media info through `ffprobe`
  (not in the image: mount one and set `UNARR_FFPROBE`).
- Series and movies looked up, added and refreshed from the originals'
  metadata servers.
- Notifications: Discord, webhook, Plex. Import lists: Simkl, and IMDb
  lists for Radarr.
- Prowlarr: the Cardigann indexer definitions with their daily update, the
  native indexers, FlareSolverr and HTTP or SOCKS proxies, the sync into
  Sonarr, Radarr and Lidarr, inside Unarr or outside it.
- Backups and restore, an original's backup included.
- One static binary, one process; a panic costs one request or one
  command, not the process.

What it does not do: other notifications, import lists, download clients or
indexer kinds (they keep their settings and do nothing); metadata files
(Kodi, Emby and the like); import scripts; HTTPS (put a reverse proxy in
front); OIDC sign-in; a UI language other than English; PostgreSQL; its own
updater (change the image tag); Lidarr.
[#49](https://github.com/bateman/unarr/issues/49) lists what is left out by
decision, [docs/audit/7-triage.md](docs/audit/7-triage.md) every known
difference.

Clients read the original's version in `system/status` (`version`), and
Unarr's own in `packageVersion`; [CHANGELOG.md](CHANGELOG.md) says which
originals each release answers as. New original releases are followed one
by one ([#9](https://github.com/bateman/unarr/issues/9)).

## Support

Report bugs and questions in [GitHub issues](https://github.com/bateman/unarr/issues).

For a difference from the original, attach:

- Unarr's version (*Package Version* in System > Status, or the image
  tag) and the personality;
- what you did, what the original does, what Unarr does;
- the request and the answer when an API client is involved;
- the log at debug or trace level (`/config/<personality>/logs/` in the
  image).

Remove API keys, passwords, host names and paths first. Do not attach a
database or `config.xml`: they hold credentials.

## Development

Unarr is written in Rust. `make ui` fetches the official web UIs and
Prowlarr's indexer definitions at the pinned versions; `make check` runs
formatting, clippy and the tests, as CI does. See
[docs/development.md](docs/development.md) for the other targets,
[docs/DESIGN.md](docs/DESIGN.md) for the design and every decision,
[docs/releasing.md](docs/releasing.md) for releases and
[ROADMAP.md](ROADMAP.md) for where it stands.

## License

[GPL-3.0-or-later](LICENSE). Unarr reuses code from the GPL-licensed
Sonarr, Radarr, Prowlarr and Lidarr projects where it makes sense.

Unarr is not affiliated with Sonarr, Radarr, Prowlarr, Lidarr or the
Servarr team. The embedded web UIs are their builds and carry their names
and logos.
