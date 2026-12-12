# Configuration

Every option of `unarrd`, the daemon in the image. The
[README](../README.md) has the compose examples and the move from the
originals.

## Options and variables

Each option has an environment variable; the option wins.

| Option | Variable | Default | What |
|---|---|---|---|
| `--personalities` | `UNARR_PERSONALITIES` | `sonarr` | The personalities to run, comma separated: `sonarr`, `radarr`, `prowlarr`, `lidarr`. |
| `--data` | `UNARR_CONFIG` | `/config` | Unarr's own files, one folder per personality (`sonarr/`, `radarr/`, `prowlarr/`, `lidarr/`). |
| `--import-from` | `UNARR_IMPORT_FROM` | | The originals' folders to import at first start, repeated or comma separated: each personality takes the one holding its database. Needed at the first start only. Their data is never changed, and they can be mounted read-only. Without it, each personality looks in `<data>/<personality>`, then in `<data>`. |
| `--bind` | `UNARR_BIND` | `BindAddress` of `config.xml` | The address every personality listens on. `*` means every IPv4 address (`0.0.0.0`). The port is always the one of `config.xml`. |
| `--ffprobe` | `UNARR_FFPROBE` | `ffprobe` on the `PATH` | The `ffprobe` binary for media info. The image has none: mount a static build, at `/usr/local/bin/ffprobe` it is on the `PATH`. |
| `--fpcalc` | `UNARR_FPCALC` | `fpcalc` on the `PATH` | The chromaprint `fpcalc` binary for Lidarr's audio fingerprints. The image has none: mount a static build, at `/usr/local/bin/fpcalc` it is on the `PATH` (the [README](../README.md) says where to get one). Without it, Lidarr's health page says so and imports go on without fingerprints. |
| `--search-cache-minutes` | `UNARR_SEARCH_CACHE_MINUTES` | `15` | How long Prowlarr keeps an indexer's answer to a search and answers the same search from it, without asking the indexer. `0` turns it off. RSS fetches and indexer tests are never kept. A release published meanwhile is seen once the answer expires. |

`unarrd healthcheck` is the health check (below); `unarrd --help` prints
the options.

## The originals' settings

Each personality keeps the settings of its `config.xml` (port, URL base,
API key, authentication, log levels), imported from the original or
generated at a blank start. Which file a save in Settings > General
changes:

- **Unarr's own `config.xml`**, the one it wrote in `<data>/<personality>/`
  at the import or at a blank start (`.config.xml.unarr` next to it says
  so): the saved settings are written into it, as the originals write
  theirs. The other elements and their order are kept; the file is
  replaced at once (a temporary file renamed over it) and keeps its owner
  and mode. A hand edit of it takes effect at the next start.
- **An original's `config.xml`**, read in place (the original's folder
  mounted as Unarr's data, or a file Unarr did not write): never written.
  The saved settings are kept in Unarr's database and laid over the file.

At start, the settings are read in this order, each over the one before:
`config.xml`; the settings saved in the database (only with an original's
file: with Unarr's own, any an earlier version kept there are written into
the file once and removed from the database); the environment variables
below.

The originals' environment overrides apply too. Each name is the
application's name, two underscores, then one of those below, in any case:
`SONARR__SERVER__PORT`, `RADARR__AUTH__APIKEY`, `PROWLARR__LOG__LEVEL`.
They win over `config.xml` and the UI, and are never written into the
file. A name not listed here is ignored;
a value that cannot be used is ignored with a warning.

| Section | Names, after `<APP>__` |
|---|---|
| Server | `SERVER__PORT`, `SERVER__URLBASE`, `SERVER__BINDADDRESS`, `SERVER__ALLOWEDHOSTS`, `SERVER__TRUSTEDNETWORKS`, `SERVER__ENABLESSL`, `SERVER__SSLPORT`, `SERVER__SSLCERTPATH`, `SERVER__SSLCERTPASSWORD`, `SERVER__SSLKEYPATH` |
| Authentication | `AUTH__APIKEY`, `AUTH__METHOD`, `AUTH__REQUIRED`, `AUTH__TRUSTCGNATIPADDRESSES`, `AUTH__OIDCAUTHORITY`, `AUTH__OIDCCLIENTID`, `AUTH__OIDCCLIENTSECRET`, `AUTH__OIDCUSERIDENTIFIER`, `AUTH__OIDCSCOPES` |
| Application | `APP__INSTANCENAME`, `APP__THEME`, `APP__LAUNCHBROWSER` |
| Logs | `LOG__LEVEL`, `LOG__CONSOLELEVEL`, `LOG__CONSOLEFORMAT`, `LOG__ANALYTICSENABLED` |
| Updates | `UPDATE__BRANCH` |

HTTPS is not served: with `EnableSsl` on, the start warns to put a reverse
proxy in front. OIDC sign-in (Radarr) is refused.

## Logs

Each personality writes its log files where the original does, under its
name: `<data>/<personality>/logs/sonarr.txt`, with `sonarr.debug.txt` and
`sonarr.trace.txt` at those levels (`radarr`, `prowlarr`, `lidarr` alike). The
System > Logs pages show them.

The level is the Log Level of Settings > General (info by default) and
changes as soon as it is saved. `RUST_LOG` on the container overrides it:
leave it unset unless a level per module is needed, such as
`RUST_LOG=info,unarr=trace`.

The console (what `docker logs` shows) stays at info whatever that level
is, as in the originals, unless `ConsoleLogLevel` in `config.xml` or
`SONARR__LOG__CONSOLELEVEL` names another. `ConsoleLogFormat` `Clef`, or
`SONARR__LOG__CONSOLEFORMAT=Clef`, writes one JSON object a line, for a log
shipper (`RADARR__`, `PROWLARR__`, `LIDARR__` for the others).

## Health check

The image has no shell and no `curl`, so the daemon checks itself:
`unarrd healthcheck` asks `GET /ping` of every personality the running
daemon serves, at the address and URL base it recorded when it started
listening (`<data>/listening`), and exits with 0 when all answer. A
personality that did not start counts as unhealthy.

The image declares it as its `HEALTHCHECK`. In a compose file that sets
its own:

```yaml
healthcheck:
  test: ["CMD", "/usr/local/bin/unarrd", "healthcheck"]
```

The check is a second process: of the daemon's options it needs only the
data directory, which the image sets through `UNARR_CONFIG`. A data
directory given to the daemon as `--data` must be given to the check too.

`GET /ping` needs no key and answers `{"status":"OK"}`, for monitors such
as Uptime Kuma.

## Without the image

The release binaries are static (`unarrd-linux-amd64`,
`unarrd-linux-arm64`, from the first release). The same options apply:

```sh
unarrd --data /var/lib/unarr --import-from /path/to/sonarr/config
unarrd --data /var/lib/unarr --personalities sonarr,radarr \
       --import-from /path/to/sonarr/config,/path/to/radarr/config
```
