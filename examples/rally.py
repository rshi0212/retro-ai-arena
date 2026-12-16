"""Prepare two pinned ROMs, audit the paired host output and publish measurements."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import re
import sys
from itertools import product

from homebrew import HERE, compatibility, download

GAMES = {"tennis": "8-Bit Table Tennis", "pong": "Pong"}
INTERVALS = [4, 12, 24, 36]
POLICIES = [("Idle", "Idle"), ("Follow", "Follow"), ("Predict", "Predict"),
            ("Predict", "Follow"), ("Follow", "Predict")]


def prepare(cache, folder):
    folder.mkdir(exist_ok=True, parents=True)
    cache.mkdir(exist_ok=True, parents=True)
    sources = json.loads((HERE/"homebrew.json").read_text())
    manifest = {}
    for key, name in GAMES.items():
        item, = [g for g in sources if g["name"] == name]
        rom = download(item, cache)
        mode = "原版"
        if key == "pong":
            rom, mode = compatibility(rom)
            assert rom is not None
        manifest[key] = dict(item, mode=mode, tested=sha256(rom).hexdigest())
        (folder/(key+".nes")).write_bytes(rom)
    (folder/"manifest.json").write_text(json.dumps(manifest, ensure_ascii=False))


def verify(game, r):
    scores, returns = [0, 0], [0, 0]
    last = streak = longest = 0
    for t, event, side, x in r["events"]:
        assert last < t <= 1500 and side in (0, 1)
        last = t
        if event == "miss":
            scores[1-side] += 1
            streak = 0
        else:
            assert event == "return" and (x < 24 if side == 0 else x > 230)
            returns[side] += 1
            streak += 1
            longest = max(streak, longest)
    assert (scores, returns, longest) == (r["score"], r["returns"], r["longest"])
    assert len(r["inputs"]) == 1500
    interval = r["interval"]
    serve = int(game == "tennis")
    for t, row in zip(range(0, 1500, interval), r["decisions"], strict=True):
        assert t == row[0]
        for i, keys in enumerate(r["inputs"][t:t+interval]):
            assert keys == [serve | (0 if i >= abs(n) else 16 if n < 0 else 32) for n in row[4]]


def verify_pictures(pictures, count):
    assert len(pictures) == count
    for index, changes in enumerate(pictures):
        last = 0
        for start, pixels in changes:
            assert last <= start and re.fullmatch("[A-Za-z0-9+/]+", pixels)
            last = start+len(pixels)
            assert last <= 61440
        if not index:
            assert len(changes) == 1 and changes[0][0] == 0 and last == 61440


def export(folder, log, out):
    out.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((folder/"manifest.json").read_bytes())
    for game in GAMES:
        assert sha256((folder/(game+".nes")).read_bytes()).hexdigest() == manifest[game]["tested"]
    runs, pictures = [], []
    with (out/"Rally.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["game", "interval", "left", "right", "score1", "score2", "returns1", "returns2", "longest"])
        for line, (game, interval, policy) in zip(log.read_text().splitlines(),
                                                  product(GAMES, INTERVALS, POLICIES), strict=True):
            obj = json.loads(line)
            r = obj["run"]
            assert (obj["game"], r["interval"], tuple(r["policy"])) == (game, interval, policy)
            verify(game, r)
            verify_pictures(r["pictures"], 90)
            pictures.append(r.pop("pictures"))
            runs.append(dict(game=game, **r))
            writer.writerow([game, interval, *policy, *r["score"], *r["returns"], r["longest"]])
    data = dict(format="rally/1", sources=manifest, runs=runs)
    (out/"Rally.json").write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":"))+"\n")
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    data["colors"] = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(data["colors"]) == 64
    for r, frames in zip(runs, pictures):
        r["pictures"] = frames
    html = (HERE/"rally.html").read_text().replace("__DATA__", json.dumps(data, ensure_ascii=False, separators=(",", ":")).replace("<", r"\u003c"))
    (out/"Rally.html").write_text(html)
    print("Rally verified", len(runs), "cold replays", sum(len(r["events"]) for r in runs), "events")


if __name__ == "__main__":
    {"prepare": prepare, "export": export}[sys.argv[1]](*map(Path, sys.argv[2:]))
