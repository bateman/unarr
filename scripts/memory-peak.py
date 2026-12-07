#!/usr/bin/env python3
"""The memory peaks of an RSS sync and of an interactive search (issue #87).

One `unarrd` with Sonarr, Radarr and Prowlarr, set up as
`scripts/compare-prowlarr.py` sets up Unarr's side (copies of the three
fixtures, confined to the mock, Prowlarr's sync into Sonarr and Radarr),
with the mock (`scripts/mock-servarr.py`) answering from a scaled copy of
the fixture tree: every Newznab and Torznab host of the Prowlarr fixture's
indexers answers its own ``--per-feed`` synthesised releases to the RSS feed and
``--per-search`` to the searches of one Radarr movie and of one Sonarr
episode, the Cardigann sites
and Knaben their fixture pages. No tracker or indexer is contacted, no real key is used.

Six scenarios, each on a fresh process (settled ``--settle`` seconds), in
the order A B C .. C B A for ``--repeat`` rounds:

- ``rss``: Sonarr's `RssSync` command, to its end;
- ``rss-prowlarr``: the requests that command sent to Prowlarr (captured
  once from the mock's log), sent at once straight to Prowlarr: its fetch,
  its parsing and the feeds it serves, without Sonarr;
- ``search``: Radarr's interactive search of the movie
  (`GET /api/v3/release?movieId=`);
- ``search-prowlarr``: the requests that search sent to Prowlarr, likewise;
- ``episode-search``: Sonarr's interactive search of the episode
  (`GET /api/v3/release?episodeId=`);
- ``episode-search-prowlarr``: the requests that search sent to Prowlarr.

Per run: RSS and anonymous memory before (`/proc/<pid>/smaps_rollup`); the
peak RSS (`VmHWM` of `/proc/<pid>/status`, reset through `clear_refs`
before the work) and its timeline (`VmRSS` every 10 ms); RSS 1, 5 and
``--after`` seconds after the work ended, which the allocator kept; the
releases counted. The phases: Prowlarr's share is the ``*-prowlarr``
scenario's rise; Sonarr's or Radarr's the full scenario's rise over it.

    cargo build --release --target x86_64-unknown-linux-musl --bin unarrd
    python3 -I scripts/memory-peak.py

The musl build is the image's, with jemalloc and its settings. Writes
`.cache/memory-peak/report.md` and `results.json`; ``--wrap`` runs the
process under a tool (``--wrap 'heaptrack -o .cache/memory-peak/heap'``),
and ``--only`` picks scenarios.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import importlib.util
import json
import os
import random
import re
import shlex
import shutil
import signal
import sqlite3
import statistics
import subprocess
import sys
import threading
import time
import urllib.parse
import urllib.request
from datetime import datetime, timedelta, timezone
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
OUT = REPO / ".cache/memory-peak"
MIB = 1 << 20
SCENARIOS = ("rss", "rss-prowlarr", "search", "search-prowlarr", "episode-search", "episode-search-prowlarr")

spec = importlib.util.spec_from_file_location("compare_prowlarr", Path(__file__).with_name("compare-prowlarr.py"))
cp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(cp)


def log(*a):
    print("[memory-peak]", *a, file=sys.stderr, flush=True)


# --- the scaled fixture tree -------------------------------------------------

SHOWS = [
    "The Pitt", "Severance", "Slow Horses", "The Bear", "Andor", "Shrinking", "Silo", "Foundation",
    "Hacks", "The Last of Us", "Reacher", "Bad Sisters", "Paradise", "Daredevil Born Again",
    "The White Lotus", "Yellowjackets", "Abbott Elementary", "Only Murders in the Building",
    "Dexter Resurrection", "Alien Earth", "Task", "Wednesday", "Peacemaker", "The Morning Show",
]
MOVIES = ["Accepted", "Adventureland", "Air", "Sinners", "Weapons", "Conclave", "Anora", "Flow"]
QUALITIES = ["2160p.WEB-DL.DDP5.1.H.265", "1080p.WEB.h264", "1080p.AMZN.WEB-DL.DDP5.1.H.264",
             "720p.HDTV.x264", "1080p.BluRay.x264", "2160p.UHD.BluRay.REMUX.HDR.HEVC", "480p.WEB.x264"]
GROUPS = ["FLUX", "ETHEL", "NTb", "SuccessfulCrab", "EDITH", "MeM.GP", "playWEB", "RAWR", "KOGi"]


def item(kind: str, title: str, n: int, when: datetime, cats: list[int], rng: random.Random) -> str:
    guid = f"{rng.getrandbits(128):032x}"
    size = rng.randint(200, 60000) * MIB
    date = when.strftime("%a, %d %b %Y %H:%M:%S +0000")
    ns = "torznab" if kind == "torznab" else "newznab"
    ext = "torrent" if kind == "torznab" else "nzb"
    base = f"http://127.0.0.1:{cp.MOCK_PORT}/{kind}"
    attrs = "".join(f'<{ns}:attr name="category" value="{c}"/>' for c in cats)
    attrs += f'<{ns}:attr name="size" value="{size}"/>'
    if kind == "torznab":
        attrs += (f'<torznab:attr name="seeders" value="{rng.randint(0, 900)}"/>'
                  f'<torznab:attr name="peers" value="{rng.randint(0, 900)}"/>'
                  f'<torznab:attr name="infohash" value="{guid[:32]}{guid[:8]}"/>')
    else:
        attrs += f'<newznab:attr name="guid" value="{guid}"/><newznab:attr name="grabs" value="{n % 50}"/>'
    return (
        f"<item><title>{title}</title><guid isPermaLink=\"true\">{base}/details/{guid}</guid>"
        f"<link>{base}/download/{guid}.{ext}</link><comments>{base}/details/{guid}#comments</comments>"
        f"<pubDate>{date}</pubDate><category>{'TV' if cats[0] < 3000 or cats[0] >= 5000 else 'Movies'}</category>"
        f"<description>{title}</description>"
        f"<enclosure url=\"{base}/download/{guid}.{ext}\" length=\"{size}\" type=\"application/x-{ext}\"/>"
        f"{attrs}</item>\n"
    )


def feed(kind: str, items: list[str]) -> str:
    ns = ('xmlns:torznab="http://torznab.com/schemas/2015/feed"' if kind == "torznab"
          else 'xmlns:newznab="http://www.newznab.com/DTD/2010/feeds/attributes/"')
    return (
        f'<?xml version="1.0" encoding="UTF-8"?>\n<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom" {ns}>\n'
        f'<channel><title>Mock</title><{"torznab" if kind == "torznab" else "newznab"}:response offset="0" total="{len(items)}"/>\n'
        + "".join(items) + "</channel></rss>\n"
    )


def slug(text: str) -> str:
    """The mock's file name of a text query."""
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")


def scaled_fixtures(dest: Path, per_feed: int, per_search: int, movie: tuple[int, str, str, int],
                    episode: tuple[int, str, int, int] | None = None) -> None:
    """`tests/fixtures` linked into `dest`, with `indexers/hosts/<host>/`
    for every Newznab and Torznab host of the mock: `rss.xml` with
    `per_feed` TV releases of many series, the searches of `movie` (by id
    and by title) with `per_search` releases of its title, those of
    `episode` (TVDB id, series title, season, number; by id and by title)
    with `per_search` releases of it, each host's releases its own (Radarr
    drops a guid it has seen)."""
    src = REPO / "tests/fixtures"
    shutil.rmtree(dest, ignore_errors=True)
    dest.mkdir(parents=True)
    for entry in src.iterdir():
        if entry.name != "indexers":
            (dest / entry.name).symlink_to(entry)
    (dest / "indexers").mkdir()
    for entry in (src / "indexers").iterdir():
        (dest / "indexers" / entry.name).symlink_to(entry)
    now = datetime.now(timezone.utc)
    tmdb, imdb, title, year = movie
    dotted = re.sub(r"[^A-Za-z0-9]+", ".", title).strip(".")
    for host, kind in mock_module().INDEXER_HOSTS.items():
        d = dest / "indexers/hosts" / host
        d.mkdir(parents=True)
        rng = random.Random(host)
        tv = []
        for n in range(per_feed):
            show = rng.choice(SHOWS).replace(" ", ".")
            name = f"{show}.S{rng.randint(1, 6):02d}E{rng.randint(1, 12):02d}.{rng.choice(QUALITIES)}-{rng.choice(GROUPS)}"
            tv.append(item(kind, name, n, now - timedelta(minutes=7 * n), [5000, rng.choice([5030, 5040, 5045])], rng))
        movies = []
        for n in range(per_search):
            name = f"{dotted}.{year}.{rng.choice(QUALITIES)}-{rng.choice(GROUPS)}"
            movies.append(item(kind, name, n, now - timedelta(hours=n), [2000, rng.choice([2030, 2040, 2045])], rng))
        (d / "rss.xml").write_text(feed(kind, tv))
        body = feed(kind, movies)
        # By id, and by title: the mock's Newznab caps have no movie ids,
        # so Prowlarr asks by `q`.
        for name in (f"movie-tmdbid{tmdb}.xml", f"movie-imdbid{imdb}.xml", f"movie-imdbid{imdb.removeprefix('tt')}.xml",
                     f"search-{slug(title)}.xml", f"search-{slug(f'{title} {year}')}.xml"):
            (d / name).write_text(body)
        if episode:
            tvdb, show, season, number = episode
            show_dotted = re.sub(r"[^A-Za-z0-9]+", ".", show).strip(".")
            eps = []
            for n in range(per_search):
                name = f"{show_dotted}.S{season:02d}E{number:02d}.{rng.choice(QUALITIES)}-{rng.choice(GROUPS)}"
                eps.append(item(kind, name, n, now - timedelta(hours=n), [5000, rng.choice([5030, 5040, 5045])], rng))
            body = feed(kind, eps)
            for name in (f"tvsearch-tvdbid{tvdb}-S{season}E{number}.xml", f"search-{slug(show)}-S{season}E{number}.xml"):
                (d / name).write_text(body)


def mock_module():
    """`scripts/mock-servarr.py`, loaded by path (its name has hyphens)."""
    spec = importlib.util.spec_from_file_location("mock_servarr", Path(__file__).with_name("mock-servarr.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


# --- the process ---------------------------------------------------------------

class Sampler:
    """`VmRSS` every 10 ms, from `start` until `stop`."""

    def __init__(self, pid: int):
        self.pid, self.points, self.done = pid, [], threading.Event()
        self.t0 = time.monotonic()
        self.thread = threading.Thread(target=self.run, daemon=True)

    def run(self):
        path = Path(f"/proc/{self.pid}/status")
        while not self.done.is_set():
            try:
                for line in path.read_text().splitlines():
                    if line.startswith("VmRSS:"):
                        self.points.append((time.monotonic() - self.t0, int(line.split()[1]) / 1024))
                        break
            except OSError:
                return
            time.sleep(0.01)

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *a):
        self.done.set()
        self.thread.join()


def status(pid: int, key: str) -> float:
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith(key + ":"):
            return int(line.split()[1]) / 1024
    raise KeyError(key)


def reset_peak(pid: int) -> None:
    Path(f"/proc/{pid}/clear_refs").write_text("5")


def mem(pid: int) -> dict:
    m = cp.memory(pid)
    return {"rss": m["rss"] / MIB, "anon": m["anon"] / MIB}


class Unarr:
    """One `unarrd` on the prepared data directory."""

    def __init__(self, root: Path, unarrd: Path, wrap: list[str]):
        self.root, self.wrap = root, wrap
        self.bin = root / "bin/unarrd"
        if not self.bin.is_file() or self.bin.read_bytes() != unarrd.read_bytes():
            self.bin.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(unarrd, self.bin)
        self.env = {k: v for k, v in os.environ.items()
                    if not k.upper().startswith(("UNARR_", "RUST_LOG"))
                    and k.lower() not in ("https_proxy", "http_proxy", "all_proxy", "no_proxy")}
        self.env["UNARR_PERSONALITIES"] = ",".join(cp.PORTS)
        self.proc = None

    def snapshot(self):
        """The data directory as it is now, for `restore`."""
        shutil.rmtree(self.root / "data.prepared", ignore_errors=True)
        shutil.copytree(self.root / "data", self.root / "data.prepared")

    def restore(self):
        """Every run from the same data: an RSS sync leaves pending releases.
        Every scheduled task is marked as run 10 minutes from now, so that
        none falls due inside a run (the scheduler's first tick comes 30 s
        after the start, the download monitor's interval is a minute)."""
        shutil.rmtree(self.root / "data", ignore_errors=True)
        shutil.copytree(self.root / "data.prepared", self.root / "data")
        later = (datetime.now(timezone.utc) + timedelta(minutes=10)).strftime("%Y-%m-%dT%H:%M:%S.%fZ")
        for db in (self.root / "data").glob("*/unarr-*.db"):
            c = sqlite3.connect(db)
            c.execute("UPDATE scheduled_tasks SET last_execution = ?", (later,))
            c.commit()
            c.close()

    def start(self, import_from: list[Path] | None = None, wrap: bool = False):
        cmd = [str(self.bin), "--data", str(self.root / "data")]
        if import_from:
            cmd += ["--import-from", ",".join(str(p) for p in import_from)]
        if wrap and self.wrap:
            cmd = self.wrap + cmd
        self.proc = subprocess.Popen(cmd, env=self.env, stdout=open(self.root / "unarrd.log", "a"),
                                     stderr=subprocess.STDOUT, start_new_session=True)
        cp.wait_up(cp.PORTS)
        cp.refuse_unconfined()
        return self

    @property
    def pid(self) -> int:
        """The daemon's pid, also under a wrapper."""
        if not self.wrap:
            return self.proc.pid
        found = cp.pids_of([self.bin])
        if not found:
            raise SystemExit("no unarrd under the wrapper")
        return found[0]

    def stop(self):
        if self.proc:
            os.killpg(self.proc.pid, signal.SIGTERM) if self.wrap else self.proc.send_signal(signal.SIGTERM)
            self.proc.wait(timeout=120)
            self.proc = None


def prepare(root: Path, unarr: Unarr) -> dict:
    """Copies of the three fixtures imported, the fixture's own indexers of
    Sonarr and Radarr switched off (their hosts are none of the mock's),
    Prowlarr's sync run: Sonarr and Radarr then search only through it."""
    src = root / "import"
    shutil.rmtree(src, ignore_errors=True)
    shutil.rmtree(root / "data", ignore_errors=True)
    for app in cp.PORTS:
        (src / app).mkdir(parents=True)
        shutil.copy(REPO / f"tests/fixtures/{app}/{app}.db", src / app)
        shutil.copy(REPO / f"tests/fixtures/{app}/config.xml", src / app)
        cp.mark_tasks_run(src / app / f"{app}.db")
        cp.confinement().confine(src / app / f"{app}.db", cp.MOCK_PORT)
    for app in ("sonarr", "radarr"):
        c = sqlite3.connect(src / app / f"{app}.db")
        c.execute("UPDATE Indexers SET EnableRss = 0, EnableAutomaticSearch = 0, EnableInteractiveSearch = 0")
        c.commit()
        c.close()
    c = sqlite3.connect(src / "prowlarr/prowlarr.db")
    c.executescript((REPO / "tests/fixtures/prowlarr/golden/setup.sql").read_text(encoding="utf-8"))
    c.commit()
    c.close()
    subprocess.run(["bash", str(REPO / "tests/fixtures/prowlarr/sync/setup.sh"), str(src / "prowlarr"), "prowlarr.db"], check=True)
    unarr.start(import_from=[src / a for a in cp.PORTS])
    try:
        time.sleep(10)
        s = cp.sync()
        log(f"sync: {s}")
        return s
    finally:
        unarr.stop()
        unarr.snapshot()


def wait_command(app: str, body: dict) -> dict:
    cmd = cp.call(app, "/command", "POST", body)
    while True:
        state = cp.call(app, f"/command/{cmd['id']}")
        if state["status"] in ("completed", "failed", "aborted", "cancelled", "orphaned"):
            return state
        time.sleep(0.05)


def run_rss() -> dict:
    state = wait_command("sonarr", {"name": "RssSync"})
    m = re.search(r"Reports found: (\d+)", state.get("message") or "")
    return {"status": state["status"], "releases": int(m.group(1)) if m else None, "message": state.get("message")}


def run_search(movie_id: int) -> dict:
    found = cp.call("radarr", f"/release?movieId={movie_id}")
    return {"releases": len(found), "rejected": sum(1 for r in found if r.get("rejected"))}


def run_episode_search(episode_id: int) -> dict:
    found = cp.call("sonarr", f"/release?episodeId={episode_id}")
    return {"releases": len(found), "rejected": sum(1 for r in found if r.get("rejected"))}


def replay(requests: list[str]) -> dict:
    """Prowlarr's feed requests, all at once, as Sonarr and Radarr send them."""

    def one(target: str) -> tuple[int, int]:
        req = urllib.request.Request(f"http://127.0.0.1:{cp.PORTS['prowlarr']}{target}")
        with cp.OPENER.open(req, timeout=600) as r:
            body = r.read()
        return len(body), body.count(b"<item>")

    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, len(requests))) as pool:
        answers = list(pool.map(one, requests))
    return {"requests": len(requests), "bytes": sum(a[0] for a in answers), "releases": sum(a[1] for a in answers)}


def captured(mock_log: Path, start: int) -> list[str]:
    """The requests Prowlarr received through the mock since line `start`:
    the applications' feed requests (`/<id>/api`, not `caps`)."""
    out = []
    lines = mock_log.read_text(encoding="utf-8").splitlines()[start:]
    for line in lines:
        e = json.loads(line)
        if e.get("served") != "forward prowlarr.test" or not re.fullmatch(r"/\d+/api", e["path"]):
            continue
        if e["query"].get("t") == "caps":
            continue
        out.append(e["path"] + "?" + urllib.parse.urlencode(e["query"]))
    return out


def lines(path: Path) -> int:
    return len(path.read_text(encoding="utf-8").splitlines()) if path.is_file() else 0


def measure(unarr: Unarr, work, settle: int, after: int) -> dict:
    unarr.restore()
    unarr.start(wrap=True)
    try:
        pid = unarr.pid
        time.sleep(settle)
        before = mem(pid)
        reset_peak(pid)
        with Sampler(pid) as s:
            t0 = time.monotonic()
            result = work()
            seconds = time.monotonic() - t0
            end = s.points[-1][0] if s.points else 0
            time.sleep(1)
            at1 = mem(pid)
            time.sleep(4)
            at5 = mem(pid)
        hwm = status(pid, "VmHWM")
        time.sleep(max(0, after - 5))
        later = mem(pid)
        peak_at = max(s.points, key=lambda p: p[1])[0] if s.points else 0
        return {
            "result": result, "seconds": seconds, "before": before, "peak_rss": hwm,
            "peak_at": peak_at, "work_end": end, "after_1s": at1, "after_5s": at5, f"after_{after}s": later,
            "timeline": [(round(t, 3), round(r, 1)) for t, r in s.points[::5]],
        }
    finally:
        unarr.stop()


def med(runs: list[dict], f) -> float:
    return statistics.median(f(r) for r in runs)


def report(res: dict) -> str:
    after = res["after"]
    rows = ["| Scenario | Releases | Time, s | RSS before | Peak RSS | Rise | RSS 1 s after | 5 s after | "
            f"{after} s after | Kept after {after} s | Anonymous before | Anonymous kept |",
            "|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|"]
    for name in SCENARIOS:
        runs = res["runs"].get(name)
        if not runs:
            continue
        rel = med(runs, lambda r: r["result"].get("releases") or 0)
        b = med(runs, lambda r: r["before"]["rss"])
        p = med(runs, lambda r: r["peak_rss"])
        a1 = med(runs, lambda r: r["after_1s"]["rss"])
        a5 = med(runs, lambda r: r["after_5s"]["rss"])
        al = med(runs, lambda r: r[f"after_{after}s"]["rss"])
        # RSS also counts the executable's pages, which the page cache
        # decides; the anonymous memory is the process's own.
        ab = med(runs, lambda r: r["before"]["anon"])
        ak = med(runs, lambda r: r[f"after_{after}s"]["anon"] - r["before"]["anon"])
        rows.append(f"| `{name}` | {rel:.0f} | {med(runs, lambda r: r['seconds']):.2f} | {b:.1f} | {p:.1f} | "
                    f"{p - b:.1f} | {a1:.1f} | {a5:.1f} | {al:.1f} | {al - b:.1f} | {ab:.1f} | {ak:.1f} |")
    out = [f"Unarr `{res['build']}`, {res['binary']}; {res['per_feed']} releases per RSS feed and {res['per_search']} per search answer of the mock; "
           f"median of {res['repeat']} runs, fresh process each, MiB.\n", "\n".join(rows), ""]
    rise = {n: med(r, lambda x: x["peak_rss"] - x["before"]["rss"]) for n, r in res["runs"].items() if r}
    for full, side, app in (("rss", "rss-prowlarr", "Sonarr"), ("search", "search-prowlarr", "Radarr"),
                            ("episode-search", "episode-search-prowlarr", "Sonarr")):
        if full in rise and side in rise:
            out.append(f"- `{full}`: Prowlarr (fetch, parse, serve the feeds) {rise[side]:.1f} MiB of the "
                       f"{rise[full]:.1f} MiB rise; {app} (fetch the feeds, parse, decide) {rise[full] - rise[side]:.1f} MiB on top.")
    return "\n".join(out) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--unarrd", type=Path, default=REPO / "target/x86_64-unknown-linux-musl/release/unarrd")
    # The fixture's Prowlarr syncs five Newznab feeds into Sonarr's RSS
    # sync, and four into Radarr's search (asked by id and by title, the
    # same answer), beside the Cardigann sites' few releases: these sizes
    # make the NAS's ~1,100 and ~1,500 releases.
    ap.add_argument("--per-feed", type=int, default=220)
    ap.add_argument("--per-search", type=int, default=370)
    ap.add_argument("--repeat", type=int, default=3)
    ap.add_argument("--settle", type=int, default=20)
    ap.add_argument("--after", type=int, default=30)
    ap.add_argument("--only", default=",".join(SCENARIOS))
    ap.add_argument("--wrap", default="")
    ap.add_argument("--out", type=Path, default=OUT)
    a = ap.parse_args()
    only = [s for s in a.only.split(",") if s]
    if unknown := set(only) - set(SCENARIOS):
        raise SystemExit(f"unknown scenarios: {sorted(unknown)}")
    if not a.unarrd.is_file():
        raise SystemExit(f"no {a.unarrd}: cargo build --release --target x86_64-unknown-linux-musl --bin unarrd")
    out = a.out.resolve()
    out.mkdir(parents=True, exist_ok=True)

    c = sqlite3.connect(REPO / "tests/fixtures/radarr/radarr.db")
    movie_id, title, tmdb, imdb, year = next(
        r for r in c.execute(
            "SELECT m.Id, mm.Title, mm.TmdbId, mm.ImdbId, mm.Year FROM Movies m "
            "JOIN MovieMetadata mm ON mm.Id = m.MovieMetadataId WHERE m.Monitored = 1 AND mm.ImdbId != '' ORDER BY m.Id")
        if re.fullmatch(r"[A-Za-z0-9 ]+", r[1]))
    c.close()
    c = sqlite3.connect(REPO / "tests/fixtures/sonarr/sonarr.db")
    episode_id, show, tvdb, season, number = next(
        r for r in c.execute(
            "SELECT e.Id, s.Title, s.TvdbId, e.SeasonNumber, e.EpisodeNumber FROM Series s "
            "JOIN Episodes e ON e.SeriesId = s.Id WHERE s.Monitored = 1 AND s.SeriesType = 0 AND e.SeasonNumber > 0 "
            "ORDER BY s.Id, e.SeasonNumber, e.EpisodeNumber")
        if re.fullmatch(r"[A-Za-z0-9 ]+", r[1]))
    c.close()
    log(f"scaled fixtures: {a.per_feed} releases an RSS feed, {a.per_search} a search answer; "
        f"the searches: {title} (movie {movie_id}), {show} S{season:02d}E{number:02d} (episode {episode_id})")
    scaled_fixtures(out / "fixtures", a.per_feed, a.per_search, (tmdb, imdb, title, year), (tvdb, show, season, number))

    cert, key = out / "mock-tls.crt", out / "mock-tls.key"
    if not cert.is_file():
        subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "3650",
                        "-subj", "/CN=unarr-mock", "-keyout", str(key), "-out", str(cert)],
                       check=True, capture_output=True)
    mock_log = out / "mock.jsonl"
    mock_log.unlink(missing_ok=True)
    m = cp.mock(cert, key, out, fixtures=out / "fixtures")
    root = out / "unarr"
    unarr = Unarr(root, a.unarrd.resolve(), shlex.split(a.wrap))
    try:
        sync = prepare(root, unarr)
        # Once, unmeasured: what Sonarr and Radarr send to Prowlarr.
        unarr.restore()
        unarr.start()
        try:
            mark = lines(mock_log)
            first_rss = run_rss()
            rss_requests = captured(mock_log, mark)
            mark = lines(mock_log)
            first_search = run_search(movie_id)
            search_requests = captured(mock_log, mark)
            mark = lines(mock_log)
            first_episode = run_episode_search(episode_id)
            episode_requests = captured(mock_log, mark)
        finally:
            unarr.stop()
        log(f"capture: RSS sync {first_rss}, {len(rss_requests)} requests to Prowlarr; "
            f"search {first_search}, {len(search_requests)} requests; "
            f"episode search {first_episode}, {len(episode_requests)} requests")
        # Without the requests the replay sends nothing, and the whole rise
        # would be put on Sonarr or Radarr.
        if first_rss["status"] != "completed" or not first_rss["releases"] or not rss_requests:
            raise SystemExit(f"the RSS sync found nothing to replay: {first_rss}, {len(rss_requests)} requests")
        if not first_search["releases"] or not search_requests:
            raise SystemExit(f"the search found nothing to replay: {first_search}, {len(search_requests)} requests")
        if not first_episode["releases"] or not episode_requests:
            raise SystemExit(f"the episode search found nothing to replay: {first_episode}, {len(episode_requests)} requests")
        work = {
            "rss": run_rss,
            "rss-prowlarr": lambda: replay(rss_requests),
            "search": lambda: run_search(movie_id),
            "search-prowlarr": lambda: replay(search_requests),
            "episode-search": lambda: run_episode_search(episode_id),
            "episode-search-prowlarr": lambda: replay(episode_requests),
        }
        runs = {n: [] for n in only}
        for r in range(a.repeat):
            order = only if r % 2 == 0 else list(reversed(only))
            for name in order:
                log(f"round {r + 1}/{a.repeat}: {name}")
                res = measure(unarr, work[name], a.settle, a.after)
                log(f"  {res['result']} peak {res['peak_rss']:.1f} MiB from {res['before']['rss']:.1f}")
                runs[name].append(res)
    finally:
        unarr.stop()
        os.killpg(m.pid, signal.SIGTERM)
        m.wait(timeout=30)

    build = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=REPO, capture_output=True, text=True).stdout.strip()
    res = {
        "build": build, "binary": str(a.unarrd.resolve().relative_to(REPO) if a.unarrd.resolve().is_relative_to(REPO) else a.unarrd),
        "per_feed": a.per_feed, "per_search": a.per_search, "repeat": a.repeat, "after": a.after, "sync": sync,
        "movie": {"id": movie_id, "title": title},
        "episode": {"id": episode_id, "series": show, "season": season, "number": number},
        "capture": {"rss": first_rss, "search": first_search, "episode_search": first_episode,
                    "rss_requests": rss_requests, "search_requests": search_requests,
                    "episode_requests": episode_requests},
        "runs": runs,
    }
    (out / "results.json").write_text(json.dumps(res, indent=1))
    text = report(res)
    (out / "report.md").write_text(text)
    print(text)


if __name__ == "__main__":
    main()
