# Audit 8 — Radarr: routes, settings, commands and the server outside the bodies

November 2026, at the end of milestone 4d. Radarr tree: tag `v6.4.4.10685`,
checked out under `.cache/src/Radarr` and read, never compiled. Unarr: the
branch `radarr/phase-4d-library`.

The six audits of `README.md` were made against Sonarr. This one applies the
same method to Radarr, where the method could be run by machine:

| Part | How | Examined | Gaps |
|------|-----|----------|------|
| Routes the original declares | `scripts/route-audit.py` | 259 (method, path) rows | 65 before, 31 after, all low |
| Requests the web UI makes | the UI bundle's paths against the router | 79 API paths | 2 before (restart, shutdown), 0 after |
| Settings stored but not applied | each key of `config_writes.rs` against its readers | 15 settings | 1 before (the finished-download interval), 0 after |
| Commands the original has | its `*Command` classes against `CommandBody` | 35 commands | 7 before, 0 after |
| The server outside the API bodies | `make http-audit`, both running on one fixture | 324 requests | 7 before, 3 after, all artefacts of the run |

The UI at several screen densities (audit 5) and the event handlers beyond
the commands (audit 6) were not repeated: Radarr's pages are served by its
own bundle, which the goldens of 4a already exercise, and its handlers were
ported next to Sonarr's in each milestone.

## What was found, and what was done

Every fix below was recorded from the real Radarr first, into
`tests/fixtures/radarr/golden-audit/`, and is replayed by
`the_audit_goldens_match`.

1. **`POST /system/restart` and `POST /system/shutdown` were not routed**
   (the header menu's two actions, and the restart a backup restore asks
   for). Medium: the UI's buttons failed. Fixed, with the originals'
   answers (`{"restarting": true}`, `{"shuttingDown": true}`).
2. **Settings > Metadata could not be saved**: `PUT /metadata/{id}` was
   not routed for Radarr, nor `POST /metadata/test` and `/testall`.
   Medium, the same finding Sonarr's audit numbered 11. Fixed; a name
   another consumer has is the 400 the original's shared rules answer,
   before it reads the provider. The test answered `{}` to anything until
   a later review found the original checks it as it checks a save: a
   name another consumer has, or none, is a 400, and an implementation it
   does not know a 500 (goldens `metadata-test-duplicate`, `-noname`,
   `-unknown`). Fixed.
3. **Six commands the UI posts were refused** (`ClearLog`,
   `DeleteLogFiles`, `DeleteUpdateLogFiles`, `ResetApiKey`,
   `ClearBlocklist`, `ApplicationCheckUpdate`): Radarr's personality took
   none of them, and the host hooks that act on the log and the API key
   were installed for Sonarr only. Medium, Sonarr's finding 10 again.
   Fixed. Radarr spells the update check `ApplicationCheckUpdate` where
   Sonarr has `ApplicationUpdateCheck`; both names are now taken and
   answered as each application spells them.
4. **`RenameMovieFolder`** is a command Radarr's API takes and no service
   of its runs: it is accepted, kept out of the client's updates (its
   class declares the property read-only, which the controller cannot
   force on) and fails with the exception the original raises. Low, but
   the movie editor posts it.
5. **`GET /movie/{id}/folder`** was missing: the folder the naming
   settings would give a movie, which the editor reads before it moves
   one. Low. Fixed.
6. **`POST /importlist/movie`** was missing: the Discover page adds the
   movies its lists named, the same way the library import does. Low (the
   maintainer does not use Discover). Fixed, and the page's own listing
   (`GET /importlist/movie`) came with milestone 4d.
7. **The settings pages' reads by id** (`GET /config/host/{id}` and the
   other six) answered 405. Low: the UI reads them without the id. Fixed.
8. **`CheckForFinishedDownloadInterval` was stored and not applied**: the
   refresh of the download clients ran every minute whatever the setting
   said. Low (the default is a minute). Fixed for both personalities,
   with the originals' floor of one minute.
9. **A filter the query cannot bind answered `application/problem+json`**
   where Radarr answers plain JSON. Low. Fixed, measured against the
   running original: the body of a paged list's filter error is the same,
   the content type is not.
10. **Basic authentication was still served.** Radarr 6.4.4 has none: it
    writes `forms` over `Basic` in `config.xml` at start, says `forms` in
    `config/host` and sends the browser to its login page, where Unarr's
    Radarr challenged for Basic credentials. Medium: an installation
    moved from an older Radarr would have kept a login the original no
    longer offers. Found on 19 November 2026, while the HTTP rows of
    `7-triage.md` were recorded on both originals; fixed (`Basic` is
    taken for Forms, at start and after a save), test
    `tests/http.rs` `radarr_takes_basic_for_forms`.
11. **`NamingConfigCheck` was missing.** Radarr 7.0.3 reports, as an
    error, a Movie Folder Format holding tokens of a file's properties
    (`{Quality Full}`, `{Edition Tags}`, `{MediaInfo …}`, …), and runs the
    check again on a save of the naming (`ModelEvent<NamingConfig>`). The
    settings page refuses such a format, but a database imported from an
    older Radarr can hold one. Found while the list of what is left out
    (`docs/radarr-left-out.md`) read the health
    checks at the pin; ported behind the personality (Sonarr has none),
    with the original's message and its derived wiki link; tests
    `health.rs` `deprecated_movie_folder_tokens_are_an_error`,
    `the_naming_check_is_radarrs_alone` and `contract_radarr.rs`
    `deprecated_movie_folder_tokens_are_reported_until_the_naming_is_saved`.
    Radarr's `SqliteVersionCheck` (SQLite older than 3.9.0, on Linux) is
    not ported: Unarr's SQLite is the one bundled into its binary, so the
    condition cannot occur (`health.rs`, module comment).
12. **Four health checks of a silent failure were missing.** Radarr
    7.0.3 has `ImportListStatusCheck` (enabled lists in back-off after
    failed fetches: a warning naming them, an error when all are),
    `NotificationStatusCheck` (the same for connections with an event on),
    `ApiKeyValidationCheck` (an API key under 20 characters) and
    `AllowedHostsCheck` (every host served, bind addresses left out, while
    authentication is not required for every request). Unarr recorded the
    statuses of lists and connections already but never reported them.
    Ported for both personalities, Sonarr's pin having all four, with
    each original's strings and `CheckOn` events; tests `health.rs`
    `import_lists_in_back_off_are_reported`,
    `notifications_in_back_off_are_reported`,
    `a_short_api_key_is_a_warning`,
    `allowed_hosts_unset_without_authentication_is_a_warning`,
    `the_checks_of_a_silent_failure_are_both_personalities`. Sonarr's
    connection counted as enabled with `OnUpgrade` alone, which the
    original does not; fixed with it.
13. **Simkl's user watchlist was not fetched.** Radarr's import lists
    fetched the IMDb lists alone; a `SimklUserImport` list was saved,
    passed its test untested and was skipped at each sync. The maintainer
    keeps movies on Simkl too (`docs/radarr-left-out.md`). Driven as Radarr 7.0.3 drives
    it: Radarr's own application at Simkl and relay, the movies or anime
    list of the type chosen, the activities read first, the token renewed
    and stored, each movie mapped by TMDB id, IMDb id or title, and added
    with the list's settings; the sign-in's two actions answer for it. The
    shared code is Sonarr's port (`importlists/simkl.rs`); the parser of
    movies is Radarr's (`movies/simkl.rs`). Tests: `movie_commands.rs`
    `a_simkl_watchlist_adds_the_movies_the_library_lacks` and
    `a_simkl_watchlist_that_is_empty_or_fails_adds_nothing`,
    `contract_radarr.rs` `a_simkl_watchlist_is_tested_against_simkl` and
    `simkls_sign_in_goes_through_radarrs_application`, against hand-made
    answers (`tests/fixtures/metadata/api.simkl.com`). What still differs
    from the original is in `docs/DESIGN.md` §18.

## Open, and why

- **The id-less `DELETE` forms** (`DELETE /tag`, `DELETE /movie`, and
  eighteen more). `[RestDeleteById]` is `{id:int?}`, so the original
  routes them and deletes the row numbered zero, which answers 404;
  Unarr answers 405. Low, and the same on Sonarr's side.
- **`GET /movie/import`, `GET /movie/import/{id}`, `GET /movie/lookup/{id}`**:
  actions the original inherits and answers with
  `NotImplementedException`. Harmless, as Sonarr's audit said of its seven.
- **`GET /system/routes` and `/system/routes/duplicate`**: a listing of
  the routes the framework knows, for debugging. Out of scope, as in
  Sonarr's audit.
- **The metadata consumers' create, delete, bulk and action routes**:
  Radarr's consumers are fixed rows the UI only edits, and the metadata
  writers are out of this phase's scope (`docs/phase-4-radarr.md`).
- **A paging or filter parameter that is not a number** (`?page=x`,
  `?tmdbId=x`) is ignored where the original refuses the request with a
  400. Low, true of both personalities and of every paged route; no
  golden records it, and the UI never sends one.
- **The Discover page's other lists** (`includeRecommendations`,
  `includeTrending`, `includePopular`) are answered as if they were off:
  they ask the metadata server for lists Unarr does not fetch.

## How to run the two tools again

    python3 -I scripts/route-audit.py --app radarr --source .cache/src/Radarr/src

    scripts/radarr-fixture.sh shell &
    unarrd --data .cache/unarr-audit --personalities radarr \
        --import-from tests/fixtures/radarr --bind 127.0.0.1   # on 7879
    make http-audit ORIGINAL_URL=http://127.0.0.1:7878 RADARR_URL=http://127.0.0.1:7879

The three rows the HTTP audit still prints are artefacts of running both
on one machine: the fixture script empties `/movies`, so Unarr's scan
removes the file rows the original has not rescanned yet, and the
original's manual import fails on the folder that is gone.
