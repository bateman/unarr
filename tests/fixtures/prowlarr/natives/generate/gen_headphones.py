"""Headphones VIP (milestone 5d): a Newznab feed behind basic auth,
hand-made from the class's parser; no account is used."""
import sys, base64
sys.path.insert(0, sys.path[0])  # common.py beside this file
from common import *

host = "indexer.codeshy.com"
AUTH = "Basic " + base64.b64encode(b"fixture:fixture").decode()
NS = "http://www.newznab.com/DTD/2010/feeds/attributes/"


def item(guid, title, cats, size, date, grabs, files, url):
    attrs = "".join(f'<newznab:attr name="category" value="{c}" />' for c in cats)
    return f"""  <item>
   <title>{title}</title>
   <guid isPermaLink="true">https://indexer.codeshy.com/details/{guid}</guid>
   <link>https://indexer.codeshy.com/getnzb/{guid}.nzb&amp;i=1&amp;r=fixture</link>
   <comments>https://indexer.codeshy.com/details/{guid}#comments</comments>
   <pubDate>Mon, 30 Nov 2026 18:00:00 +0000</pubDate>
   <category>Audio &gt; Lossless</category>
   <description>{title}</description>
   <enclosure url="{url}" length="{size}" type="application/x-nzb" />
   {attrs}
   <newznab:attr name="size" value="{size}" />
   <newznab:attr name="usenetdate" value="{date}" />
   <newznab:attr name="grabs" value="{grabs}" />
   <newznab:attr name="files" value="{files}" />
  </item>
"""


def feed(items):
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" xmlns:newznab="{NS}">
 <channel>
  <atom:link href="https://indexer.codeshy.com/api" rel="self" type="application/rss+xml" />
  <title>Headphones VIP</title>
  <newznab:response offset="0" total="{len(items)}" />
{''.join(items)} </channel>
</rss>
"""


i1 = item("hp0001", "Daft Punk - Random Access Memories (2013) [FLAC]", [3000, 3040], 524288000, "Sun, 29 Nov 2026 20:15:00 +0000", 12, 20, "https://indexer.codeshy.com/getnzb/hp0001.nzb&amp;i=1&amp;r=fixture")
i2 = item("hp0002", "Radiohead - OK Computer (1997) [MP3 320]", [3000, 3010], 157286400, "Sat, 28 Nov 2026 10:00:00 +0100", 3, 14, "https://indexer.codeshy.com/getnzb/hp0002.nzb&amp;i=1&amp;r=fixture")
i3 = item("hp0003", "Some Audiobook (2026) [M4B]", [3030], 734003200, "Fri, 27 Nov 2026 10:00:00 +0000", 1, 1, "https://indexer.codeshy.com/getnzb/hp0003.nzb&amp;i=1&amp;r=fixture")
error = '<?xml version="1.0" encoding="UTF-8"?>\n<error code="100" description="Incorrect user credentials" />\n'
routes = [
    {"host": host, "path": "/api", "headers": {"Authorization": AUTH}, "query": {"t": "search", "q": "Daft Punk"}, "file": write("headphones/search.xml", feed([i1])), "contentType": "application/rss+xml; charset=utf-8"},
    {"host": host, "path": "/api", "headers": {"Authorization": AUTH}, "file": write("headphones/rss.xml", feed([i1, i2, i3])), "contentType": "application/rss+xml; charset=utf-8"},
    {"host": host, "path": "/api", "file": write("headphones/unauthorized.xml", error), "contentType": "application/xml"},
]
sql = [indexer_sql(641, "Headphones VIP", "Headphones", "HeadphonesSettings",
                   {"baseUrl": "https://indexer.codeshy.com", "username": "fixture", "password": "fixture"}),
       indexer_sql(642, "Headphones Wrong", "Headphones", "HeadphonesSettings",
                   {"baseUrl": "https://indexer.codeshy.com", "username": "fixture", "password": "wrong"})]
lines = [
    f"native-headphones-caps GET {api(641, t='caps')}",
    f"native-headphones-rss GET {api(641, t='search')}",
    f"native-headphones-music GET {api(641, t='music', q='Daft Punk', cat='3000')}",
    f"native-headphones-search GET {api(641, t='search', q='Daft Punk', limit=50, offset=0)}",
    f"native-headphones-tv GET {api(641, t='tvsearch', q='The Pitt')}",
    f"native-headphones-download GET {dl(641, 'https://indexer.codeshy.com/getnzb/hp0001.nzb&i=1&r=fixture', 'Daft Punk')}",
    "native-search-headphones GET /api/v1/search?query=Radiohead&type=search&indexerIds=641&limit=100&offset=0",
    f"native-headphones-wrong GET {api(642, t='search')}",
]
finish("headphones", routes, sql, lines)
