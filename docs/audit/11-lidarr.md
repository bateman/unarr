# Audit 11 — Lidarr: routes, UI calls, settings, commands, events and the server outside the bodies

December 2026, in the second half of milestone 6d. Lidarr tree: tag
`v3.1.6.5079` (`upstream/lidarr.pin`), checked out outside the repository
and read, never compiled. Unarr: the branch `lidarr/phase-6d-homelab`.

The method of audits 8 and 10, applied to Lidarr, by machine where it could be:

| Part | How | Examined | Gaps |
|------|-----|----------|------|
| Routes the original declares | `scripts/route-audit.py --app lidarr` (now covers Lidarr, and counts `by_id(…)` routes as the GETs they are) | 256 (method, path) rows | 38 before: 6 medium (the UI's), 32 low; 30 low left, the id-less forms and the bulk routes (below) |
| Requests the web UI makes | the API paths of `frontend/src`, those the goldens do not read asked of both servers (`ui-*` probes of `scripts/http-audit.py --app lidarr`) | 32 GET paths, and the writes the goldens of 6a to 6d record | the four of the route audit, closed |
| Settings stored but not applied | each key of `config/host`, `config/ui`, `config/mediamanagement`, `config/naming`, `config/metadataprovider`, `config/downloadclient`, `config/indexer` against its readers | 60 settings | 3 medium (one is the held releases), closed; 4 low |
| Commands the original has | its 39 `*Command` classes against `CommandBody` | 39 commands | 3 medium, closed; 3 low |
| Event handlers | its `IHandle<T>` and `IHandleAsync<T>` about music, each against what Unarr does at that point | 37 events handled | 6 medium, closed; 7 low |
| The server outside the API bodies | `make http-audit AUDIT_APP=lidarr`, both running on one fixture, through the mock | 208 requests | 6 before, all low; 2 after, low (below) |

No finding is high.

## What was found, and what was done

Routes and UI calls (medium: an action of the UI that failed):

1. **`GET /parse`** (Settings > Parse, the interactive search's parse
   button) was not served. Added (`routes/lidarr/parse.rs`), recorded and
   replayed in `golden-clients`: a title that names an artist and album,
   one that names nothing known, a discography, one that does not parse,
   an empty one (204).
2. **`POST /history/failed/{id}`** (History > Mark as failed) was not
   served. Added on the failed-download path, which now takes a history
   row as well as a tracked download (`FailedDownloadService.MarkAsFailed
   (historyId)`): the grab's albums, no download history row, a missing
   row a 404. Recorded and replayed.
3. **`GET /delayprofile/schema`** (the "Add" form of the delay profiles)
   was not served. Added.
4. **The track file editor** (`PUT /trackfile/editor`, `PUT
   /trackfile/{id}`) was not served: Artist > Manage Tracks > Select
   Quality failed. Added, as the original answers: the editor echoes the
   quality posted, fails the whole request (500) when one id is missing,
   and never takes the scene name (Lidarr's `SceneChecker` needs a release
   group `ParseMusicTitle` never sets); `PUT /trackfile/{id}` answers the
   file as `GET` shows it. Recorded and replayed.

Commands (medium: a button of the UI or a scheduled task that failed):

5. **`RenameArtist`** (Artist index > Select > Organize) was refused.
   Added: every file of each artist, with the original's messages.
6. **`ResetQualityDefinitions`** was refused for Lidarr. Added, from the
   audio qualities' defaults the blank start records.
7. **`ApplicationUpdateCheck`** was refused, so System > Tasks failed and
   the six-hourly task never recorded a run. Accepted, as for the others:
   nothing to install.

Settings (medium: a setting with no effect):

8. **`FileDate = albumReleaseDate`** was read as none. A track file now
   takes its album's release date (not before 1970) when it is imported,
   renamed, and when its artist is scanned (`UpdateTrackFileService`).
9. **`RemoveFailedDownloads`** was applied from the queue only. An
   automatic failure now removes the item from its client when the client
   says so (`DownloadEventHub`); an item the queue already removed is not
   removed twice.

Events (medium: a silent gap):

10. **Notifications**: `OnDownloadFailure`, `OnArtistAdd`,
    `OnArtistDelete` and `OnAlbumDelete` were never sent, although Discord
    and the webhook offer them. Sent now, in Lidarr's words and payloads;
    Plex updates on an add and on a delete that took the files. A failure
    marked from the history has no tracked download: the original's
    handler fails on it and sends nothing, and so does Unarr (the
    connection records a failure).
11. **The album add's "Start search for new album"** did nothing: the flag
    was stored and never read. **Albums a refresh finds**, monitored and
    already out, were never searched. Both now are, when the artist is
    scanned (`AlbumAddedService.SearchForRecentlyAdded`).
12. **A new metadata profile** on an artist did not refresh it, so the
    albums the new profile allows waited for the next refresh. A
    `RefreshArtist` is now queued (`ArtistEditedService`).
13. **Another monitored release** of an album (or any release allowed
    where it was not) left the old release's files linked. The album's
    tracks are now unlinked and the artist's folder rescanned to match
    them again (`AlbumEditedService`).

The server outside the bodies (low):

17. **`config/host` and `config/naming`**, asked with `Accept: text/json`
    or `text/*`, answered 406 where the original writes `text/json`: their
    actions have no `[Produces]`, as Sonarr's (issue #62). Marked as
    Sonarr's are, with the naming examples and the two `PUT`s.

Found by the replays of this milestone, not by the static reading:

14. **A manual import whose `downloadId` is no longer tracked** imported
    the files where the original's command fails with a
    `NullReferenceException` before importing anything
    (`ManualImportService.Execute` dereferences the tracked download it
    did not find). Unarr fails the same way now. Unpackerr's import hook
    does not meet it in its own order: it imports with the `downloadId`
    while the download is still tracked, and clears the queue only once
    the command completed (`golden-clients` records that order; the import
    takes the item away, and the hook finds none to delete). The path is
    reachable when the hook fires again for a download whose earlier run
    already imported it and cleared the queue: that import fails on both.
15. **A download marked failed from the queue** recorded an empty indexer
    in its `downloadFailed` row: the tracked release has none of its own.
    The grab's indexer is used, as in the original.
16. **Held releases were not listed in the queue** (medium: `MinimumAge`
    and the delay profiles had no visible effect, and `POST
    /queue/grab/{id}` and `/queue/grab/bulk` were not served). A release a
    delay profile holds is now listed as the original lists it, one item
    per album, the best kept for each, with when it will be grabbed (its
    publication plus the delay or the minimum age, at the next RSS sync at
    the earliest), counted in `queue/status`, grabbed from the queue, and
    removed from it with or without a blocklist entry. Recorded in
    `golden-pending` (`make golden-lidarr-pending`) and replayed.

## Open, and why

- **`GET /system/routes`** (Settings > Development, not in the menu)
  answers 404: the routes listing of Prowlarr's is not wired for Lidarr.
  Low.
- **`GET /search?term=`** with an empty term: both servers asked the
  metadata server, and the mock has no answer for an empty search; the
  original then fails on a null (500), Unarr reports the server's error
  (503). The UI never sends an empty term. Low.
- **The id-less forms**: the `DELETE`s of every resource, `PUT` and
  `DELETE /notification/bulk` and `/metadata/bulk`, `POST
  /metadata/action/{name}`, `GET /system/routes` and its `duplicate`: the
  same routes audits 8 and 10 left open. Low.
- **`CreateEmptyArtistFolders`** is not applied; **`DeleteEmptyFolders`**
  does not run when a scan drops missing files; **`TrackFileRetagged`**
  writes no history row; the covers of a deleted artist stay on disk; an
  album deleted without its files drops its files' rows instead of keeping
  them as unmapped; a deleted root folder keeps its files' rows. Low.
- **An artist deleted** sends `OnArtistDelete`, but not the
  `OnAlbumDelete` of each of its albums the original's cascade also
  raises; an album the metadata server dropped is deleted without
  `OnAlbumDelete`. Low.
- **`BulkRefreshArtist`**, raised only by import lists and by scans that
  add artists (both left out), and **`ApplicationUpdate`** (a container
  does not update itself). Low.

## How it was run

The static parts read the original's source at the pin. The HTTP part:

```sh
make lidarr &                                     # the original on 8686
mkdir -p copy && cp tests/fixtures/lidarr/{lidarr.db,config.xml} copy/
sed -i 's|<Port>8686</Port>|<Port>8687</Port>|' copy/config.xml
python3 -I scripts/confine-to-mock.py --app lidarr copy/lidarr.db
UNARR_PERSONALITIES=lidarr unarrd --data data --import-from copy &
make http-audit AUDIT_APP=lidarr ORIGINAL_URL=http://127.0.0.1:8686 \
    LIDARR_URL=http://127.0.0.1:8687
```
