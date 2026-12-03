"""Shared helpers for writing the native trackers' mock pages, the
indexer rows and the request lists of a family (milestone 5d).

A family's generator (gen_<group>.py) builds its pages with write(), its
routes and rows, its request lines with api() and dl(), then calls
finish(group, routes, sql, lines). The checkout to
write into is the one this file is in."""
import json, os, subprocess, urllib.parse
from pathlib import Path

REPO = Path(__file__).resolve().parents[5]
TRACKERS = REPO / "tests/fixtures/prowlarr/trackers"
NATIVES = TRACKERS / "natives"
FIX = REPO / "tests/fixtures/prowlarr/natives"
KEY = "0123456789abcdef0123456789abcdef"

def write(rel, data):
    p = NATIVES / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    if isinstance(data, (dict, list)):
        p.write_text(json.dumps(data, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    elif isinstance(data, bytes):
        p.write_bytes(data)
    else:
        p.write_text(data, encoding="utf-8")
    return "natives/" + rel

def indexer_sql(id, name, impl, contract, settings, enable=1, priority=25, redirect=0, tags="[]"):
    s = {"baseSettings": {"limitsUnit": 0}, "torrentBaseSettings": {"preferMagnetUrl": False}}
    s.update(settings)
    text = json.dumps(s, indent=2, ensure_ascii=False).replace("'", "''")
    return (f"INSERT INTO Indexers (Id, Name, Implementation, Settings, ConfigContract, Enable, Priority, Added, Redirect, AppProfileId, Tags, DownloadClientId) "
            f"VALUES ({id}, '{name}', '{impl}', '{text}', '{contract}', {enable}, {priority}, '2026-12-01 00:00:00Z', {redirect}, 1, '{tags}', 0);\n")

def link(url):
    return subprocess.run(["python3", str(REPO / "scripts/prowlarr-link.py"), url], capture_output=True, text=True, check=True).stdout.strip()

def api(id, **q):
    q = dict(q)
    q["apikey"] = KEY
    return f"/{id}/api?" + "&".join(f"{k}={urllib.parse.quote(str(v), safe='')}" for k, v in q.items())

def dl(id, url, file="file"):
    return f"/{id}/download?apikey={KEY}&link={link(url)}&file={urllib.parse.quote(file)}"

def finish(group, routes, sql, lines, protected=()):
    """The family's routes file, setup.sql and golden/requests.txt."""
    p = NATIVES / f"{group}.routes.json"
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(json.dumps({"_comment": f"The mock trackers of the {group} family of native indexers (../README.md).",
                             "routes": routes, "protected": list(protected)}, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
    d = FIX / group
    (d / "golden").mkdir(parents=True, exist_ok=True)
    head = (f"-- The {group} family of the natives suites (milestone 5d): one indexer\n"
            "-- per native class, made-up credentials the mock accepts. Applied after\n"
            "-- golden/setup.sql, to the original's copy and to Unarr's.\n")
    (d / "setup.sql").write_text(head + "".join(sql), encoding="utf-8")
    out = [f"# The {group} family of milestone 5d's native indexers, against the",
           "# pages of trackers/natives, hand-made from each class's parser.",
           f"# Recorded with make golden-prowlarr-natives GROUP={group}; the",
           "# downloads' links protected with a fixed IV (scripts/prowlarr-link.py)."]
    out += lines
    out += ["sleep 2",
            f"native-{group}-indexerstatus GET /api/v1/indexerstatus",
            f"native-{group}-history GET /api/v1/history?page=1&pageSize=200&sortKey=date&sortDirection=descending"]
    (d / "golden" / "requests.txt").write_text("\n".join(out) + "\n", encoding="utf-8")
    print(f"{group}: {len(routes)} routes, {len(sql)} indexers, {len(lines)} requests")
