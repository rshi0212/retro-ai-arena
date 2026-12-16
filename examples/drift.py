"""Verify complete cold runs and export a self-contained visual control replay."""
import csv
from hashlib import sha256
from itertools import groupby, product
import json
from pathlib import Path
import re
import sys

from homebrew import HERE, download
from maze import encode, picture

MODES = ["day", "sunset", "night", "flight"]
POLICIES = ["Idle", "Reactive", "Predictive"]
DELAYS = [0, 1, 7, 12, 24, 48, 3, 19, 53]


def sources():
    result = {}
    for key, name, file in [("falling", "Falling", "homebrew"), ("flappy", "Flappy NES", "tracker")]:
        result[key], = [g for g in json.loads((HERE/(file+".json")).read_text()) if g["name"] == name]
    return result


def prepare(cache, folder):
    for path in (cache, folder):
        path.mkdir(parents=True, exist_ok=True)
    for key, item in sources().items():
        (folder/(key+".nes")).write_bytes(download(item, cache))


def verify(r, frames):
    mode, delay = r["mode"], r["delay"]
    flight = mode == "flight"
    prefix = [0]*(180+delay) + ([32]*4+[0]*4)*(0 if flight else MODES.index(mode)) + [8]*4
    assert r["origin"] == len(prefix) and r["window"] == 2400
    assert all(0 < n <= r["window"] for _, n in r["inputs"])
    keys = [k for k, n in r["inputs"] for _ in range(n)]
    assert keys[:len(prefix)] == prefix
    play = keys[len(prefix):]
    assert len(play) == 2400
    if r["policy"] == "Idle":
        assert not any(play)
    if flight:
        assert set(play) <= {0, 1} and not any(play[1::2])
    else:
        assert set(play) <= {0, 64, 128}
        assert all(len(set(play[t:t+4])) == 1 for t in range(0, 2400, 4))
    stop = r["end"] if r["end"] is not None else 2400
    assert 0 < stop <= 2400
    state = [[0, 0, 1 if flight else 3]] + r["events"]
    hits = 0
    for (t, points, lives), (s, p, l) in zip(state, state[1:]):
        assert t < s <= stop and p-points in (0, 1) and abs(l-lives) <= 1
        assert lives > 0 and (points, lives) != (p, l)
        hits += int(l < lives)
    assert state[-1][1:] == [r["score"], r["lives"]]
    assert (r["lives"] == 0) == (r["end"] is not None)
    if r["end"] is not None:
        assert state[-1][0] == stop
    if flight:
        assert r["score"] == len(range(230, stop+1, 256))
    interval = 12 if delay == 0 or (flight and delay == 24) else 48
    assert [s["t"] for s in r["samples"]] == list(range(0, stop, interval))
    assert len(frames) == len(r["samples"])
    for frame, sample in zip(frames, r["samples"]):
        t = sample["t"]
        _, score, lives = max(e for e in state if e[0] <= t)
        assert [score, lives] == [sample["score"], sample["lives"]]
        if sample["player"] is None:
            assert play[t] == 0
            continue
        x, y = sample["player"]
        assert 8 <= x <= 248 and 8 <= y <= 208
        color = "H" if flight else "I"
        assert any(color in frame[i*256+x-8:i*256+x+8] for i in range(y-8, y+8))
        if sample["coin"]:
            x, y = sample["coin"]
            assert any("n" in frame[i*256+x-4:i*256+x+4] for i in range(y-4, y+4))
        for x, y in sample["obstacles"]:
            assert frame[y*256+x-16:y*256+x+16] == "H"*32
    r.update(hits=hits, duration=stop, held=sum(bool(k) for k in play[:stop]))


def pack(ids):
    # A negative integer repeats the preceding tile that many more times.
    result = []
    for tile, group in groupby(ids):
        result.append(tile)
        extra = len(list(group))-1
        if extra:
            result.append(-extra)
    return result


def export(folder, log, out):
    manifest = sources()
    for key, item in manifest.items():
        assert sha256((folder/(key+".nes")).read_bytes()).hexdigest() == item["sha256"]
    out.mkdir(parents=True, exist_ok=True)
    # Each mode runs on a separate thread. Canonicalize the order before
    # assigning tile IDs so HTML and JSON are deterministic across machines.
    offsets = {}
    with log.open("rb") as f:
        while True:
            offset = f.tell()
            line = f.readline()
            if not line:
                break
            r = json.loads(line)
            case = r["mode"], r["delay"], r["policy"]
            assert case not in offsets
            offsets[case] = offset
        cases = list(product(MODES, DELAYS, POLICIES))
        assert set(offsets) == set(cases)
        runs, tiles, screens = [], {}, []
        for case in cases:
            f.seek(offsets[case])
            r = json.loads(f.readline())
            frames = r.pop("pictures")
            verify(r, frames)
            runs.append(r)
            screens.append([pack(picture(frame, tiles)) for frame in frames])
    data = dict(format="drift/1", sources=manifest, extra_delays=DELAYS[6:], runs=runs)
    (out/"Drift.json").write_text(encode(data)+"\n")
    columns = "mode delay policy duration end score lives hits held".split()
    with (out/"Drift.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.DictWriter(f, columns, extrasaction="ignore")
        writer.writeheader()
        writer.writerows(runs)
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    colors = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(colors) == 64
    for r, screen in zip(runs, screens):
        r["pictures"] = screen
    packed = [re.sub(r"(.)\1{4,}", lambda m: "!%02x%s" % (len(m[0])-1, m[1]), tile) for tile in tiles]
    payload = encode(dict(data, colors=colors, tiles=packed)).replace("<", r"\u003c")
    (out/"Drift.html").write_text((HERE/"drift.html").read_text().replace("__DATA__", payload))
    print("Drift verified", len(runs), "cold replays", sum(map(len, screens)), "screens")


if __name__ == "__main__":
    {"prepare": prepare, "export": export}[sys.argv[1]](*map(Path, sys.argv[2:]))
