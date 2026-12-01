# Phase 5: Prowlarr

Work order for the fourth personality (issue #12). Read `docs/DESIGN.md`
first (sections 2, 4 to 9 for the goals, the architecture and the targets,
7 and 21.13 for the user agents, 15 to 18 for what the Radarr milestones
decided, 19 for what is open), then `docs/audit/README.md` (what goldens
cannot see), then `docs/phase-4-radarr.md`, the template this document
follows. Prowlarr differs from the two earlier personalities more than
Radarr differed from Sonarr: it has no media, no parser, no decision engine
and no import, and its core is a part Unarr has no twin of, the indexer
definitions and the engine that runs them.

## Goal

`unarrd --personalities sonarr,radarr,prowlarr` also replaces Prowlarr: port
9696, `/api/v1`, `prowlarr.db` and `config.xml` imported, the official
Prowlarr web UI embedded, the same API key. The applications it feeds,
inside Unarr or outside it, keep being synced and keep searching and
grabbing through it.

## The map

Taken on 1 December 2026 from `main` at `3cfb375` and from Prowlarr's source
at `v3.1.0.5799`, the latest stable release (`master` branch of the
Servarr update server, 23 November 2026). The maintainer's NAS runs
3.0.2.5780 (issue #10); both are at migration 44, so a backup of the one
imports as a backup of the other.

### Prowlarr in numbers

| Area | In Prowlarr 3.1.0 | Unarr has |
|------|-------------------|-----------|
| API | 129 operations on 93 paths (`src/Prowlarr.Api.V1/openapi.json`), against 280 routes counted for Sonarr and 259 for Radarr by audits 3 and 8 | the shared ones, below |
| Database | 20 tables, 44 migrations; the log in `logs.db` beside `prowlarr.db` | the shared tables |
| Code | `NzbDrone.Core` 82 thousand lines of C#, of which `Indexers/` 37 thousand (the Cardigann engine 3.5), `Applications/` 5.2; `Prowlarr.Api.V1` 4.6 | |
| Cardigann definitions | 583 YAML files (schema v11; v12 holds one more, the update service falls back to v11 for the rest): 445 private, 59 semi-private, 79 public; answers parsed as HTML 406, JSON 148, XML 29; login by `get` 155, `cookie` 140, `form` 124, `post` 83, none 81; 48 mention a captcha; 21 kinds of filter | none |
| Native indexers | 64 classes under `Indexers/Definitions`: Newznab (18 presets and a generic one), Torznab (3 and a generic one), Cardigann itself, Torrent RSS, TorrentPotato, five base classes (Gazelle, UNIT3D, AvistaZ, SpeedApp...) and some 50 sites | the Newznab and Torznab consumer (`unarr-core/src/indexers`, 3.5 thousand lines of Rust) |
| Applications | Sonarr, Radarr, Lidarr, Readarr, Whisparr, Mylar, LazyLibrarian; sync levels Disabled, AddOnly, FullSync; app profiles | the server side of the sync (`scripts/prowlarr-replay.py` replays Prowlarr's calls into it) |
| Indexer proxies | FlareSolverr, HTTP, SOCKS4, SOCKS5, applied by tag | one proxy for the whole personality (`outbound.rs`, `config/host`) |
| Download clients (for a grab from Prowlarr's search) | 16 kinds | SABnzbd, NZBGet, qBittorrent, Transmission |
| Notifications | 20 kinds; events: grab, health issue and restored, application update | Discord, webhook, Plex transports |
| Health checks | 20, of which 11 about indexers, applications, proxies and definitions | the machinery and the shared checks |
| Scheduled tasks | 9: messaging cleanup, cache, update check, health, housekeeping, history cleanup, definitions update (daily), application indexer sync (6 hours), backup | the queue, executor and scheduler |
| Housekeepers | 15 | the machinery |
| UI strings | 822 in `en.json` | the localisation machinery |

### The API, by what Unarr already serves

- **Shared with Sonarr and Radarr, reusable with Prowlarr's shapes checked
  by goldens**: `system/status`, `system/task`, `system/backup` and the
  restore, `system/restart`, `system/shutdown`, `system/routes`, `health`,
  `command`, `tag` and `tag/detail`, `customfilter`, `config/host`,
  `config/ui`, `config/downloadclient`, `log`, `log/file`, `update`,
  `localization`, `filesystem`, `downloadclient` and `notification` with
  their `schema`, `test`, `testall`, `action` and `bulk`, `/ping`, `/login`,
  `/logout`, `/api`, `/content`, the SignalR hub.
- **Prowlarr's own**: `indexer` (its resource carries the definition name,
  privacy, protocol, capabilities, app profile and the definition's fields),
  `indexer/categories`, `indexerstatus`, `indexerstats`, `indexerproxy`,
  `applications`, `appprofile`, `history` (`indexer`, `since`), `search`
  (`GET`, `POST`, `bulk`), `config/development`.
- **The served side, outside the API prefix and keyed by `apikey`**:
  `GET /{id}/api` (also `/api/v1/indexer/{id}/newznab`): Newznab or Torznab
  `t=caps`, `search`, `tvsearch`, `movie`, `music`, `book`, answered in the
  protocol's XML with Prowlarr's categories; `GET /{id}/download` (also
  `/api/v1/indexer/{id}/download`): the release fetched through Prowlarr,
  the link carried AES-encrypted with the `DownloadProtectionKey` of the
  `Config` table, or a redirect when the indexer allows it. This is what the
  applications' indexers point at (`http://prowlarr:9696/{id}/`), and what
  the maintainer's Sonarr and Radarr in Unarr call today.

### The tables

`Config`, `Users`, `Tags`, `ScheduledTasks`, `Commands`, `CustomFilters`,
`UpdateHistory`, `DownloadClients`, `DownloadClientStatus`, `Notifications`,
`NotificationStatus` have counterparts in Unarr's schema and importers.
New: `Indexers` (settings are JSON whose fields come from the definition),
`IndexerStatus` (with the cookies a login left, and their expiry),
`IndexerDefinitionVersions`, `IndexerProxies`, `Applications`,
`ApplicationStatus`, `ApplicationIndexerMapping` (Prowlarr's indexer id to
each application's indexer id), `AppSyncProfiles`, `History` (one row per
query, RSS, grab or auth, with its `Data`: source, host, query, categories,
elapsed time, results, the URL of a grab).

### The definitions and where they come from

- **The engine** (`Indexers/Definitions/Cardigann`): a definition gives
  links, capabilities and categories, the settings the UI shows, a login
  (method, path, inputs, selectors for errors and for success, a captcha),
  search paths with inputs and a Go-template syntax for the query, the rows
  and fields to read (CSS selectors over HTML, JSON paths, XML), the filters
  applied to each field, and the download (selectors, infohash, a request
  before). Unarr has no part of it: the consumer side it has reads Newznab
  and Torznab XML only.
- **The server**: on start and every 24 hours the original asks
  `https://indexers.prowlarr.com/master/12` for the list, fetches a missing
  definition one by one and the whole set as `package.zip`, keeps them under
  `<AppData>/Definitions`, and reads `<AppData>/Definitions/Custom` for the
  user's own. Without the server it reads what is on disk. Eighteen
  definitions are blocked from the server because they moved to C#.
- **The public repository** (`github.com/Prowlarr/Indexers`,
  `definitions/v11` and `v12`) is what the server serves. 69 commits touched
  `definitions/v11` between 1 September and 1 December 2026, on 61 distinct
  days: almost all are the automated sync from Jackett's definitions,
  near daily. Prowlarr itself released four times in the same months.
  The definitions change about fifteen times as often as the releases.
- **The maintainer's backup carries its definitions**: `<AppData>/Definitions`
  is in the original's data folder, so the importer can find the exact
  version of each definition the installation ran.

### The maintainer's indexers, as far as the logs say

Seventeen indexers, fed to Unarr's Sonarr and Radarr and to the original
Lidarr. Twelve are named in the soak's logs; in Prowlarr 3.1.0 they are:

| Indexer | Kind in 3.1.0 | What it needs |
|---------|---------------|---------------|
| DOGnzb, altHUB, Miatrix | Newznab presets | the Newznab consumer Unarr has, and an API key |
| Usenet Crawler | not a preset any more: a generic Newznab | the same |
| Mularr | neither a preset nor a definition: a generic Newznab or Torznab, to confirm | the same |
| Knaben | native C# (`Knaben.cs`, a JSON API) | a port of one class |
| The Pirate Bay | Cardigann, public, a JSON API | the engine, JSON |
| LimeTorrents, TorrentDownload | Cardigann, public, HTML | the engine, HTML |
| Uindex, kickasstorrents (`kickasstorrents-ws`) | Cardigann, public, HTML; the definitions mention FlareSolverr | the engine, and FlareSolverr if the site asks for it |
| Il Corsaro Blu | Cardigann, semi-private, a form login | the engine, the login, the cookies kept |

The six definitions together use 14 of the 21 filters (`andmatch`, `append`,
`dateparse`, `diacritics`, `prepend`, `querystring`, `re_replace`, `regexp`,
`replace`, `split`, `timeago`, `tolower`, `toupper`, `trim`), HTML and JSON
answers, and one login method (`form`). Five indexers are not named in the
logs. The plan holds whatever they are; what depends on the list is said in
each milestone and in the sizing.

Issue #31 belongs here: LimeTorrents' latest releases are lost between the
indexer and the apps. Prowlarr 3.1.0's changelog has "Multiple categories
support for Cardigann definitions", which may be the cause or the cure; the
recording of 5c settles which, with the original at the pin.

## Where the earlier phases left things

From `main` at `3cfb375` (1 December 2026): 147 thousand lines of Rust (core
96, API 38, mocks 8, importer 3, daemon 3), 882 tests, some 850 golden
requests for Sonarr and 1,000 for Radarr, CI green. Sonarr and Radarr run on
the maintainer's NAS in one container (issue #10, the soak counting since 23
November).

**Already parameterised by personality:** ports, API prefix, application
name, database and log file names, data directory, backup names, the
emulated version and migration (`upstream/<app>.pin`,
`unarr-core/src/pin.rs`), the importer and the defaults (`unarrd` `open_database`),
the migration sets (`unarr-core/src/db.rs`), the router and feed
(`routes::api_router`, `feed_router`), the schema catalogue
(`unarr-api/src/schemas.rs`), the strings, the embedded UI (`ui.rs`), the
`PUT` resources (`lib.rs`), one set of HTTP clients with the personality's
proxy, certificates and user agent (`http::Clients`, `http::user_agent`),
one runtime, scheduler and log dispatcher per personality, the panic
boundary (section 20). `Personality::Lidarr` exists and falls back to
Sonarr's tables in each `match` on the type (some thirty); a fourth variant follows the same
road, with its own arm in each.

**What `--personalities prowlarr` does today:** nothing; the daemon does not
know the name.

**Hard-wired, to be made a choice for Prowlarr:**

- `unarr-core/src/lib.rs`: the `Personality` type (port 9696, `/api/v1`,
  `Prowlarr`, `prowlarr.db`, `unarr-prowlarr.db`), and `docs/DESIGN.md`
  section 4's diagram. The first task of 5a.
- `unarrd/src/main.rs`: the personality's name, the importer, the defaults.
- `unarr-api`: the router has no notion of routes outside the API prefix
  other than the calendar feed and `/api`: `/{id}/api` and `/{id}/download`
  are new, keyed by the `apikey` parameter. `ui.rs` embeds `ui/sonarr/` and
  `ui/radarr/`; the login form's `rememberMe` differs by personality.
- `unarr-core/src/http.rs`: one set of clients per personality. Prowlarr
  chooses a proxy per indexer (indexer proxies by tag) and keeps cookies per
  indexer: a client per proxy, and a cookie store per indexer.
- `unarr-core/src/pin.rs` and `build.rs`: `upstream/prowlarr.pin`.
- Tooling: `scripts/<app>-fixture.sh` (one per application),
  `scripts/arr-anonymize.py --app`, `record-golden.py`, `route-audit.py`,
  `http-audit.py`, `compare-originals.py`, `upstream-triage.py` and
  `pin-bump.py` (one upstream per application; the definitions are a second
  one), the Makefile, CI's UI cache, the image's health check.
- The mocks: `scripts/mock-servarr.py` and `unarr-mock` play the indexers
  (Newznab and Torznab) and the download clients; Prowlarr needs them to play
  the trackers (HTML, JSON and XML sites, a login) and the applications
  (Sonarr's, Radarr's and Lidarr's indexer API, for the sync).

**Reusable as they are:** authentication and users, allowed hosts, trusted
networks, forwarded headers, the HTTP layer outside the bodies (section 22),
the SignalR hub and its recording, `config.xml`, backups and the restore,
log files and the cleansing of keys in them, health, the command queue,
executor and scheduler, tags, custom filters, the provider CRUD on a schema
catalogue with status and back-off, the Discord and webhook transports, the
four download clients (to add a release, not to track it), the Newznab and
Torznab consumer (`indexers/{client,rss,caps}.rs`: Prowlarr's Newznab and
Torznab indexers are the same requests), the global proxy settings, the
contract harness, `record-golden.py`, the anonymiser's machinery.

**With no counterpart:** the definitions engine, the native indexers, the
definitions' source and update, the served Newznab and Torznab (Unarr reads
that XML, never writes it), the download proxy and its protected links,
query and grab limits per indexer, Prowlarr's search across indexers and
its release resource, the standard category tree and each indexer's mapping
to it, indexer proxies (FlareSolverr above all), the applications and their
sync, app profiles, the statistics, Prowlarr's history.

**What is not there at all:** the series and movie families. Nothing of
`tv/`, `movies/`, the parsers, the decision engine, the import or the
metadata providers is used by this personality. Its weight is in the
indexer layer.

## How the fourth personality is added

Decided in phase 4 and kept: parallel modules, shared generics, extraction
only on second use, the earlier goldens as the safety net (no Sonarr or
Radarr golden re-recorded by this phase), migrations per personality, router,
schemas, UI and strings per personality. Added for Prowlarr:

- **A `prowlarr/` family** in `unarr-core` (indexer definitions, engine,
  native indexers, search, the served protocol, applications, statistics,
  history) and `routes/prowlarr/` in `unarr-api`, as `movies/` and
  `routes/radarr/` were.
- **The consumer side moves only when shared.** Prowlarr's Newznab and
  Torznab indexers make the requests `unarr-core/src/indexers` already
  makes. What Prowlarr needs of it is moved to a neutral place in its own
  commit, with both earlier replays green before and after.
- **Sonarr and Radarr in the same process stay clients over HTTP**, as the
  originals are (decision 2 below, recommended).
- **The definitions are data, not code.** The engine reads the YAML as the
  original does; no definition is translated into Rust. A native indexer is
  ported as code, as the original has it.

## Scope, in four milestones

Issue #12 guessed three: read-only; indexers and engine; applications and
the rest. The map moves two things:

- **The served protocol does not depend on the engine.** Newznab and Torznab
  indexers, about a third of the known list, go through the same search,
  limits, history, categories and served XML as a Cardigann one, and Unarr
  can already reach them and mock them. Serving them first proves the whole
  chain between the applications and an indexer before the largest unknown
  is started.
- **The engine is the one part with no twin and no shape to copy.** In a
  milestone of its own its size is measured, not guessed, and the milestone
  can be cut again if it grows, as 4c was.
- **The application sync is not needed to replace Prowlarr on the NAS.**
  The applications already hold indexers pointing at
  `http://prowlarr:9696/{id}/` with Prowlarr's API key; the importer keeps
  the ids and the key, so those indexers keep working before any sync is
  run. The sync goes with the writes, last.

Each milestone lands on `main` on its own, with its status table appended
here, as the Radarr milestones did.

### 5a. Prowlarr, read-only

1. **The fourth personality** (first, in its own commit): `Personality::Prowlarr`
   with port, prefix, names and files; `docs/DESIGN.md` section 4's diagram
   and table; the `prowlarr` name in `unarrd`. If the maintainer accepts it,
   `prowlarr` as a branch flavor in `CLAUDE.md` (today `sonarr`, `radarr`,
   `lidarr`, `core`), so that this phase's branches are
   `prowlarr/phase-5a-readonly` and so on; until then, `core/`.
2. **Oracle and fixture.** `upstream/prowlarr.pin` (the release of decision
   9); `scripts/prowlarr-fixture.sh` beside the other two: the tarball pinned
   by SHA-256, started without Docker, tasks frozen, the definitions server
   out of reach so the definitions come from the fixture's folder (the
   original falls back to the disk); `make ui-prowlarr`, `make
   golden-prowlarr`, `make prowlarr`. The anonymiser for `prowlarr.db`
   (decision 3). The fixture is the maintainer's backup; until it arrives, a
   small one built by driving the real Prowlarr's API, with the known
   indexers added against hosts that do not resolve.
3. **Per-personality plumbing**: migrations, router (with the routes outside
   the prefix), schemas, strings, UI embed, `PUT` resources, HTTP clients,
   importer and defaults selection, the test harness, CI fetching and caching
   three UIs, the image embedding them.
4. **The definitions, read and not run**: the YAML loaded (from the fixture's
   folder or the source of decision 7) for what the read endpoints show: the
   definition's settings as the indexer's fields, its capabilities and
   categories, its privacy and protocol. `indexer/schema` lists the whole
   catalogue, as the original does.
5. **Importer** (`unarr_import::prowlarr`): `prowlarr.db` at migration 44
   (state the accepted range), every table of the map, `config.xml`, and the
   definitions folder when the backup has one. Every table it skips is
   logged.
6. **Read endpoints** under `/api/v1`: `indexer`, `indexer/{id}`,
   `indexer/schema`, `indexer/categories`, `indexerstatus`, `indexerstats`,
   `indexerproxy`, `applications`, `appprofile`, `history` and its two
   forms, `downloadclient`, `notification`, `tag`, `tag/detail`,
   `customfilter`, every `config/*`, the providers' schemas, `system/*`,
   `health`, `log`, `update`, `localization`, `initialize.json`.
   Authentication, allowed hosts, SignalR and the embedded Prowlarr UI as for
   the others.

Exit: the Prowlarr UI browses indexers, search (the page, not a search),
history, statistics, every settings page and the system pages on 9696, with
Sonarr and Radarr on 8989 and 7878 in the same process; the read goldens
replay; three personalities' idle memory is measured.

Depends on the list: only through the fixture (which indexers and
definitions the importer and the goldens meet).

### 5b. Search and the served protocol, on Newznab and Torznab indexers

1. **Search across indexers**: Prowlarr's `ReleaseSearchService` for the
   indexers of one request (by id, by tag, by protocol, by category), query
   types `search`, `tvsearch`, `movie`, `music`, `book`, the parameters each
   indexer's capabilities allow, the category mapping to the standard tree
   and back, the limits per indexer (queries and grabs), the time-out
   (per indexer since 3.1.0), the indexer status and back-off.
2. **Newznab and Torznab indexers**, generic and preset, on the consumer the
   other personalities use: requests, capabilities, the XML read, the test.
3. **The served side**: `/{id}/api` and `/api/v1/indexer/{id}/newznab`
   answering `t=caps` and each search type in the protocol's XML, as the
   original writes it (attributes, categories, dates, sizes, enclosures,
   errors as Newznab error codes); `/{id}/download` and its API twin, with the
   link protected as the original protects it, the redirect setting, the
   grab limits, the `Retry-After` of an indexer over its limits.
4. **Prowlarr's own search**: `GET` and `POST search`, `search/bulk`, a grab
   to one of the four download clients from Prowlarr's UI.
5. **History and statistics** of queries, RSS and grabs, as the original
   writes them, with the source read from the user agent (section 21.13) and
   the host.
6. **Health and commands** of the milestone: indexer status and long-term
   status, the download client check, `CheckHealth`, `CleanUpHistory`,
   `Housekeeping` for what is stored so far.
7. **Indexer writes** for Newznab and Torznab: add, update, delete, test,
   test all, bulk.

Exit: on the fixture with the mock indexers, Unarr's Sonarr and Radarr, in
the same process, search and grab through Unarr's Prowlarr over HTTP, with
the indexer URLs the import kept; the requests the real Sonarr and Radarr
make to Prowlarr (RSS, the searches of each kind, the test, the grab)
replay against Unarr with the original Prowlarr's answers; the served XML,
the history and the statistics equal the oracle.

Depends on the list: which Newznab and Torznab indexers, and their presets.

### 5c. The definitions engine

1. **The source of the definitions** as decision 7 says, with the daily
   update task and the health checks about definitions
   (`IndexerNoDefinitionCheck`, `OutdatedDefinitionCheck`).
2. **The engine**: requests (paths, inputs, templates, the keywords'
   filters, the categories), the answer read as HTML, JSON or XML, rows and
   fields, the filters, the login methods with cookies kept in
   `IndexerStatus` and the relogin, the download (selectors, infohash,
   magnet, a request before), errors as the original words them. How much
   of it is decision 1.
3. **The native indexers of the list** (Knaben among the known ones).
4. **Indexer proxies**: FlareSolverr if decision 1 and the maintainer's
   answer need it; HTTP and SOCKS per tag otherwise in 5d.
5. **Vectors**: each definition of the list, against the mock trackers, for
   search, RSS, login and download, recorded from the original at the pin
   (decision 4); the engine's own unit tests ported from
   `NzbDrone.Core.Test/IndexerTests` where the original has them.
6. **Issue #31** settled with the original at the pin, under the trace log
   the issue asks for.

Exit: every Cardigann and native indexer of the maintainer's list searches,
reads its RSS, logs in when it has to and downloads against the mock
trackers, with the results, the served XML and the history equal to the
oracle; the definitions update runs as decision 7 says; the earlier goldens
are untouched.

Depends on the list: almost entirely. The engine's features, the native
classes, FlareSolverr and the mock trackers' pages are the list's.

### 5d. Applications and the rest

1. **Applications**: Sonarr, Radarr and Lidarr (and any other the
   maintainer syncs) as providers, with their schemas, tests and statuses;
   the sync levels; the push of each indexer to each application through its
   API, the mapping table, the removal; `ApplicationIndexerSync` every six
   hours and on change; app profiles. Recorded from the original Prowlarr
   syncing into the original Sonarr and Radarr (decision 5); the other way
   round from `scripts/prowlarr-replay.py`, which already replays it.
2. **The remaining writes**: indexers of every kind, indexer proxies, app
   profiles, applications, download clients, notifications, tags, custom
   filters, every `config/*`, with the originals' validation.
3. **Notifications**: grab, health, health restored and application update to
   Discord and the webhook, the two the maintainer uses elsewhere (to
   confirm for Prowlarr); the other kinds keep their settings.
4. **Indexer proxies** HTTP and SOCKS by tag, if not done in 5c.
5. **Backups, log files, housekeeping** for Prowlarr.
6. **The audit** of `docs/audit/` on Prowlarr: settings applied, routes
   declared, UI calls, events and commands; `make http-audit` against the
   original. High and medium findings closed before closing.
7. **Measurements**: three personalities idle and at work (a sync, a search
   fanned out to every indexer), `docs/originals-comparison.md` with
   Prowlarr's table.
8. **The homelab run**: Unarr replaces Prowlarr next to Sonarr and Radarr in
   one container; `docs/homelab-compose.md` gains the `prowlarr` alias and
   its checklist.

Exit: the UI adds an indexer and saves every settings page; a sync into the
real Sonarr, Radarr and Lidarr equals the original's, and into Unarr's own;
the audit's high and medium findings are closed; on the homelab Unarr
replaces Prowlarr, and Sonarr, Radarr and the original Lidarr search and
grab through it unchanged.

Depends on the list: which applications at which level, which proxies,
download clients and notifications.

## Decisions to be taken

Each is **to be decided by the maintainer**. The recommendation is this
document's, not a decision.

### 1. Which indexers

- **A. The list's definitions, and only the engine features they use**, plus
  generic Newznab and Torznab. The others are imported, shown and kept, and
  answer a search with an error that names the missing feature. Cost: the
  smallest engine (14 filters, HTML and JSON, one login method on today's
  known list); a definition that starts to use a new feature upstream stops
  working until the engine follows; adding an indexer from the UI is a
  gamble.
- **B. The whole Cardigann engine; native indexers only as the list needs
  them.** Every filter, every answer type, every login method; a captcha
  shown to the UI as the original shows it. Cost: some 1 to 3 thousand lines
  more than A (the 7 filters left are small; the logins and XML are the
  bulk), and features no definition of the list exercises, tested on
  hand-made definitions and on others' recorded pages.
- **C. B and every native indexer** (some 50 sites). Cost: about 30
  thousand lines of C# to port, sites nobody here can test against, and
  credentials for private trackers the project will never hold. Doubles the
  phase.

Recommendation: **B**. The engine's size is driven by the format, not by the
number of definitions; the definitions change daily upstream, and A breaks
as soon as one of the list's starts using a feature the others use. Natives
stay as the list needs.

### 2. In-process or over HTTP

- **A. Over HTTP, as the original**: Unarr's Prowlarr syncs and serves its
  own Sonarr and Radarr through their APIs and its `/{id}/api`, through the
  network alias, as it serves the original Lidarr. Cost: a loopback hop per
  query; nothing else, and what is tested is what the originals do.
- **B. A shortcut inside the process** for Unarr's own personalities. Cost:
  a second path to keep equal to the first, which no original can be the
  oracle of.

Recommendation: **A**, as #12 already says ("drop-in first").

### 3. Credentials in `prowlarr.db`

Where they hide: `Indexers.Settings` (API keys, user names, passwords,
cookies, passkeys, 2FA codes, RSS keys, and any field a definition declares:
names vary by definition); `IndexerStatus.Cookies`; `Applications.Settings`
(each application's API key and URL, Prowlarr's own URL);
`DownloadClients`, `Notifications`, `IndexerProxies` settings; `Config`
(`DownloadProtectionKey`); `History.Data` (grab URLs with keys or passkeys in
the query, hosts); `Users`; `config.xml`; the logs.

- **A. A list of the fields known to be secret**, extended per definition.
  Cost: a definition with a field of a new name leaks it.
- **B. An allowlist**: every settings field is replaced unless it is known to
  be harmless (base URL left as the definition's public link, categories,
  booleans, numbers); URLs in history and status rebuilt without query; the
  anonymiser refuses to write if an original value survives, as it does
  today. Cost: some fields the goldens would like to keep are replaced and
  have to be allowed one by one.

Recommendation: **B**, with the refusal kept. The definitions are many and
change daily; an allowlist fails closed.

### 4. Trackers are never contacted by tests

The oracle is the real Prowlarr pointed at mock trackers; the same mocks
serve Unarr. How to point it:

- **A. Custom definitions**: the list's definitions copied under
  `Definitions/Custom` with their `links` rewritten to the mock. Cost: the
  definitions under test differ from upstream by their links, which the
  original reads and checks.
- **B. An HTTP proxy that is the mock**: the original's indexer proxy (or
  its global proxy) set to the mock, which answers for the real host names;
  for HTTPS the mock terminates TLS with the test CA of
  `tests/fixtures/tls`, trusted by the oracle. Cost: TLS interception in the
  harness, and the original's own handling of proxies under test as well.
- **C. A or B, and pages captured from the public trackers** on the NAS by a
  capture script like `scripts/downloadclient-capture.py`, the pages
  cleansed and checked, the private and semi-private ones (Il Corsaro Blu)
  hand-made from the definition's selectors.

Recommendation: **B with C's captures for public trackers**. The definitions
stay upstream's byte for byte, which is what decision 7 relies on.

### 5. The clients of this personality

- **A. The real Sonarr and Radarr** (already pinned, with their fixture
  scripts) synced by the real Prowlarr and searching through it, the
  exchange recorded on both sides; replayed against Unarr's Prowlarr with
  Unarr's Sonarr and Radarr in the same process.
- **B. A also with the real Lidarr**, which has no fixture script yet: one
  written for this (a pin, a tarball, no library). Cost: a fourth original
  in the tooling before phase 6 needs it.
- **C. Lidarr replayed only**: its requests read from Prowlarr's
  `LidarrV1Proxy` and the maintainer's logs, as `scripts/prowlarr-replay.py`
  was first written for Sonarr.

Recommendation: **A and C** now, B when phase 6 brings Lidarr's fixture.

### 6. Following upstream (issue #9)

- **A. Definitions follow the pin**: a copy of the definitions at the date of
  the pinned release in the image, changed only by `make bump-prowlarr`.
  Cost: fixes upstream (as #31 may need) wait for a port; the installation
  differs from the original's, which updates daily.
- **B. Their own schedule**: the definitions as a second upstream of the
  personality, with their own cursor in `upstream/` and a weekly triage that
  runs the list's definitions against the mocks. Cost: a second workflow;
  the definitions the image ships move without a release of Prowlarr.
- **C. As the original at run time** (decision 7, A or C), and B in the
  repository to know before the users which change breaks the engine.

Recommendation: **C**. The users get what the original gives them; the
repository's copy and its triage are what tests and warns.

### 7. Where the definitions come from

The same choice as the metadata servers (section 7), under the user agent
rule as it stands (the original's, section 21.13 and section 7's hold).

- **A. The Servarr server**, `indexers.prowlarr.com`, as the original: on
  start and daily, the list, the files, `package.zip`, the disk as fallback,
  `Definitions/Custom` read. Cost: a run-time dependency on a server run for
  the official clients, the same risk as Skyhook; the version served is
  `12` with v11 as fallback, which the engine has to match.
- **B. A pinned copy of `Prowlarr/Indexers` in the image**, nothing fetched.
  Cost: definitions age between releases of Unarr; a tracker that changes
  its pages breaks until the next image.
- **C. Both**: the copy in the image as the first content of
  `Definitions/`, the server as the original uses it, the disk as fallback,
  the maintainer's imported folder kept.

Recommendation: **C**. It is the original's behaviour with a floor under it.

### 8. Issue #31, if the cause is Prowlarr's code

- **A. As the original**: the releases are dropped as they are, and the
  maintainer's tags keep LimeTorrents out of Radarr as today.
- **B. Fixed in Unarr**, a deliberate difference recorded in
  `docs/DESIGN.md` as section 21.5 is.

Recommendation: **A**, reported upstream; B only if the maintainer wants it.
If the pin of decision 9 already fixes it, there is nothing to decide.

### 9. The pin

- **A. 3.1.0.5799**, the latest stable (23 November 2026), with the per-indexer
  time-out and the multiple categories of Cardigann definitions.
- **B. 3.0.2.5780**, what the NAS runs.

Both are at migration 44. Recommendation: **A**, and the NAS upgraded to it
before the backup is taken, so that the fixture, the oracle and the
installation agree.

### 10. The branch flavor

`CLAUDE.md` knows `sonarr`, `radarr`, `lidarr` and `core`. Proposed: add
`prowlarr`, for the branches of this phase and the fixes after it
(`prowlarr/phase-5a-readonly`, `prowlarr/phase-5b-served-protocol`,
`prowlarr/phase-5c-definitions-engine`,
`prowlarr/phase-5d-applications`). Not changed here.

## Asked of the maintainer

- The exact list of the seventeen indexers, with their kind (preset,
  generic Newznab or Torznab, definition, native), and which need a login,
  cookies, a captcha or FlareSolverr. Mularr and Usenet Crawler in
  particular.
- A backup of Prowlarr, with its `Definitions` folder, to anonymise as the
  fixture; taken after the upgrade of decision 9 if A is chosen.
- Whether FlareSolverr or another proxy is in use, and on which tags.
- Which applications are synced, at which level, with which app profiles and
  tags (LimeTorrents is kept out of Radarr by tag).
- Whether Prowlarr has download clients and notifications of its own, and
  which.
- Decisions 1 to 10.

## Out of scope

Lidarr as a personality (phase 6); Bazarr; Readarr, Whisparr, Mylar and
LazyLibrarian beyond syncing to them if the maintainer does; native
indexers and download clients outside the list; notification kinds beyond
Discord and the webhook; HTTPS serving; the switch of the user agents to
Unarr's own (section 7, on hold); doing in-process what the originals do
over HTTP.

## Sizing

Earlier phases: phase 2 came to 32 thousand lines and 219 goldens; phase 4,
revised after 4b, to about 40 thousand lines, and Radarr has some 1,000
golden requests. Prowlarr's personality has no media family to twin: no
parser, no decision engine, no import, no metadata. Its weight is the
indexer layer and the served protocol.

| Milestone | Lines of Rust | Goldens |
|-----------|---------------|---------|
| 5a read-only, plumbing, importer, definitions read | 5 to 6 thousand | about 180 |
| 5b search, served protocol, Newznab and Torznab | 5 to 7 thousand | about 120, and the served XML |
| 5c engine, natives of the list, definitions source | 6 to 9 thousand | about 60, and one exchange per definition per kind (search, RSS, login, download) |
| 5d applications, writes, notifications, audit | 6 to 8 thousand | about 200 |
| **Phase 5** | **22 to 30 thousand** | **about 550** |

So near phase 2, below phase 4, as #12 guessed. What moves it: decision 1
(A takes 1 to 3 thousand lines off 5c, C adds about 20 thousand); the list
(each native indexer a few hundred lines, FlareSolverr about a thousand, each
application beyond the three about a thousand).

## Verification strategy

As every phase: record from the original before writing a shape; port the
original's tests as data; mocks, never the maintainer's credentials; no
Docker in the cloud session. Added for Prowlarr:

- **Mock trackers.** `unarr-mock` and `scripts/mock-servarr.py` gain the
  trackers of the list (HTML, JSON and XML pages, a login form, cookies, a
  `.torrent` and a magnet), and the applications' indexer API for the sync.
  How the oracle reaches them is decision 4.
- **The real Prowlarr as the oracle**, at the pin, with the definitions of
  the fixture and the server out of reach (decision 7 decides what the
  replay's Unarr reads).
- **Recordings** on both sides of Prowlarr: the applications' requests to it
  (`/{id}/api`, `/{id}/download`, the sync's calls answered by Sonarr and
  Radarr) and its requests to the trackers. Captures from the NAS (decision
  4, C) for the public trackers only, cleansed by the anonymiser's rules and
  refused if a key, a passkey or a cookie survives.
- **Credentials never in the tree**, in fixtures, recordings, logs read for
  facts or the branch's history; checked before every merge, as for Radarr.
- **The audit method per milestone** for what it adds, as phase 4 learnt,
  rather than once at the end.

## Conventions

`make ui && make check` green before every push (three UIs from 5a); `unarr`
in identifiers and Unarr in prose; commits with an imperative subject and a
body that says why; one branch per milestone, named as `CLAUDE.md` asks
(decision 10); `docs/DESIGN.md` kept current, a decisions section per
milestone, the open questions last; the status table appended here;
`docs/originals-comparison.md` with Prowlarr's table from 5a.
