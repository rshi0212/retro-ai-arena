"""Audit the paired Chase runs and build an offline, tile-compressed viewer."""
import csv
from hashlib import sha256
from itertools import product
import json
from pathlib import Path
import re
import sys

from homebrew import HERE, download

POLICIES = ["Nearest", "Avoid", "Corridor", "Search"]
TOTALS = [20, 39, 47, 56, 95]


def source():
    game, = [g for g in json.loads((HERE/"tracker.json").read_text()) if g["name"] == "Chase"]
    return game


def prepare(cache, path):
    cache.mkdir(parents=True, exist_ok=True)
    path.write_bytes(download(source(), cache))


def encode(obj):
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":"))


def picture(frame, tiles):
    assert re.fullmatch("[A-Za-z0-9+/]{61440}", frame)
    ids = []
    for y in range(0, 61440, 4096):
        for x in range(y, y+256, 16):
            tile = "".join(frame[p:p+16] for p in range(x, x+4096, 256))
            ids.append(tiles.setdefault(tile, len(tiles)))
    return ids


def verify(run):
    delay = run["delay"]
    route = bytearray(180) + (bytes([8])*4 + bytes(120))*2 + bytes(delay)
    levels = run["levels"]
    assert 1 <= len(levels) <= 5
    for i, level in enumerate(levels):
        assert level["level"] == i+1 and level["gems"] == TOTALS[i]
        gap = level["start"]-len(route)
        assert (i == 0 and gap == 0) or (i > 0 and 54 <= gap <= 354 and gap % 6 == 0)
        route.extend(bytes(gap))
        events = level["pickups"]
        assert events == sorted(set(events)) and all(level["start"] < t for t in events)
        records = level["records"]
        steps = len(records)-1
        assert 0 < steps <= 260 and steps <= level["attempts"] <= 1400
        if run["policy"] != "Search":
            assert level["attempts"] == steps
        for j, (t, key, player, enemies, gems, _) in enumerate(records):
            assert t == len(route) and gems == sum(e <= t for e in events)
            assert 32 <= player < 240 and all(0 <= x < 256 and 32 <= y < 240 for x, y in enemies)
            if j == steps:
                assert key == 0 and gems == len(events)
                continue
            change = {16: -16, 32: 16, 64: -1, 128: 1}[key]
            if j+1 < steps or level["cleared"]:
                assert player+change == records[j+1][2]
            route.extend(bytes([key])*4 + bytes(8))
        assert level["next"] == i+int(level["cleared"])
        if level["cleared"]:
            assert len(events) == TOTALS[i] and level["lives"] == 4
        else:
            assert i+1 == len(levels) and level["lives"] == 3
        route.extend(bytes(156))
    assert len(route) == run["frames"]
    return route


def export(rom, log, out):
    out.mkdir(parents=True, exist_ok=True)
    assert sha256(rom.read_bytes()).hexdigest() == source()["sha256"]
    runs, tiles, frames = [], {}, {}
    with log.open() as f:
        for line in f:
            run = json.loads(line)
            key = (run["delay"], run["policy"])
            route = verify(run)
            run["input_sha256"] = sha256(route).hexdigest()
            if key == (0, "Corridor"):
                (out/"Corridor.pad").write_bytes(route)
            ending = run.pop("ending")
            samples = []
            for level in run["levels"]:
                images = level.pop("pictures")
                assert len(images) == (0 if key[0] else len(level["records"]))
                samples.append([picture(frame, tiles) for frame in images])
            if not key[0]:
                assert bool(ending) == (run["levels"][-1]["next"] == 5)
                frames[key[1]] = dict(samples=samples, ending=picture(ending, tiles) if ending else None)
            runs.append(run)
    assert sorted((r["delay"], r["policy"]) for r in runs) == sorted(product([0, 12, 24], POLICIES))
    runs.sort(key=lambda r: (r["delay"], POLICIES.index(r["policy"])))
    data = dict(format="maze/1", source=source(), runs=runs)
    (out/"Maze.json").write_text(encode(data)+"\n")
    with (out/"Maze.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["delay", "policy", "levels", "gems", "actions", "trials", "frames", "lives"])
        for r in runs:
            levels = r["levels"]
            row = [r["delay"], r["policy"], levels[-1]["next"], sum(len(l["pickups"]) for l in levels),
                   sum(len(l["records"])-1 for l in levels), sum(l["attempts"] for l in levels),
                   r["frames"], levels[-1]["lives"]]
            writer.writerow(row)
            print(*row)
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    colors = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(colors) == 64
    payload = encode(dict(data, colors=colors, tiles=list(tiles), frames=frames)).replace("<", r"\u003c")
    (out/"Maze.html").write_text((HERE/"maze.html").read_text().replace("__DATA__", payload))
    print("Maze verified", len(runs), "cold replays", len(tiles), "distinct video tiles")


if __name__ == "__main__":
    {"prepare": prepare, "export": export}[sys.argv[1]](*map(Path, sys.argv[2:]))
