"""Exercise the matcher, reject ambiguity and audit the offline evidence."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/"examples"))
from compass import choose_routes, evaluate, infer, locate


def scene(*positions):
    pixels = bytearray(b"A"*61440)
    for x, y in positions:
        for row in range(8):
            i = x+(y+row)*256
            pixels[i:i+8] = b"BCDEFBCG"
    return pixels.decode()


def synthetic():
    idle = scene((0, 0))
    corner = infer(idle, scene((0, 20)), scene((14, 0)))
    assert [m["vector"] for m in corner["moves"]] == [[0, 20], [14, 0]]
    assert not infer(idle, scene((0, 20)), scene((0, 20)))
    assert not infer(idle, scene((0, 20)), idle)
    assert not infer(idle, scene((0, 20), (0, 40)), scene((14, 0)))
    template = ([(i, c) for i, c in enumerate(idle) if c != "A"], [0, 0, 7, 7])
    twins = scene((0, 40), (248, 40))
    assert locate(template, twins) is None
    assert locate(template, twins, 0) == [0, 40]
    assert locate(template, scene((248, 232))) == [248, 232]
    assert locate(template, scene()) is None
    routes = [dict(goal=[0, 8], delta=None), dict(goal=[0, 16], delta=[0, 8])]
    assert [c["route"] for c in choose_routes(routes)] == [0, 1]


def check_route(r, trials, images):
    t = next(t for t in trials if t["time"] == r["time"] and set(r["keys"]) <= set(t["keys"]))
    moves = dict(zip(t["keys"], [m["vector"] for m in t["estimate"]["moves"]]))
    assert [sum(moves[key][i] for key in r["keys"]) for i in range(2)] == r["goal"]
    assert r["box"] == t["estimate"]["box"]
    x, y = r["box"][:2]
    idle, a, b = [images[i] for i in t["images"][0]]
    points = [(p-x-256*y, c) for p, c in enumerate(idle) if a[p] != c and b[p] != c]
    template = (points, r["box"])
    for obs in [r, *([r["test"]] if "test" in r else [])]:
        for i, field in enumerate(["origin", "end"]):
            frame = images[obs["images"][i]]
            pos = locate(template, frame)
            assert pos == obs["full"][i]
            if pos is None and r["fixed"] is not None:
                pos = locate(template, frame, r["fixed"])
            assert pos == obs[field]


def audit(folder):
    data = json.loads((folder/"Compass.json").read_text())
    html = (folder/"Compass.html").read_text()
    payload = json.loads(re.search(r'id="compass" type="application/json">(.*?)</script>', html)[1])
    images = payload.pop("images")
    assert len(payload.pop("colors")) == 64 and payload == data
    assert all(re.fullmatch("[A-Za-z0-9+/]{61440}", f) for f in images)
    routes, goals, trials = [], [], []
    for g in data["games"]:
        for a in g["attempts"]:
            for t in a["trials"]:
                trials.append(t)
                for i, name in enumerate(["estimate", "observed"]):
                    samples = [images[n] for n in t["images"][i]]
                    for key, frame in zip([0, *t["keys"]], samples, strict=True):
                        assert sha256(frame.encode()).hexdigest() == a["digests"][i][str(key)][int(t["time"]==30)]
                    assert infer(*samples) == t[name]
                assert evaluate(t, t["observed"]) == t["hit"]
            for r in a.get("routes", []):
                check_route(r, a["trials"], images)
                routes.append(r)
                for obs in [r, *([r["test"]] if "test" in r else [])]:
                    start, end = obs["origin"], obs["end"]
                    assert obs["delta"] == ([x-y for x, y in zip(end, start)] if start and end else None)
                assert hit(r["goal"], r["delta"]) == r["hit"]
            for c in a.get("choices", []):
                goals.append(c)
                r = a["routes"][c["route"]]
                assert hit(c["target"], r["test"]["delta"]) == c["hit"]
    assert len(data["games"]) == 21 and len(trials) == 20 and all(t["hit"] for t in trials)
    assert len(routes) == 52 and len(goals) == 76
    for name, records in [("Compass", routes), ("Goals", goals)]:
        with (folder/(name+".csv")).open(encoding="utf-8-sig") as f:
            assert [int(row["hit"]) for row in csv.DictReader(f)] == [int(r["hit"]) for r in records]
    print("Compass verified", len(trials), "pairs", len(routes), "routes", len(goals), "policy trials")


def hit(target, actual):
    return actual is not None and abs(target[0]-actual[0])+abs(target[1]-actual[1]) <= 2


if __name__ == "__main__":
    synthetic()
    audit(Path(sys.argv[1]))
