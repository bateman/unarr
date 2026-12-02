"""Tests of scripts/arr-anonymize.py on Prowlarr's tables: the allowlist of
decision 3 (docs/phase-5-prowlarr.md) keeps what is known to be harmless,
replaces every other string, and the final scan finds what it missed. An
in-memory database with made-up values; no network, no definitions folder.
Run with `make test-scripts` (part of `make check`)."""

from __future__ import annotations

import importlib.util
import json
import sqlite3
import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent.parent


def load(name: str, file: str):
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / file)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


anonymize = load("arr_anonymize", "arr-anonymize.py")

SCHEMA = """
CREATE TABLE Config (Id INTEGER PRIMARY KEY, Key TEXT, Value TEXT);
CREATE TABLE Users (Id INTEGER PRIMARY KEY, Identifier TEXT, Username TEXT, Password TEXT, Salt TEXT, Iterations INTEGER);
CREATE TABLE Indexers (Id INTEGER PRIMARY KEY, Name TEXT, Implementation TEXT, Settings TEXT, ConfigContract TEXT);
CREATE TABLE Applications (Id INTEGER PRIMARY KEY, Name TEXT, Implementation TEXT, Settings TEXT, ConfigContract TEXT);
CREATE TABLE DownloadClients (Id INTEGER PRIMARY KEY, Name TEXT, Implementation TEXT, Settings TEXT, ConfigContract TEXT);
CREATE TABLE Notifications (Id INTEGER PRIMARY KEY, Name TEXT, Implementation TEXT, Settings TEXT, ConfigContract TEXT);
CREATE TABLE IndexerProxies (Id INTEGER PRIMARY KEY, Name TEXT, Implementation TEXT, Settings TEXT, ConfigContract TEXT);
CREATE TABLE IndexerStatus (Id INTEGER PRIMARY KEY, ProviderId INTEGER, Cookies TEXT, LastRssSyncReleaseInfo TEXT);
CREATE TABLE Commands (Id INTEGER PRIMARY KEY, Name TEXT);
CREATE TABLE History (Id INTEGER PRIMARY KEY, IndexerId INTEGER, Data TEXT, DownloadId TEXT);
"""

API_KEY = "a1b2c3d4e5f60718293a4b5c6d7e8f90"
TRACKER_PASSWORD = "hunter2-but-longer"
SECRET_FIELD = "a-field-no-list-knows"


def database() -> sqlite3.Connection:
    con = sqlite3.connect(":memory:")
    con.executescript(SCHEMA)
    con.execute("INSERT INTO Config VALUES (1, 'downloadprotectionkey', '0f0e0d0c0b0a09080706050403020100')")
    con.execute("INSERT INTO Users VALUES (1, 'x', 'someone-real', 'hash-of-a-password', 'salt', 10000)")
    newznab = {"baseUrl": "https://api.nzbgeek.info", "apiPath": "/api", "apiKey": API_KEY,
               "baseSettings": {"limitsUnit": 0, "queryLimit": 100},
               "capabilities": {"categories": [{"id": 2000, "name": "Movies"}], "searchParams": ["q"]}}
    lan = {"baseUrl": "http://my-nas.lan:8940", "apiPath": "/api", "apiKey": API_KEY}
    cardigann = {"definitionFile": "somesite", "baseUrl": "https://somesite.example/",
                 "extraFieldData": {"username": "someone", "password": TRACKER_PASSWORD, "sort": 1,
                                    "freeleech": True, "info_note": "A note the definition writes.",
                                    "newfield": SECRET_FIELD}}
    for id_, impl, settings in ((1, "Newznab", newznab), (2, "Torznab", lan), (3, "Cardigann", cardigann)):
        con.execute("INSERT INTO Indexers VALUES (?, ?, ?, ?, ?)", (id_, f"Site {id_}", impl, json.dumps(settings), impl + "Settings"))
    con.execute("INSERT INTO Applications VALUES (1, 'Sonarr', 'Sonarr', ?, 'SonarrSettings')", (json.dumps(
        {"prowlarrUrl": "http://my-nas.lan:9696", "baseUrl": "http://my-nas.lan:8989", "apiKey": API_KEY.upper(),
         "syncCategories": [5000, 5040]}),))
    con.execute("INSERT INTO IndexerStatus VALUES (1, 3, '{\"session\":\"a-session-cookie-value\"}', NULL)")
    con.execute("INSERT INTO Commands VALUES (1, 'ApplicationIndexerSync')")
    history = {"source": "Sonarr", "host": "my-phone", "query": "Some Show",
               "url": f"https://api.nzbgeek.info/getnzb/0123456789abcdef0123456789abcdef.nzb&i=1&r={API_KEY}?t=get&apikey={API_KEY}"}
    con.execute("INSERT INTO History VALUES (1, 1, ?, NULL)", (json.dumps(history),))
    return con


class ProwlarrAllowlist(unittest.TestCase):
    def setUp(self):
        self.con = database()
        hosts = {"api.nzbgeek.info"}
        self.anon = anonymize.ProwlarrAnonymizer(self.con, hosts)
        self.anon.run()

    def settings(self, table: str, id_: int) -> dict:
        return json.loads(self.con.execute(f"SELECT Settings FROM {table} WHERE Id=?", (id_,)).fetchone()[0])

    def test_nothing_original_survives(self):
        self.assertEqual(self.anon.verify({name: "user name" for name in self.anon.user_names}), [])

    def test_what_is_harmless_is_kept(self):
        newznab = self.settings("Indexers", 1)
        self.assertEqual(newznab["baseUrl"], "https://api.nzbgeek.info")
        self.assertEqual(newznab["apiPath"], "/api")
        self.assertEqual(newznab["baseSettings"], {"limitsUnit": 0, "queryLimit": 100})
        self.assertEqual(newznab["capabilities"]["categories"], [{"id": 2000, "name": "Movies"}])
        cardigann = self.settings("Indexers", 3)["extraFieldData"]
        self.assertEqual((cardigann["sort"], cardigann["freeleech"]), (1, True))
        self.assertEqual(cardigann["info_note"], "A note the definition writes.")

    def test_every_other_string_is_replaced(self):
        newznab = self.settings("Indexers", 1)
        self.assertNotEqual(newznab["apiKey"], API_KEY)
        self.assertRegex(newznab["apiKey"], r"^[0-9a-f]{32}$")
        self.assertEqual(self.settings("Indexers", 2)["baseUrl"], "http://torznab.invalid:8940")
        cardigann = self.settings("Indexers", 3)
        self.assertEqual(cardigann["baseUrl"], "https://cardigann.invalid/")
        # A field no list foresaw is replaced: the allowlist fails closed.
        self.assertEqual(cardigann["extraFieldData"]["newfield"], "redacted")
        self.assertEqual(cardigann["extraFieldData"]["password"], "redacted")
        app = self.settings("Applications", 1)
        self.assertEqual(app["prowlarrUrl"], "http://prowlarr.invalid:9696")
        self.assertEqual(app["baseUrl"], "http://sonarr.invalid:8989")
        self.assertEqual(app["syncCategories"], [5000, 5040])

    def test_history_and_status(self):
        data = json.loads(self.con.execute("SELECT Data FROM History").fetchone()[0])
        self.assertEqual((data["source"], data["query"]), ("Sonarr", "Some Show"))
        self.assertEqual(data["host"], "client1")
        self.assertTrue(data["url"].startswith("https://api.nzbgeek.info/getnzb/"), data["url"])
        self.assertNotIn("?", data["url"])
        self.assertNotIn(API_KEY, data["url"])
        self.assertEqual(self.con.execute("SELECT Cookies FROM IndexerStatus").fetchone()[0], "{}")
        self.assertEqual(self.con.execute("SELECT COUNT(*) FROM Commands").fetchone()[0], 0)
        key = self.con.execute("SELECT Value FROM Config").fetchone()[0]
        self.assertRegex(key, r"^[0-9a-f]{32}$")
        self.assertNotEqual(key, "0f0e0d0c0b0a09080706050403020100")

    def test_a_public_base_url_keeps_no_account(self):
        con = database()
        secret_key = "f00dfeedcafe0123456789abcdef0123"
        settings = {"baseUrl": f"https://someone:hunter2-longer@api.nzbgeek.info/feed/{secret_key}x/?apikey={secret_key}",
                    "apiPath": "/api"}
        con.execute("UPDATE Indexers SET Settings=? WHERE Id=1", (json.dumps(settings),))
        anon = anonymize.ProwlarrAnonymizer(con, {"api.nzbgeek.info"})
        anon.run()
        url = json.loads(con.execute("SELECT Settings FROM Indexers WHERE Id=1").fetchone()[0])["baseUrl"]
        self.assertTrue(url.startswith("https://api.nzbgeek.info/feed/"), url)
        for gone in ("someone", "hunter2", "?", secret_key):
            self.assertNotIn(gone, url)
        self.assertIn("hunter2-longer", anon.secrets)
        self.assertIn(secret_key, anon.secrets)
        self.assertEqual(anon.verify({}), [])

    def test_the_scan_refuses_a_value_left_behind(self):
        self.con.execute("UPDATE Indexers SET Name=? WHERE Id=3", (TRACKER_PASSWORD,))
        leaked = self.anon.verify({})
        self.assertEqual([value for value, _, _ in leaked], [TRACKER_PASSWORD])


if __name__ == "__main__":
    unittest.main()
