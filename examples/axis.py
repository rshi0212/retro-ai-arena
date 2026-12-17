"""Recompute motion forecasts and all scores independently from Axis pixel traces."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

from drift import pack
from homebrew import HERE, compatibility, download
from maze import encode, picture

RACE = "fa416b09776339102f7eb35428efe64cb476062a"
GAMES = {
    "runner": ("Runner", [1], 104),
    "race": ("EDGERACE", [64, 128], 120),
    "flappy": ("Flappy NES", [1], 58),
    "falling": ("Falling", [64, 128], 60),
    "galaxy": ("Galaxy Patrol", [16, 32], 120),
    "tennis": ("8-Bit Table Tennis", [16, 32], 120),
    "pong": ("Pong", [16, 32], 120),
}
PROBES = [0, 1, 4, 8, 12, 16, 20, 24, 30, 36]
TIMES = [12, 18, 24, 30, 36]
PILOT = [1, 2, 3, 5, 8]
TEST = [4, 6, 7, 9, 10]
CHECKS = [2, 5, 10, 13, 18, 21, 26, 33]
POLICIES = ["Lookup", "Stop", "Release", "LeaveOneOut", "Axis", "Oracle"]


def sources():
    catalog = [g for file in ("homebrew.json", "tracker.json")
               for g in json.loads((HERE/file).read_text())]
    catalog.append(dict(name="EDGERACE", genre="竞速", license="CC0-1.0",
                        source=f"https://github.com/fuba/nes-race-danmaku/tree/{RACE}",
                        url=f"https://raw.githubusercontent.com/fuba/nes-race-danmaku/{RACE}/build/edgerace.nes",
                        sha256="301550acb587415f55eb153a5c3465e174beaab4cd9d22547e8ced31e02b2f12"))
    return {key: next(g for g in catalog if g["name"] == name) for key, (name, _, _) in GAMES.items()}


def prepare(cache, folder):
    for path in (cache, folder):
        path.mkdir(parents=True, exist_ok=True)
    for key, item in sources().items():
        rom = download(item, cache)
        if key in ("pong", "galaxy"):
            rom, _ = compatibility(rom)
            assert rom is not None
        (folder/(key+".nes")).write_bytes(rom)


def manifest(folder):
    items = sources()
    for key, item in items.items():
        tested = sha256((folder/(key+".nes")).read_bytes()).hexdigest()
        assert tested == {
            "galaxy": "b535718611012e19ce6199a85d716fae2d783072f4dfc0f481d288391ecbd8ba",
            "pong": "ce2f0caba6db20f6c58307f1537edba768fe6a21dc1c7fb934b40bee0b7c985c",
        }.get(key, item["sha256"])
        item["tested"] = tested
    return items


def traces(rows):
    full = rows[36]
    for h, row in rows.items():
        assert len(row) == 37 and all(0 <= p < 256 for p in row)
        assert row[:h+1] == full[:h+1]


def check_model(model):
    rows = dict(model["probes"])
    assert list(rows) == PROBES and len(model["probes"]) == len(PROBES)
    traces(rows)
    assert len(model["checks"]) == 2
    for group in model["checks"]:
        assert [h for h, p in group] == CHECKS
        for h, p in group:
            assert len(p) == 37 and p[:h+1] == group[-1][1][:h+1]
    idle, held = rows[0], rows[36]
    lag = next(i for i in range(37) if held[i] != idle[i])-1
    assert model["latency"] == lag >= 0
    for t, f in zip(TIMES, model["forecasts"], strict=True):
        anchors = {h: rows[h][t]-held[0] for h in PROBES if h < t}
        anchors[t] = held[t]-held[0]

        def interpolate(h, omit=False):
            if not omit and h in anchors:
                return anchors[h]
            a = max(k for k in anchors if k < h)
            b = min(k for k in anchors if k > h)
            v = ((b-h)*anchors[a] + (h-a)*anchors[b]) / (b-a)
            return (-1 if v < 0 else 1)*int(abs(v)+0.5)

        stop = [idle[t]-held[0]+held[min(h+lag, t)]-idle[min(h+lag, t)] for h in range(t+1)]
        release = [interpolate(h) for h in range(t+1)]
        loo = [sum(abs(pred(h)-anchors[h]) for h in anchors if 0 < h < t)
                  for pred in (stop.__getitem__, lambda h: interpolate(h, True))]
        errors = [sum((curve[h] - (p[t]-p[0]))**2 for group in model["checks"]
                      for h, p in group if h < t) for curve in (stop, release)]
        plans = []
        for i in range(1, 6):
            goal = int(anchors[t]*i/6)
            holds = [min(curve, key=lambda h: abs(curve[h]-goal))
                     for curve in (anchors, dict(enumerate(stop)), dict(enumerate(release)))]
            plans.append([goal, holds + [holds[1+int(b < a)] for a, b in (loo, errors)]])
        assert f == dict(t=t, errors=errors, sustained=stop, release=release, plans=plans, loo=loo)


def score(model, case):
    paths = case["paths"]
    assert len(paths) == 37
    traces(dict(enumerate(paths)))
    for f in model["forecasts"]:
        t = f["t"]
        for delta, holds in f["plans"]:
            target = paths[0][0]+delta
            errors = [abs(path[t]-target) for path in paths[:t+1]]
            oracle = errors.index(min(errors))
            for policy, h in zip(POLICIES, holds+[oracle], strict=True):
                # The first two pilot starts are reused for calibration.
                # Never score calibrated Axis on the pilot set.
                if case["delay"] in PILOT and policy == "Axis":
                    continue
                yield dict(group="test" if case["delay"] in TEST else "pilot", game=model["game"],
                           button=model["key"], delay=case["delay"],
                           deadline=t, target=target, policy=policy, hold=h, position=paths[h][t],
                           error=errors[h], excess=errors[h]-errors[oracle], hit=int(errors[h] <= 2))


def check_frame(game, frame, position):
    # Re-read the real screen for every exported hold and deadline.
    left, right, top, bottom, palette = {
        "runner": (14, 36, 12, 129, [48]), "race": (40, 220, 200, 220, [49]),
        "flappy": (40, 100, 0, 208, [7]), "falling": (0, 256, 48, 108, [8]),
        "galaxy": (12, 32, 10, 230, [23, 40]), "tennis": (0, 8, 32, 224, [18, 34, 50]),
        "pong": (10, 14, 16, 222, [0, 16, 48]),
    }[game]
    chars = {"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"[i] for i in palette}
    coords = [x if game in ("race", "falling") else y for y in range(top, bottom)
              for x in range(left, right) if frame[y*256+x] in chars]
    assert position == (min(coords) if game == "runner" else (min(coords)+max(coords)+1)//2)


def export(folder, log, out):
    items = manifest(folder)
    models, rows, screens, tiles = [], [], [], {}
    with log.open() as f:
        for key, (_, buttons, warmup) in GAMES.items():
            for button in buttons:
                m = json.loads(next(f))
                assert (m["game"], m["key"], m["warmup"]) == (key, button, warmup)
                assert m["horizontal"] == (button in (64, 128))
                check_model(m)
                models.append(m)
                m["pilot"], m["tests"] = [], []
                for delay in PILOT+TEST:
                    case = json.loads(next(f))
                    assert case["delay"] == delay
                    if delay in (1, 2):
                        for h, p in m["checks"][delay-1]:
                            assert case["paths"][h] == p
                    rows.extend(score(m, case))
                    frames = case.pop("pictures")
                    assert len(frames) == 37
                    if delay == TEST[0]:
                        shots = []
                        for h, group in enumerate(frames):
                            shots.append([])
                            for t, frame in zip([t for t in TIMES if h <= t], group, strict=True):
                                check_frame(key, frame, case["paths"][h][t])
                                shots[-1].append(pack(picture(frame, tiles)))
                        screens.append(shots)
                    else:
                        assert not any(frames)
                    m["tests" if delay in TEST else "pilot"].append(case)
        assert not f.read()
    out.mkdir(parents=True, exist_ok=True)
    data = dict(format="axis/1", sources=items, models=models, policies=POLICIES, tolerance=2)
    (out/"Axis.json").write_text(encode(data)+"\n")
    with (out/"Axis.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.DictWriter(f, rows[0].keys())
        writer.writeheader()
        writer.writerows(rows)
    for model in models:
        del model["pilot"]
    tests = [x for x in rows if x["group"] == "test"]
    for policy in POLICIES:
        r = [x for x in tests if x["policy"] == policy]
        print(policy, len(r), sum(x["hit"] for x in r), sum(x["error"] for x in r))
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    colors = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(colors) == 64
    packed = [re.sub(r"(.)\1{4,}", lambda m: "!%02x%s" % (len(m[0])-1, m[1]), tile) for tile in tiles]
    payload = encode(dict(data, colors=colors, tiles=packed, pictures=screens)).replace("<", r"\u003c")
    (out/"Axis.html").write_text((HERE/"axis.html").read_text().replace("__DATA__", payload))
    print("Axis verified", len(items), "games", len(models), "models",
          len(tests)//len(POLICIES), "targets", sum(len(g) for s in screens for g in s), "screens")


if __name__ == "__main__":
    {"prepare": prepare, "export": export}[sys.argv[1]](*map(Path, sys.argv[2:]))
