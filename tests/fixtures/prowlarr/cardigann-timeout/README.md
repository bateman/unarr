# A page that keeps the parser busy (issue #12, milestone 5e)

Hand-made, like every tracker page of the fixtures: no real site's page is
kept here. `unarr-timeout.yml` logs in with a form as Il Corsaro Blu's
definition does (the form inside a table, a red `span` on the login page
that the error selector would match, the logout link as the test), then
searches a page that `prowlarr_cardigann_timeout.rs` makes of some
thousands of rows: its rows selector, a chain of `~` combinators, costs
the CSS engine minutes on it. The test asks that a test and a search of
the indexer end within its query timeout with the original's timeout
error, as the original's do whatever a site serves.

| File | Served for |
|------|------------|
| `unarr-timeout.yml` | the definition (`Definitions/` of the test) |
| `unarr-select.yml` | the same login, then a search page whose form has a category `<select>` of thousands of options, as the test makes it: html5ever's RcDom walked the whole select on each `</option>` (`selectedcontent`), the walk the NAS's spinning thread was found in (issue #12), quadratic in the options; the search finds its rows in time |
| `login.html` | the login page, and any page asked without the session cookie |
| `index.html` | the page the login redirects to, logged in |
