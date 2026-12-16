"""Find a common movable patch without assuming opposite controls or a free axis."""
import csv
from hashlib import sha256
from itertools import combinations
import json
from pathlib import Path
import re
import sys
from tempfile import TemporaryDirectory

from homebrew import HERE, compatibility, download, replay
from tracker import STARTS

BUTTONS = (16, 32, 64, 128)
TIMES = (8, 30)


def match(idle, image, points, box):
    """Search both axes. Count a match only where the destination also changed."""
    scores = []
    for axis, size, stride in [(0, 256, 1), (1, 240, 256)]:
        for delta in range(max(-96, -box[axis]), min(97, size-box[axis+2])):
            if abs(delta) < 4:
                continue
            offset = delta*stride
            count = sum(image[p+offset] == idle[p] != idle[p+offset] for p in points)
            scores.append((count, axis, delta))
    scores.sort(reverse=True)
    best, axis, delta = scores[0]
    margin = best-scores[1][0]
    if best*100 < 65*len(points) or margin*100 < 6*len(points):
        return None
    return dict(vector=[0, delta] if axis else [delta, 0], matched=best, margin=margin)


def infer(idle, a, b):
    points = [p for p, color in enumerate(idle) if a[p] != color and b[p] != color]
    if not 20 <= len(points) <= 1024:
        return None
    x = [p % 256 for p in points]
    box = [min(x), points[0]//256, max(x), points[-1]//256]
    if max(box[2]-box[0], box[3]-box[1]) >= 48:
        return None
    moves = [match(idle, frame, points, box) for frame in (a, b)]
    if None in moves or moves[0]["vector"] == moves[1]["vector"]:
        return None
    return dict(box=box, pixels=len(points), moves=moves)


def probe(host, rom, prefix, delay):
    views = {}
    for key in (0, *BUTTONS):
        seq = prefix + ([(0, delay)] if delay else []) + [(key, 8), (key, 10), (0, 12)]
        frames, error = replay(host, rom, seq)
        if error or replay(host, rom, seq) != (frames, ""):
            raise ValueError(error or "unstable cold replay")
        views[key] = {8: frames[-3], 30: frames[-1]}
    return views


def frames(views, keys, t):
    return [views[k][t] for k in (0, *keys)]


def plan(views):
    found = []
    for keys in combinations(BUTTONS, 2):
        for t in TIMES:
            estimate = infer(*frames(views, keys, t))
            if estimate:
                found.append(dict(keys=keys, time=t, estimate=estimate))
    return found


def evaluate(trial, observed):
    expected = trial["estimate"]
    if not observed:
        return False
    return (max(abs(a-b) for a, b in zip(expected["box"], observed["box"])) <= 4
            and all(sum(abs(a-b) for a, b in zip(m["vector"], n["vector"])) <= 2
                    for m, n in zip(expected["moves"], observed["moves"])))


def locate(template, image, fixed=None):
    """Count matching pixels at all valid origins with bit-parallel addition."""
    points, box = template
    width, height = box[2]-box[0]+1, box[3]-box[1]+1
    valid = sum(((1 << (257-width))-1) << (y*256) for y in range(241-height))
    if fixed is not None:
        lo, hi = max(0, box[fixed]-4), box[fixed]+4
        if fixed == 0:
            valid &= sum(((1 << (hi-lo+1))-1) << (y*256+lo) for y in range(240))
        else:
            valid &= ((1 << ((hi-lo+1)*256))-1) << (lo*256)
    masks = {}
    planes = []
    for offset, color in points:
        if color not in masks:
            bits = bytearray(7680)
            for i, pixel in enumerate(image):
                if pixel == color:
                    bits[i//8] |= 1 << (i % 8)
            masks[color] = int.from_bytes(bits, "little")
        carry = (masks[color] >> offset) & valid
        for i, plane in enumerate(planes):
            planes[i], carry = plane ^ carry, plane & carry
            if not carry:
                break
        if carry:
            planes.append(carry)

    def peak(candidates):
        score = 0
        for plane in reversed(planes):
            better = candidates & plane
            score = score*2 + bool(better)
            if better:
                candidates = better
        return score, candidates.bit_length()-1

    best, pos = peak(valid)
    runner, _ = peak(valid ^ (1 << pos))
    if best*100 < 65*len(points) or (best-runner)*100 < 6*len(points):
        return None
    return [pos % 256, pos//256]


def distance(a, b):
    return sum(abs(x-y) for x, y in zip(a, b))


def choose_routes(routes):
    """Compare additive planning and measured two-step lookup on the same goals."""
    goals = sorted({tuple(r["delta"]) for r in routes if r["delta"] and r["delta"] != [0, 0]})
    plans = []
    for goal in goals:
        for policy, field in [("sum", "goal"), ("memory", "delta")]:
            options = [i for i, r in enumerate(routes) if r[field] is not None]
            index = min(options, key=lambda i: distance(routes[i][field], goal))
            plans.append(dict(target=goal, policy=policy, route=index))
    return plans


def compose(host, rom, prefix, train, trials, images):
    """Freeze sums before executing any two-action sequence. Prefer settled views."""
    t = max(r["time"] for r in trials)
    plans = {}
    for trial in trials:
        if trial["time"] != t:
            continue
        result = trial["estimate"]
        box = result["box"]
        idle, a, b = frames(train, trial["keys"], t)
        points = [(p-box[0]-256*box[1], c) for p, c in enumerate(idle) if a[p] != c and b[p] != c]
        moves = {k: m["vector"] for k, m in zip(trial["keys"], result["moves"])}
        fixed = next((i for i in range(2) if all(v[i] == 0 for v in moves.values())), None)
        for first in moves:
            for second in moves:
                goal = [x+y for x, y in zip(moves[first], moves[second])]
                plans.setdefault((first, second), ((points, box), goal, fixed))

    def execute(keys, delay):
        seq = prefix + [(0, delay)]
        for key in keys:
            seq += [(key, 8)] if t == 8 else [(key, 18), (0, 12)]
        video, error = replay(host, rom, seq)
        if error or replay(host, rom, seq) != (video, ""):
            raise ValueError(error or "unstable route")
        return video[-1]

    def measure(keys, delay, reference):
        template, goal, fixed = plans[keys]
        image = execute(keys, delay)
        full = [locate(template, f) for f in (reference, image)]
        origin, end = [pos if pos is not None or fixed is None else locate(template, f, fixed)
                       for pos, f in zip(full, (reference, image))]
        delta = [b-a for a, b in zip(origin, end)] if origin and end else None
        return dict(full=full, origin=origin, end=end, delta=delta,
                    images=[images.setdefault(f, len(images)) for f in (reference, image)])

    reference = execute((0, 0), 4)
    routes = []
    for keys, (template, goal, fixed) in plans.items():
        result = measure(keys, 4, reference)
        hit = result["delta"] is not None and distance(goal, result["delta"]) <= 2
        routes.append(dict(keys=keys, time=t, goal=goal, fixed=fixed, box=template[1], hit=hit, **result))
    choices = choose_routes(routes)
    if choices:
        test = execute((0, 0), 9)
        for choice in choices:
            r = routes[choice["route"]]
            if "test" not in r:
                r["test"] = measure(r["keys"], 9, test)
            actual = r["test"]["delta"]
            choice["hit"] = actual is not None and distance(choice["target"], actual) <= 2
    return routes, choices


def study(host, rom, images):
    attempts = []
    for start, prefix in enumerate(STARTS):
        train = probe(host, rom, prefix, 0)
        trials = plan(train)
        attempt = dict(start=start, trials=trials, digests=[])
        attempts.append(attempt)
        for delay in (0, 4):
            views = train if delay == 0 else probe(host, rom, prefix, delay)
            attempt["digests"].append({str(k): [sha256(f.encode()).hexdigest() for f in v.values()]
                                       for k, v in views.items()})
            for trial in trials:
                samples = frames(views, trial["keys"], trial["time"])
                trial.setdefault("images", []).append([images.setdefault(f, len(images)) for f in samples])
                if delay:
                    trial["observed"] = infer(*samples)
                    trial["hit"] = evaluate(trial, trial["observed"])
            if not trials:
                break
        if trials:
            attempt["routes"], attempt["choices"] = compose(host, rom, prefix, train, trials, images)
            break
    return attempts


def run(host, cache, out):
    out.mkdir(exist_ok=True, parents=True)
    cache.mkdir(exist_ok=True, parents=True)
    games, images = [], {}
    for manifest in ("homebrew.json", "tracker.json"):
        for item in json.loads((HERE/manifest).read_text()):
            raw = download(item, cache)
            with TemporaryDirectory() as tmp:
                rom = Path(tmp)/"test.nes"
                rom.write_bytes(raw)
                mode = "原版"
                _, error = replay(host, rom, STARTS[0])
                if error:
                    raw, mode = compatibility(raw)
                    if raw is None:
                        games.append(dict(item, mode="未加载", attempts=[], error=error))
                        continue
                    rom.write_bytes(raw)
                attempts = study(host, rom, images)
                games.append(dict(item, mode=mode, tested=sha256(raw).hexdigest(), attempts=attempts))
                print(item["name"], [(t["keys"], t["time"], t["hit"]) for t in attempts[-1]["trials"]], flush=True)
    data = dict(format="compass/1", starts=STARTS, games=games)
    export(out, data, images)


def export(out, data, images):
    (out/"Compass.json").write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":"))+"\n")
    with (out/"Compass.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["game", "genre", "frames_per_action", "first", "second", "goal_x", "goal_y",
                         "observed_x", "observed_y", "hit"])
        for game in data["games"]:
            for attempt in game["attempts"]:
                for r in attempt.get("routes", []):
                    writer.writerow([game["name"], game["genre"], r["time"], *r["keys"], *r["goal"],
                                     *(r["delta"] or ["", ""]), int(r["hit"])])
    with (out/"Goals.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["game", "target_x", "target_y", "policy", "first", "second",
                         "observed_x", "observed_y", "hit"])
        for game in data["games"]:
            for attempt in game["attempts"]:
                for c in attempt.get("choices", []):
                    r = attempt["routes"][c["route"]]
                    writer.writerow([game["name"], *c["target"], c["policy"], *r["keys"],
                                     *(r["test"]["delta"] or ["", ""]), int(c["hit"])])
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    colors = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(colors) == 64
    payload = json.dumps(dict(data, colors=colors, images=list(images)), ensure_ascii=False)
    html = (HERE/"compass.html").read_text().replace("__DATA__", payload.replace("<", r"\u003c"))
    (out/"Compass.html").write_text(html)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
