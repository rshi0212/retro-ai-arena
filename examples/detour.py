"""Check all three Detour protocols independently before exporting the spectator."""
import csv
from hashlib import sha256
from itertools import product
import json
from pathlib import Path
import re
import sys

from axis import sources
from drift import pack
from homebrew import HERE, compatibility, download
from maze import encode, picture
from pace import ABC, STEP
from vigil import GALAXY, THRUST

HANOI = "90ffb10a5c9df1bf2d2621410d3ad220bd9db4b9399bd1f21d03af989956e02f"
SPACE = "https://github.com/Ximer612/Space-Shooter-NES-Homebrew"
REV = "5db0bc60e462c2f34b6994d1bb7c79340b0f3cf6"
ITEMS = {
    "galaxy": dict(sources()["galaxy"], tested=GALAXY),
    "hanoi": dict(name="Tower of Hanoi", genre="逻辑解谜", license="MIT",
                  source="https://github.com/jdonald/nes-hanoi-tower/tree/8e7eb0f6f95792cf0df9946f23468632f3760d6d",
                  url="https://github.com/jdonald/nes-hanoi-tower/releases/download/release-1.0/hanoi.nes",
                  sha256=HANOI, tested=HANOI),
    "shooter": dict(name="Space Shooter", genre="射击操作演示", license="MIT",
                    source=f"{SPACE}/tree/{REV}",
                    url=f"{SPACE.replace('github.com', 'raw.githubusercontent.com')}/{REV}/SpaceShooter.NES",
                    sha256="2594fa54d67e5ea5dac92b8fa8233d6c2f0f146e54800288cc59e61447f435ad",
                    tested="4a3176d3f6407257555402eba6c898411752ea130d824760712aaf3c25684f08"),
}
OLD = range(-16, 16)
FRESH = [*range(-32, -16), *range(16, 32)]
GOALS = list(product([32, 48, 64, 80, 104, 120, 136, 152], [24, 40, 88, 104]))
EXTRA = [(12, 8, 0), (0, 4, 0), (24, 8, 0), (8, 12, 0),
         (0, 12, 12), (0, 20, 0), (16, 16, 0), (0, 28, 0)]
ROUTES = [(key, 0, hold, 0) for key, hold in THRUST] + [
    (key, *pattern) for pattern in EXTRA for key in (16, 32)]


def prepare(cache, folder):
    for path in (cache, folder):
        path.mkdir(parents=True, exist_ok=True)
    for game, item in ITEMS.items():
        rom = download(item, cache)
        if game == "galaxy":
            rom, _ = compatibility(rom)
        if game == "shooter":
            assert len(rom) == 45072 and not any(rom[40976:])
            rom = rom[:40976]
        assert sha256(rom).hexdigest() == item["tested"]
        (folder/(game+".nes")).write_bytes(rom)


def ship(frame):
    return next((y for y in range(240) if ABC[40] in frame[256*y+16:256*y+32]), None)


def passed(sample):
    assert 1 <= len(sample) <= 4
    for y in sample[:-1]:
        assert 0 <= y < 240
    if sample[-1] is None:
        return False
    assert len(sample) == 4 and 0 <= sample[-1] < 240
    y, after = sample[2:]
    return after > y if y < 120 else after < y


def flight(r, frames):
    ys = list(map(ship, frames))
    assert ys[0] == 129 + 2*r["case"]
    policy = r["policy"]
    cap = 23 if policy == "Detour" else 7
    first = backs = probes = cost = 0
    path = []
    for j, (depth, start, pick, trials) in enumerate(r["events"]):
        assert depth == len(path) < 50 and start == first
        stop = start + len(trials)
        assert stop <= cap
        probes += len(trials)
        cost += sum([0, 48, 60, 72, 76][len(t)] for t in trials)
        valid = list(map(passed, trials))
        assert not any(valid[:-1])
        if valid and valid[-1]:
            assert pick == stop - 1
        else:
            assert stop == cap
            if path and policy != "Nudge" and backs < 5:
                assert pick is None
                first = r["events"][path.pop()][2] + 1
                backs += 1
                cost += STEP
                continue
            assert pick == max(0, first-1)
        path.append(j)
        first = 0
    assert r["cost"] == cost and len(ys) == len(path)+1 and path == r["path"]
    keys = []
    for i, j in enumerate(path):
        _, start, pick, trials = r["events"][j]
        assert ys[i] is not None
        if pick >= start:
            assert ys[i+1] == trials[pick-start][0]
        button, wait, hold, reverse = ROUTES[pick]
        keys.extend([0]*wait + [button]*hold + [button ^ 48]*reverse + [0]*(STEP-wait-hold-reverse))
    assert r["inputs"] == keys
    assert len(keys) == 2400 or ys[-1] is None
    assert r["state"] in (1, 2, 64) and 1 <= r["duration"] <= len(keys)
    if r["state"] == 1:
        assert r["duration"] == 2400
    return dict(group="development" if r["case"] in OLD else "fresh", success=int(r["state"] == 1),
                probes=probes, rewinds=backs, extra=sum(r["events"][j][2] >= 7 for j in path))


def optimal(n, a=0, b=2):
    if n:
        yield from optimal(n-1, a, 3-a-b)
        yield [n, a, b]
        yield from optimal(n-1, 3-a-b, b)


def visible(frame, towers):
    # Disks use one 8-pixel sprite per size unit, in peg order. The NES
    # renders only the first eight sprites intersecting each scanline.
    colors = [36, 22, 39, 40, 42, 26, 28, 2]
    clipped = False
    for h in range(8):
        slots = 8
        row = (155-8*h)*256
        for peg, stack in enumerate(towers):
            if len(stack) <= h:
                continue
            disk = stack[h]
            left = row + 44 + 72*peg - 4*disk
            color = ABC[colors[disk-1]]
            width = min(slots, disk)
            slots -= width
            assert frame[left:left+8*width] == color*(8*width)
            assert color not in frame[left+8*width:left+8*disk]
            clipped |= width < disk
    return clipped


def hanoi(r, frames):
    n = r["case"]
    assert r["moves"] == list(optimal(n)) and len(frames) == 2**n+1
    assert r["state"] == (2 if n < 8 else 4) and r["lives"] == 3
    stacks = [list(range(n, 0, -1)), [], []]
    keys = [8]*5 + [0]*32
    times = [len(keys)]
    cursor = 0
    clipped = []
    assert not visible(frames[0], stacks)
    for i, (disk, a, b) in enumerate(r["moves"], 1):
        assert stacks[a].pop() == disk
        assert not stacks[b] or stacks[b][-1] > disk
        stacks[b].append(disk)
        for col in (a, b):
            keys += ([128 if col > cursor else 64]*2 + [0, 0])*abs(col-cursor) + [1, 1, 0, 0]
            cursor = col
        times.append(len(keys))
        # The last move of level eight already switches to the victory screen.
        if (n, i) != (8, 255) and visible(frames[i], stacks):
            clipped.append(i)
    assert keys + [0]*22 == r["inputs"] and times + [len(keys)+22] == r["times"]
    return dict(group="campaign", success=1, duration=len(keys)+22, transfers=len(r["moves"]),
                clipped=clipped)


def shooter(r, frames):
    x, y = GOALS[r["case"]-1]
    assert r["goal"] == [x, y]
    assert len(frames) == len(r["marks"]) == len(r["inputs"])+1 <= 141
    a, b = 88, 64
    for t, (frame, (pos, shot)) in enumerate(zip(frames, r["marks"])):
        pixels = [m.start() for m in re.finditer(ABC[38], frame)]
        assert pos == [min(p % 256 for p in pixels)+7, pixels[0]//256-4] == [a, b]
        p = frame.find(ABC[21])
        if t == len(frames)-1:
            assert p >= 0 and shot == [p % 256, p//256] == [x+7, y-7] and pos == r["goal"]
            assert r["missile"][0] == x and 0 <= r["missile"][1] < y
            break
        assert p == -1 and shot is None
        dx = (x > a) - (x < a)
        dy = (y > b) - (y < b)
        if r["policy"] == "Serial" and dx:
            dy = 0
        a, b = a+dx, b+dy
        fire = pos == r["goal"] or (r["policy"] == "Combo" and [a, b] == r["goal"])
        assert r["inputs"][t] == {-1: 64, 0: 0, 1: 128}[dx] + {-1: 16, 0: 0, 1: 32}[dy] + fire
    return dict(group="targets", success=1, duration=len(r["inputs"]), x=x, y=y)


def export(folder, log, out):
    for game, item in ITEMS.items():
        assert sha256((folder/(game+".nes")).read_bytes()).hexdigest() == item["tested"]
    games = {"galaxy": ([*OLD, *FRESH], ["Nudge", "Retry", "Detour"], flight),
             "hanoi": (range(1, 9), ["BFS"], hanoi),
             "shooter": (range(1, 33), ["Serial", "Diagonal", "Combo"], shooter)}
    tiles, runs, screens = {}, [], []
    with log.open() as f:
        for game, (cases, policies, verify) in games.items():
            for case, policy in product(cases, policies):
                r = json.loads(next(f))
                assert (r["game"], r["case"], r["policy"]) == (game, case, policy)
                frames = r.pop("pictures")
                r.update(verify(r, frames))
                screens.append([pack(picture(v, tiles)) for v in frames])
                runs.append(r)
        assert not f.read()
    baseline = b"".join(bytes(r["inputs"]) for r in runs if r["policy"] == "Nudge" and r["case"] in OLD)
    assert sha256(baseline).hexdigest() == "a976a0ed1e3b3e3d5679ddbd3bb672954e08281a1582c7f3ac93b9210caf028e"
    data = dict(format="detour/1", sources=ITEMS, routes=ROUTES, runs=runs)
    out.mkdir(parents=True, exist_ok=True)
    (out/"Detour.json").write_text(encode(data)+"\n")
    fields = ("game group case policy success state duration probes rewinds extra "
              "cost transfers lives x y").split()
    with (out/"Detour.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.DictWriter(f, fields, extrasaction="ignore")
        writer.writeheader()
        writer.writerows(runs)
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    colors = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(colors) == 64
    for r, screen in zip(runs, screens):
        r["pictures"] = screen
    packed = [re.sub(r"(.)\1{4,}", lambda m: "!%02x%s" % (len(m[0])-1, m[1]), tile) for tile in tiles]
    payload = encode(dict(data, colors=colors, tiles=packed)).replace("<", r"\u003c")
    (out/"Detour.html").write_text((HERE/"detour.html").read_text().replace("__DATA__", payload))
    print("Detour verified", len(runs), "runs", sum(map(len, screens)), "screens",
          sum(r.get("probes", 0) for r in runs), "probes")


if __name__ == "__main__":
    {"prepare": prepare, "export": export}[sys.argv[1]](*map(Path, sys.argv[2:]))
