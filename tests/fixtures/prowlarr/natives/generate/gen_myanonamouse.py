import json, sys
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

# MyAnonamouse: the mam_id cookie, which each answer renews; the user's
# class from jsonLoad.php, VIP here, so the VIP-freeleech torrents are free.
host = "www.myanonamouse.net"
FIRST, NEXT = "fixture-mam-id", "fixture-mam-id-renewed"

def item(tid, title, authors, cat, added, size, seeders, leechers, lang="ENG", ftype="epub", vip=False, free=False, fl_vip=False, personal=False):
    return {"id": tid, "title": title, "author_info": json.dumps(authors, ensure_ascii=False) if authors is not None else "",
            "description": f"The description of {title}.", "lang_code": lang, "filetype": ftype, "vip": int(vip), "free": int(free),
            "personal_freeleech": int(personal), "fl_vip": int(fl_vip), "category": cat, "added": added,
            "times_completed": 12, "seeders": seeders, "leechers": leechers, "numfiles": 2, "size": size}

latest = {"perpage": 100, "start": 0, "data": [
    item(1001, "Project Hail Mary", {"5536": "Andy Weir"}, 13, "2026-11-30 10:00:00", "512.3 MiB", 120, 2, ftype="m4b"),
    item(1002, "The Name of the Wind", {"88": "Patrick Rothfuss"}, 14, "2026-11-29 09:00:00", "2.1 MiB", 300, 0, vip=True, fl_vip=True),
    item(1003, "Good Omens", {"10": "Terry Pratchett", "11": "Neil Gaiman &amp; co"}, 14, "2026-11-28 08:00:00", "1.5 MiB", 50, 1, free=True, ftype="mobi"),
    item(1004, "Untitled Notes", None, 14, "2026-11-27 08:00:00", "100 KiB", 5, 0, lang="", ftype=""),
], "total": 4, "found": 4}
search = {"perpage": 100, "start": 0, "data": [latest["data"][0]], "total": 1, "found": 1}

routes = []
for cookie in (FIRST, NEXT):
    routes += [
        {"host": host, "path": "/tor/js/loadSearchJSONbasic.php", "query": {"tor[text]": "Project Hail Mary"}, "cookies": {"mam_id": cookie},
         "file": write("myanonamouse/search.json", search), "contentType": "application/json", "setCookies": [f"mam_id={NEXT}; path=/; secure"]},
        {"host": host, "path": "/tor/js/loadSearchJSONbasic.php", "query": {"tor[text]": "nomatch"}, "cookies": {"mam_id": cookie},
         "file": write("myanonamouse/nothing.json", {"error": "Nothing returned, out of 0"}), "contentType": "application/json", "setCookies": [f"mam_id={NEXT}; path=/; secure"]},
        {"host": host, "path": "/tor/js/loadSearchJSONbasic.php", "cookies": {"mam_id": cookie},
         "file": write("myanonamouse/latest.json", latest), "contentType": "application/json", "setCookies": [f"mam_id={NEXT}; path=/; secure"]},
        {"host": host, "path": "/jsonLoad.php", "cookies": {"mam_id": cookie},
         "file": write("myanonamouse/user.json", {"uid": 1, "username": "fixture", "classname": "VIP"}), "contentType": "application/json"},
        {"host": host, "path": "/tor/download.php", "cookies": {"mam_id": cookie}, "torrent": True},
    ]
routes += [
    {"host": host, "path": "/tor/js/loadSearchJSONbasic.php", "status": 403, "file": write("myanonamouse/forbidden.html", "<html><body>Error, you are not signed in</body></html>")},
]

sql = [
    indexer_sql(511, "MyAnonamouse", "MyAnonamouse", "MyAnonamouseSettings",
                {"mamId": FIRST, "searchType": 0, "searchInDescription": True, "searchInSeries": False, "searchInFilenames": False,
                 "searchLanguages": [1], "useFreeleechWedge": True}),
    indexer_sql(512, "MyAnonamouse Expired", "MyAnonamouse", "MyAnonamouseSettings",
                {"mamId": "fixture-expired", "searchType": 2}),
]

lines = [
    f"native-myanonamouse-caps GET {api(511, t='caps')}",
    f"native-myanonamouse-rss GET {api(511, t='search')}",
    f"native-myanonamouse-book GET {api(511, t='book', q='Project Hail Mary', cat='7000,3030')}",
    f"native-myanonamouse-nomatch GET {api(511, t='search', q='nomatch')}",
    f"native-myanonamouse-movie GET {api(511, t='movie', q='Project Hail Mary')}",
    f"native-myanonamouse-download GET {dl(511, 'https://www.myanonamouse.net/tor/download.php?tid=1001&fl=1', 'Project Hail Mary')}",
    f"native-myanonamouse-expired GET {api(512, t='search')}",
    "native-search-myanonamouse GET /api/v1/search?query=Hail&type=search&indexerIds=511&limit=100&offset=0",
]

finish("myanonamouse", routes, sql, lines)
