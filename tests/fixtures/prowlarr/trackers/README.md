# Mock trackers (milestones 5c and 5d)

The sites Prowlarr's Cardigann definitions and Knaben reach, as the mocks
play them: `routes.json` is read by both `scripts/mock-servarr.py` (the
recording, the original's proxy over TLS with the mock's certificate, which
names every host of the table) and `unarr-mock` (the replay, `/<host>/<path>`).
No tracker is contacted; every page is hand-made from the selectors of its
definition at the pin (`upstream/prowlarr-definitions.pin`).

| Hosts | What they play |
|-------|----------------|
| `www.limetorrents.fun`, `www.torrentdownload.info`, `apibay.org`, `kkickass.com`, `uindex.org`, `eztvx.to`, `ilcorsaroblu.org` | the seven definitions of the maintainer's list, at the links their stored settings keep |
| `api.knaben.org` | Knaben's JSON API |
| `itorrents.net` | the torrent files some of them link to (synthesised, as the mocks' other torrents) |
| `flaresolverr.invalid` | the FlareSolverr proxy of the fixture (`Byparr`), answering `solution.json` |
| `engine.test` | the pages of the hand-made definitions of `../engine` |
| the native classes' sites (5d) | in `natives/`, one `<family>.routes.json` each, which `include` adds to this table; see `../natives/README.md` |

Matching, first route wins: `host`, `method` (`GET` by default), `path` (`*`
matches any run of characters), the subsets `query`, `form` (a
url-encoded body), `cookies` and `headers` must hold, and `bodyContains`
must be in the body. An answer is a `file` (with its
`contentType`), a synthesised `torrent`, or a `status` with a `location`;
`setCookies` adds `Set-Cookie` headers. A host of `protected` answers
Cloudflare's challenge (403, `Server: cloudflare`, `challenge.html`) unless
the request carries the `solver`'s cookie and user agent, which the mock
FlareSolverr hands out.

Il Corsaro Blu's login takes the fixture's placeholder credentials
(`redacted`/`redacted`, what the anonymiser left), and the engine suite's
`fixture`/`fixture`: no real account is used or recorded.
