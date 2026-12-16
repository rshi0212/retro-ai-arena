"""Infer local, reversible motion from matched NES video interventions."""
from hashlib import sha256
import json
from pathlib import Path
import re
import sys
from tempfile import TemporaryDirectory

from homebrew import HERE, PREFIX, compatibility, download, replay

AXES = {"vertical": (16, 32), "horizontal": (64, 128)}
TARGETS = (10, 15, 20)
# Allow a later entry point for menus and opening sequences.
STARTS = [PREFIX, PREFIX + [(8, 4), (0, 60), (0, 60)], [(0, 60)]*3 + [(1, 4), (0, 20)]]


def pulse(key, duration):
    return [(key, duration), (0, 30-duration)]


def infer(idle, negative, positive):
    points = [i for i, v in enumerate(idle) if negative[i] != v and positive[i] != v]
    if not 40 <= len(points) <= 1024:
        return None
    x, y = [i % 256 for i in points], [i // 256 for i in points]
    box = [min(x), min(y), max(x), max(y)]
    if max(box[2]-box[0], box[3]-box[1]) >= 48:
        return None
    return points, box


def locate(axis, template, idle, image):
    """Reject ambiguous peaks and never wrap at display edges."""
    points, box = template
    vertical = axis == "vertical"
    start, end, size, stride = (box[1], box[3], 240, 256) if vertical else (box[0], box[2], 256, 1)
    offsets = range(max(-110, -start), min(111, size-end))
    scores = sorted((sum(image[n+stride*d] == idle[n] for n in points), d) for d in offsets)
    score, offset = scores[-1]
    if score*5 < 4*len(points) or (score-scores[-2][0])*100 < 6*len(points):
        return None
    return offset


def estimate(target, shift):
    # Round to the closest positive number of frames, with a fixed budget.
    return min(18, max(1, (abs(target)*12 + abs(shift)//2)//abs(shift)))


def measure(axis, observe):
    idle = observe([(0, 30)])
    keys = AXES[axis]
    images = [observe(pulse(key, 18)) for key in keys]
    template = infer(idle, *images)
    if not template:
        return dict(reason="region")

    def position(frame):
        return locate(axis, template, idle, frame)

    shifts = [position(frame) for frame in images]
    result = dict(box=template[1], pixels=len(template[0]), shifts=shifts, reason="translation")
    if None in shifts or not (shifts[0] <= -4 and shifts[1] >= 4) or position(idle) != 0:
        return result
    checks = []
    result.update(checks=checks, reason="duration")
    for i, key in enumerate(keys):
        short, medium = [position(observe(pulse(key, t))) for t in (8, 12)]
        checks.append([short, medium])
        if None in (short, medium):
            return result
        sign = (-1, 1)[i]
        if not 0 < sign*short <= sign*medium < sign*shifts[i]:
            return result
    # Estimate speed before long presses can clip against the playfield.
    # A plateau followed by an exact two-step displacement suggests a grid.
    grid = all(x == y and z == 2*x for (x, y), z in zip(checks, shifts))
    if grid:
        if abs(checks[0][0]) != checks[1][0]:
            return result
        for i, k in enumerate(keys):
            if position(observe(pulse(k, 1))) != checks[i][0]:
                return result
    else:
        for (x, y), z in zip(checks, shifts):
            if x == y or abs(3*x-2*y) > 4 or abs(z)*2 > abs(y)*3+6:
                return result
    returns = [position(observe([(k, 8), (0, 3), (keys[1-i], 8), (0, 11)]))
               for i, k in enumerate(keys)]
    result.update(returns=returns, reason="reverse")
    if any(v is None or abs(v) > 2 for v in returns):
        return result
    # Freeze all predictions before measuring any target trials.
    plan = []
    for i, key in enumerate(keys):
        step = checks[i][1]
        for n, goal in enumerate(TARGETS, 1):
            target = n*step if grid else (-1, 1)[i]*goal
            hold = 2*n if grid else estimate(target, step)
            plan.append((key, target, hold))
    shots = []
    for key, goal, duration in plan:
        for policy, hold in [("fixed", 6), ("scaled", duration)]:
            taps = hold//2 if grid and policy == "scaled" else 1
            # All evaluation routes start three frames later than training.
            seq = [(0, 3)] + [(key, 2), (0, 4)]*(taps-1)
            seq += [(key, hold//taps), (0, 27-hold-4*(taps-1))]
            delta = position(observe(seq))
            shots.append(dict(policy=policy, key=key, target=goal, hold=hold, taps=taps, seq=seq,
                              displacement=delta, hit=delta is not None and abs(delta-goal) <= 2))
    return dict(result, reason="verified", kind="grid" if grid else "linear", shots=shots)


def study(host, rom, images):
    trials, attempts = [], []
    for start, prefix in enumerate(STARTS):
        cache = {}

        def observe(seq):
            assert sum(d for _, d in seq) == 30
            if tuple(seq) not in cache:
                steps = prefix + seq
                video, error = replay(host, rom, steps)
                if error:
                    raise RuntimeError(error)
                if replay(host, rom, steps) != (video, ""):
                    raise ValueError("unstable cold replay")
                cache[tuple(seq)] = video[-1]
                trials.append(dict(start=start, seq=seq, digest=sha256("".join(video).encode()).hexdigest()))
            return cache[tuple(seq)]

        found = False
        for axis in AXES:
            result = measure(axis, observe)
            attempts.append(dict(start=start, axis=axis, **result))
            if result["reason"] != "verified":
                continue
            found = True
            for t in result["shots"]:
                for name, seq in [("reference", [(0, 30)]), ("image", t["seq"])]:
                    frame = cache[tuple(seq)]
                    t[name] = images.setdefault(frame, len(images))
        if found:
            break
    return dict(attempts=attempts, trials=trials)


def run(host, cache, out):
    out.mkdir(parents=True, exist_ok=True)
    cache.mkdir(parents=True, exist_ok=True)
    games, images = [], {}
    for manifest in ["homebrew.json", "tracker.json"]:
        for item in json.loads((HERE/manifest).read_text()):
            raw = download(item, cache)
            with TemporaryDirectory() as tmp:
                rom = Path(tmp)/"test.nes"
                rom.write_bytes(raw)
                mode = "原版"
                _, error = replay(host, rom, PREFIX)
                if error:
                    copy, mode = compatibility(raw)
                    if copy is None:
                        games.append(dict(item, mode="未加载", error=error, attempts=[], trials=[]))
                        continue
                    rom.write_bytes(copy)
                record = study(host, rom, images)
                games.append(dict(item, mode=mode, **record))
                print(item["name"], [a["reason"] for a in record["attempts"]], flush=True)
    data = dict(format="tracker/1", starts=STARTS, games=games)
    (out/"Tracker.json").write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":"))+"\n")
    render(out, data, list(images))


def render(out, data, images):
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    data["colors"] = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(data["colors"]) == 64
    data["images"] = list(images)
    html = (HERE/"tracker.html").read_text().replace("__DATA__", json.dumps(data, ensure_ascii=False)
                                                    .replace("<", r"\u003c"))
    (out/"Tracker.html").write_text(html)


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
