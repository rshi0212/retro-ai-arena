"""Reconstruct Runner plans from pixels, check the cold replays and export Leap."""
import csv
from hashlib import sha256
from itertools import product
import json
from pathlib import Path
import re
import sys

from axis import sources
from drift import pack
from homebrew import HERE, download
from maze import encode, picture

PILOT = ["5A6F", "1111"]
TEST = [f"{i*0x9E37 & 65535:04X}" for i in range(33, 65)]
POLICIES = ["Idle", "Hold", "Stop", "Sparse", "Fixed", "Measured", "Leap"]
SPARSE = [0, 4, 8, 12, 16, 20, 23, 48]
HOLDS = list(range(24))+[48]
LIMIT = 1920
ABC = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"


def prepare(cache, rom):
    cache.mkdir(parents=True, exist_ok=True)
    rom.parent.mkdir(parents=True, exist_ok=True)
    rom.write_bytes(download(sources()["runner"], cache))


def menu(seed):
    def press(k):
        return [k, k, 0, 0]
    keys = [0]*180+press(32)+press(1)+[0]*108
    for d in map(lambda x: int(x, 16), seed):
        keys += press(128)+press(16 if d <= 8 else 32)*min(d, 16-d)
    return keys+press(128)+press(1)+[0]*158+[8]*4+[0]*103


def check_hud(rom, frame, seed, scores, column):
    # Read the game's own CHR digit masks from the verified v1 image.
    offset = 16+rom[4]*16384+240*16
    font = {rom[offset+16*i:offset+16*i+8]: f"{i:X}" for i in range(16)}

    def digit(x, y):
        start = 256*y+x
        glyph = bytes(int(frame[k:k+8].replace("P", "0").replace("n", "1"), 2)
                      for k in range(start, start+2048, 256))
        return font[glyph]

    assert "".join(digit(x, 200) for x in range(176, 208, 8)) == seed
    value = int("".join(digit(x, 184) for x in [128, 136, 152, 160, 168, 184, 192, 200]))
    # The first sampled frame has no earlier referee entry. The game
    # can increment by zero or one before drawing the next score.
    if column:
        assert value == scores[column-1]
    else:
        assert scores[0]-value in (0, 1)


def observe(frame):
    def band(x, y, colors):
        palette = {ABC[c] for c in colors}
        return any(palette.intersection(frame[k:k+10])
                   for k in range(256*y+x+3, 256*(y+16)+x+3, 256))
    heights = []
    for x in (80, 96, 112):
        if band(x, 96, [16, 39, 48]):
            heights.append(31)
        elif band(x, 112, [16, 39, 48]):
            heights.append(15)
        elif not band(x, 128, [7, 23]):
            heights.append(3)
        else:
            break
    return heights


def curves(log):
    traces = {}
    for h in HOLDS:
        p = json.loads(next(log))
        assert p["hold"] == h and len(p["photos"]) == 49
        traces[h] = [next(y for y in range(12, 128) if ABC[48] in f[y*256+16:y*256+32])
                     for f in p["photos"]]
        for f in p["photos"]:
            assert re.fullmatch("[A-Za-z0-9+/]{61440}", f)
    meta = json.loads(next(log))
    assert meta["probes"] == [[h, traces[h]] for h in HOLDS] and meta["limit"] == LIMIT
    idle, full = traces[0], traces[48]
    assert meta["latency"] == next(i for i in range(49) if idle[i] != full[i])-1 == 1
    for h, row in traces.items():
        assert row[:h+1] == full[:h+1]

    def predicted(h, t):
        # Interpolate signed displacement, rounding half pixels away from zero.
        knots = {j: traces[j][t]-idle[0] for j in SPARSE if j < t}
        knots[t] = full[t]-idle[0]
        if h >= t:
            return full[t]
        if h in knots:
            return traces[h][t]
        a, b = max(j for j in knots if j < h), min(j for j in knots if j > h)
        v = ((b-h)*knots[a]+(h-a)*knots[b])/(b-a)
        return idle[0]+(-1 if v < 0 else 1)*int(abs(v)+0.5)

    def stop(h, t):
        s = min(h+1, t)
        return idle[s]-full[s]
    tables = {}
    for policy in ("Stop", "Sparse", "Leap"):
        tables[policy] = [[0]+[stop(h, t) if policy == "Stop" else
                             idle[t]-(predicted(h, t) if policy == "Sparse" else traces[h][t])
                             for t in range(2, 48)] for h in range(24)]
    return meta, tables


def plan(policy, heights, ready, tables):
    if policy in ("Idle", "Hold"):
        return [0, 0, 0]
    if policy == "Fixed":
        heights, ready = [31, 31, 3], 0
    table = tables[{"Measured": "Sparse", "Fixed": "Leap"}.get(policy, policy)]
    windows = [(22+8*i, 41+8*i, h) for i, h in enumerate(heights)]
    for hold in range(1, 24):
        if policy == "Measured" and hold not in SPARSE:
            continue
        options = []
        for wait in range(max(0, ready, windows[-1][1]-46), 22):
            spare = min(min(table[hold][lo-wait:hi-wait+1])-height for lo, hi, height in windows)
            if spare >= 0:
                options.append((spare, -wait))
        if options:
            spare, neg = max(options)
            return [-neg, hold, spare]
    raise ValueError((policy, heights, ready))


def verify(r, frames, rom, tables):
    policy, seed, end = r["policy"], r["seed"], r["duration"]
    assert r["menu"] == menu(seed)
    assert end == (r["death"] or LIMIT) and 0 < end <= len(r["inputs"]) <= LIMIT
    assert len(r["inputs"]) % 8 == 0
    assert len(r["cells"]) == len(r["scores"]) == 1+(end+7)//8
    assert all(b-a in (0, 1) for a, b in zip(r["scores"], r["scores"][1:]))
    assert r["score"] == r["scores"][-1]
    samples = dict(zip(r["samples"], frames, strict=True))
    assert list(samples) == sorted(set(r["samples"])) == r["samples"]
    assert all(t in samples for t in range(0, end, 8 if seed in PILOT+TEST[:1] else 64))
    for t, frame in samples.items():
        assert 0 <= t <= len(r["inputs"]) and t % 8 == 0
        if t <= end:
            check_hud(rom, frame, seed, r["scores"], t//8)

    ready, after = 0, 0
    expected = [int(policy == "Hold")]*len(r["inputs"])
    terrain = [0]*(LIMIT//8+8)
    for t, heights, wait, hold, spare in r["decisions"]:
        assert after <= t < LIMIT and heights and observe(samples[t]) == heights
        assert [wait, hold, spare] == plan(policy, heights, ready-t, tables)
        if hold:
            assert t+wait >= ready
            ready = t+wait+2*hold+1
            for i in range(t+wait, min(len(expected), t+wait+hold)):
                expected[i] = 1
        after = t+48
        index = t//8+3
        terrain[index:index+len(heights)] = heights
    # Compare future image predictions with the replay-only collision cache.
    assert terrain[:end//8+1] == r["cells"][:end//8+1]
    assert r["inputs"] == expected and sum(expected[:end]) == r["held"]


def export(rom, log, out):
    source = sources()["runner"]
    image = rom.read_bytes()
    assert sha256(image).hexdigest() == source["sha256"]
    tiles, screens, runs = {}, [], []
    with log.open() as f:
        meta, tables = curves(f)
        for seed, policy in product(PILOT+TEST, POLICIES):
            r = json.loads(next(f))
            assert (r["seed"], r["policy"]) == (seed, policy)
            frames = r.pop("pictures")
            verify(r, frames, image, tables)
            screens.append([pack(picture(frame, tiles)) for frame in frames])
            r["group"] = "pilot" if seed in PILOT else "test"
            runs.append(r)
        assert not f.read()
    pilot = [h for r in runs if r["group"] == "pilot" and r["policy"] == "Leap"
             for _, h, *_ in r["decisions"]]
    assert [max(h[i] for h in pilot if i < len(h)) for i in range(3)] == [31, 31, 3]
    assert len({tuple(r["cells"]) for r in runs if r["policy"] == "Leap"}) == len(TEST)+len(PILOT)
    for i in range(0, len(runs), len(POLICIES)):
        ref = runs[i+len(POLICIES)-1]
        for r in runs[i:i+len(POLICIES)]:
            n = r["duration"]//8+1
            assert r["cells"][:n] == ref["cells"][:n] and r["scores"][:n] == ref["scores"][:n]

    out.mkdir(parents=True, exist_ok=True)
    data = dict(format="leap/1", source=source, sparse=SPARSE, runs=runs, **meta)
    (out/"Leap.json").write_text(encode(data)+"\n")
    fields = "group seed policy duration death score held".split()
    with (out/"Leap.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.DictWriter(f, fields, extrasaction="ignore")
        writer.writeheader()
        writer.writerows(runs)
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    colors = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(colors) == 64
    for r, screen in zip(runs, screens):
        r["pictures"] = screen
    data["tables"] = tables
    packed = [re.sub(r"(.)\1{4,}", lambda m: "!%02x%s" % (len(m[0])-1, m[1]), tile) for tile in tiles]
    payload = encode(dict(data, colors=colors, tiles=packed)).replace("<", r"\u003c")
    (out/"Leap.html").write_text((HERE/"leap.html").read_text().replace("__DATA__", payload))
    print("Leap verified", len(HOLDS), "probes", len(runs), "runs", sum(map(len, screens)), "screens")


if __name__ == "__main__":
    {"prepare": prepare, "export": export}[sys.argv[1]](*map(Path, sys.argv[2:]))
