# Audit 9 — the exception type of a log record

A record of `GET /api/v3/log` in the originals carries `exceptionType`, the
full name of the .NET type of the logged exception, next to `exception`
(`LogResource`). Since issue #33 Unarr writes it for the errors of the
download clients, whose original type is known; this report says where
the type comes from, and lists what writes `exception` without it.

Read at the pinned tags, Sonarr `v4.0.20.3014` and Radarr `v7.0.3.10918`,
`src/NzbDrone.Core/Download/Clients/` and
`src/NzbDrone.Common/Http/Dispatchers/ManagedHttpDispatcher.cs`, and
checked against the `log-warnings` goldens of both personalities
(`tests/fixtures/<app>/golden-events/log-warnings.json`).

## What the originals' runtime throws

`ManagedHttpDispatcher` turns a timeout (`OperationCanceledException`)
and a body it could not read into a `WebException`. Any other failure to
send (a name that does not resolve, a connection refused) is the
runtime's own `System.Net.Http.HttpRequestException`, which reaches each
client's proxy as is. Whether the proxy wraps it decides the type the
log shows:

| Client | Personality | The proxy catches | An unreachable host is logged as |
|--------|-------------|-------------------|----------------------------------|
| qBittorrent (`QBittorrentProxyV2`, `IsApiSupported` and `AuthenticateClient`) | both | `WebException` only (Sonarr l. 61 and 474, Radarr l. 60 and 473) | `System.Net.Http.HttpRequestException`, the runtime's message (`Name or service not known (host:port)`) |
| NZBGet (`NzbgetProxy.ProcessRequest`) | Sonarr | `HttpRequestException` (l. 250) | `DownloadClientUnavailableException`, `Unable to connect to NzbGet. …` |
| NZBGet (`NzbgetProxy.ProcessRequest`) | Radarr | `WebException` only (l. 249) | `System.Net.Http.HttpRequestException`, the runtime's message |
| Transmission (`TransmissionProxy.ProcessRequest`) | both | `HttpException`, `WebException` (l. 365) | `System.Net.Http.HttpRequestException`, the runtime's message |
| SABnzbd (`SabnzbdProxy.ProcessRequest`) | both | `HttpException`, `HttpRequestException` (l. 203), `WebException` | `DownloadClientUnavailableException`, `Unable to connect to SABnzbd, …` |

qBittorrent's `ProcessRequest` catches every exception and wraps it in a
`DownloadClientException` ("Failed to connect to qBittorrent, please
check your settings."), so only its first two requests, the API version
and the login, let the runtime's exception out.

## Unarr's mapping

`ClientError` keeps the originals' family and `ClientError::exception_type`
names the type (`crates/unarr-core/src/downloadclients/mod.rs`):

| `ClientError` | `exceptionType` |
|---------------|-----------------|
| `Authentication` | `NzbDrone.Core.Download.Clients.DownloadClientAuthenticationException` |
| `Unavailable` | `NzbDrone.Core.Download.Clients.DownloadClientUnavailableException` |
| `Rejected` | `NzbDrone.Core.Download.Clients.DownloadClientRejectedReleaseException` |
| `NotSupported` | `System.NotSupportedException` |
| `Other`, `Http` | `NzbDrone.Core.Download.Clients.DownloadClientException` |
| `HttpRequest` | `System.Net.Http.HttpRequestException` |

`HttpRequest` is the runtime's exception that the proxies of the table
above let out; `http_request_error` makes it of any failure to send but a
timeout, which stays the family the proxy wraps it in. A grab that fails
with `ReleaseDownload` is logged as `NzbDrone.Core.Exceptions.ReleaseDownloadException`.

A log event gives the type in its `exception_type` field, next to its
`error`; the recent lines keep it (`crates/unarr-api/src/logbuf.rs`) and
`GET /api/v3/log` writes it as `exceptionType`, only with an `exception`.

The contract tests compare the records with an exception of the
`log-warnings` goldens by their shape, per personality
(`log_exception_differences` in `crates/unarr-api/tests/common/mod.rs`):
each has `exceptionType`, and each client's failure to give its queue is
logged at the original's level with the original's keys and type. The
messages are Unarr's own (`unable to retrieve queue and history items
client=…` against `Unable to retrieve queue and history items from …: …`),
and `exception` holds the error's message, not the .NET `ToString()` with
its type and stack.

## Where the type differs from the original's

The type Unarr writes is its family's, where the original writes another:

- **Sonarr's NZBGet, a timeout or a body it could not read**: the proxy
  catches `HttpRequestException` only, so the original lets the
  dispatcher's `System.Net.WebException` out ("Http request timed out",
  "Failed to read complete http response"). Unarr writes
  `DownloadClientUnavailableException`.
- **Transmission, an answer that is not `success`**: the original throws
  `NzbDrone.Core.Download.Clients.Transmission.TransmissionException`
  (l. 352 and 356), a `DownloadClientException`. Unarr writes
  `DownloadClientException`.
- **An answer that is not the JSON expected** (qBittorrent, NZBGet,
  Transmission, SABnzbd): the original lets the deserializer's exception
  out (`Newtonsoft.Json.JsonReaderException` and its kin). Unarr writes
  `DownloadClientException`.
- **The health checks that read the clients' status**
  (`DownloadClientSortingCheck`, `DownloadClientRemovesCompletedDownloadsCheck`):
  the original logs the escaped `HttpRequestException` as an error,
  "Unknown error occurred in … HealthCheck". Unarr logs it at debug, as
  any other client error there; the error itself was set aside in
  issue #9.

## What writes `exception` without `exceptionType`

Every other log event with an `error` field: 164 of them in
`crates/*/src`, against 29 that give a type. Their error is Unarr's own
(`anyhow::Error`, `std::io::Error`, a database or a parse error), with no
one original type behind it:

- the commands and their executor (`commands/executor.rs`,
  `commands/executor/movie_library.rs`, `store/commands.rs`);
- the imports, renames, extras, deletions and media info of both
  personalities (`mediafiles/*`, `movies/import/*`, `movies/library.rs`);
- the processing of tracked and failed downloads past the client, and a
  grab whose client is missing or whose release is unavailable or
  blocked, where the original's type depends on which
  (`downloads/*`, `movies/downloads/*`: `GrabError::NoClient`,
  `ReleaseUnavailable`, `Other`);
- indexers, RSS, decisions and scene mappings (`indexers/*`,
  `decision/*`, `tv/scene.rs`);
- metadata, covers, notifications and Plex (`metadata/skyhook.rs`,
  `tv/*`, `notifications/*`, `movies/notifications/*`);
- housekeeping, backups, the database (`housekeeping.rs`,
  `movies/housekeeping.rs`, `backup.rs`, `db.rs`, `customformat.rs`);
- a health check that could not run (`health.rs`);
- the API and the daemon (`unarr-api/src/error.rs`, `routes/*`,
  `state.rs`, `unarrd/src/main.rs`).

To list them: `grep -rn "error = " crates/*/src | grep tracing:: | grep -v exception_type`.
