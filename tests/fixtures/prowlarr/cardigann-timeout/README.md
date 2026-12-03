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
| `unarr-xbtit.yml` | an xbtit tracker as Il Corsaro Blu's definition reads it (its rows, fields and filters), searched on a torrents page of thousands of rows and some MB that `prowlarr_cardigann_large_page.rs` makes, a `<select>` left open above them and an `<option>` in each row: the shape that kept the NAS's core busy (issue #12) |
| `login.html` | the login page, and any page asked without the session cookie |
| `index.html` | the page the login redirects to, logged in |
