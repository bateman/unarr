# The engine suite (milestone 5c)

What the Cardigann engine does that no definition of the maintainer's list
asks for, on five hand-made definitions (`definitions/`, read from the
`Definitions/Custom` folder, where the original reads a user's own) and
their pages on `engine.test` (`../trackers/routes.json`):

| Definition | Features |
|------------|----------|
| `unarr-engine-xml` | XML answers, preprocessing filters, the `get` login, a `before` request whose answer the download selector reads, a link tested before the download, `htmldecode`, `urldecode`, `base64decode`, `fuzzytime`, `urlencode`, `base64encode`, `hexdump`, `strdump` |
| `unarr-engine-post` | the `post` login with a 2FA field, an error with a message selector, a POST search, paths by category, `$raw` inputs, custom headers, rows merged (`after`), date headers, `case`, `remove`, `validate`, `htmlencode`, `validfilename`, `split` from the end, `trim` with a set, `timeparse` |
| `unarr-engine-json` | the `cookie` login, JSON rows with `:has` and `:not`, an `attribute` and `multiple`, `count`, `..` selectors, arrays, Newtonsoft's dates, `noResultsMessage`, `jsonjoinarray`, an info hash download |
| `unarr-engine-form` | the `form` login by selectors, a submit path, selector and get-selector inputs, `reltime` |
| `unarr-engine-captcha` | a form login with a captcha: shown to the UI (`indexer/action/checkCaptcha`), refused in an automatic login |

`setup.sql` adds an indexer for each (ids 101 to 105, made-up credentials)
after `../golden/setup.sql`; `setup.sh` applies it and copies the
definitions when the original records:

    GOLDEN_SETUP=tests/fixtures/prowlarr/engine/setup.sh \
    GOLDEN_REQUESTS=tests/fixtures/prowlarr/engine/golden/requests.txt \
    GOLDEN_OUT=tests/fixtures/prowlarr/engine/golden \
    SCHEMAS_OUT=/tmp/schemas scripts/prowlarr-fixture.sh golden

`tests/contract_prowlarr.rs` replays it after the main list, on a copy of
its own.
