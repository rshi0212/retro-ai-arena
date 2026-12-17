"""Verify EDGERACE choices from the captured HUD and pack an offline comparison."""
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

PILOT = [0, 2, 6, 11, 17, 23, 31, 47]
TEST = [51, 55, 59, 61, 63, 67, 71, 75, 87, 91, 95, 99, 107, 111, 115, 119,
        123, 127, 131, 135, 139, 143, 147, 151, 155, 159, 163, 171, 175, 179, 183, 187]
RULES = ["Cruise", "Rush", "Meter", "Pace"]
BENDS = [(0, 0), (0, 6), (0, 12), (0, 20), (0, 32), (0, 48), (12, 24), (24, 36), (32, 48)]
STEP = 48
HORIZON = 72
LIMIT = 6144
ABC = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"


def prepare(cache, rom):
    cache.mkdir(parents=True, exist_ok=True)
    rom.parent.mkdir(parents=True, exist_ok=True)
    rom.write_bytes(download(sources()["race"], cache))


def gauge(image):
    # Two digits at x=216..231, y=9..16, using the verified sprite font.
    start = 16+32768+4096+16*16
    masks = {image[i:i+8]: (i-start)//16 for i in range(start, start+160, 16)}
    assert len(masks) == 10

    def hp(strip):
        assert re.fullmatch("[A-Za-z0-9+/]{128}", strip)
        value = 0
        for offset in (0, 8):
            mask = bytes(sum(128 >> i for i, c in enumerate(strip[k:k+8]) if c == ABC[48])
                         for k in range(offset, 128, 16))
            if mask not in masks:
                return None
            value = value*10+masks[mask]
        return value
    return hp


def observe(frame, hp):
    y = next((y for y in range(24, 210) if ABC[17] in frame[y*256+8:y*256+16]), None)
    return y, hp("".join(frame[k*256+216:k*256+232] for k in range(9, 17)))


def verify(r, frames, hp):
    assert len(frames) == len(r["decisions"])+1
    assert len(r["inputs"]) == (len(frames)-1)*STEP <= LIMIT
    marker, missed, inputs, probes = 210, 0, [], 0
    for i, frame in enumerate(frames):
        y, life = observe(frame, hp)
        if y is not None:
            marker = y
        missed = missed+1 if y is None else 0
        stop = i*STEP == LIMIT or (i*STEP >= 384 and missed >= 2)
        assert stop == (i == len(frames)-1)
        if stop:
            break
        row, digits, boost, chosen, trials, crops = r["decisions"][i]
        assert (row, digits) == (y, life)
        use_b = r["policy"] == "Rush" or (r["policy"] != "Cruise" and not 135 < marker <= 190)
        assert use_b == boost
        assert trials == [hp(crop) for crop in crops]
        probes += len(trials)
        if r["policy"] == "Pace" and life and marker > 39:
            assert 1 <= len(trials) <= len(BENDS)
            assert all((v or 0) < life for v in trials[:-1])
            assert len(trials) == len(BENDS) or (trials[-1] or 0) >= life
            assert chosen == max(range(len(trials)), key=lambda k: trials[k] or 0)
        else:
            assert not trials and chosen == 0
        lo, hi = BENDS[chosen]
        inputs.extend(16+2*boost+(64 if lo <= k < hi else 128) for k in range(STEP))
    assert inputs == r["inputs"] and r["cost"] == HORIZON*probes

    j = r["judge"]
    end = j["time"]
    assert STEP < end <= len(inputs)
    changes = j["changes"]
    assert changes[0] == [48, [1, 12, 0, 0, 5, 0]]
    for (t, prev), (u, row) in zip(changes, changes[1:]):
        assert prev[0] == 1 and t < u <= end and row != prev
        assert 1 <= row[1] <= prev[1] and prev[2] <= row[2] <= 3
        assert 0 <= row[4] <= 100
    assert changes[-1] == [end, [j[k] for k in ("state", "rank", "laps", "loop", "hp", "score")]]
    if j["state"] == 6:
        assert (j["rank"], j["laps"], j["loop"]) == (1, 3, 1) and j["hp"] > 0
    elif j["state"] == 7:
        assert not j["hp"]
    else:
        assert j["state"] == 8 and j["rank"] > 1 and j["laps"] == 3
    last = 0
    for frame, address, value in j["writes"]:
        assert last <= frame <= 184+r["delay"]+len(inputs)
        assert frame > 0 and 32768 <= address <= 65535 and 0 <= value < 256
        last = frame


def export(rom, log, out):
    source = sources()["race"]
    image = rom.read_bytes()
    assert sha256(image).hexdigest() == source["sha256"]
    hp = gauge(image)
    tiles, runs, screens, columns = {}, [], [], {}
    with log.open() as f:
        meta = json.loads(next(f))
        assert [meta[k] for k in ("step", "lookahead", "limit")] == [STEP, HORIZON, LIMIT]
        assert meta["audit"] == [dict(delay=d, first=[t, 0xD95D, value], frames=344+d)
                                 for d, t, value in [(11, 347, 224), (17, 313, 16), (23, 279, 3),
                                                     (31, 287, 3), (47, 303, 3)]]
        for delay, policy in product(PILOT+TEST, RULES):
            r = json.loads(next(f))
            assert (r["delay"], r["policy"]) == (delay, policy)
            assert r["group"] == ("pilot" if delay in PILOT else "test")
            frames = r.pop("pictures")
            verify(r, frames, hp)
            if policy != "Cruise":
                x = next(x for x in range(36, 202) if any(frames[1][256*y+x] == ABC[22] for y in range(1, 48)))
                assert x == columns.setdefault(delay, x)
            screens.append([pack(picture(frame, tiles)) for frame in frames])
            runs.append(r)
        assert not f.read()
    test_x = {columns[d] for d in TEST}
    assert len(test_x) == len(TEST) and test_x.isdisjoint(columns[d] for d in PILOT)
    out.mkdir(parents=True, exist_ok=True)
    data = dict(format="pace/1", source=source, columns=columns, bends=BENDS, runs=runs, **meta)
    (out/"Pace.json").write_text(encode(data)+"\n")
    fields = "group delay policy state time rank laps hp score boosts changes_of_line probes cost writes".split()
    with (out/"Pace.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.DictWriter(f, fields, extrasaction="ignore")
        writer.writeheader()
        for r in runs:
            j = r["judge"]
            writer.writerow(dict(r, **j, boosts=sum(bool(k & 2) for k in r["inputs"][:j["time"]]),
                                 changes_of_line=sum(d[3] != 0 for d in r["decisions"]),
                                 probes=r["cost"]//HORIZON) | {"writes": len(j["writes"])})
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    colors = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(colors) == 64
    for r, screen in zip(runs, screens):
        r["pictures"] = screen
    packed = [re.sub(r"(.)\1{4,}", lambda m: "!%02x%s" % (len(m[0])-1, m[1]), tile) for tile in tiles]
    payload = encode(dict(data, colors=colors, tiles=packed)).replace("<", r"\u003c")
    (out/"Pace.html").write_text((HERE/"pace.html").read_text().replace("__DATA__", payload))
    print("Pace verified", len(meta["audit"]), "bus regressions", len(runs), "races",
          sum(map(len, screens)), "screens", sum(r["cost"] for r in runs)//HORIZON, "forks")


if __name__ == "__main__":
    {"prepare": prepare, "export": export}[sys.argv[1]](*map(Path, sys.argv[2:]))
