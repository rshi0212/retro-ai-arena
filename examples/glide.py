"""Check motion fits, predictions and replay evidence, then pack Glide offline."""
import csv
from hashlib import sha256
from itertools import product
import json
from pathlib import Path
import re
import sys

from drift import pack, sources
from homebrew import HERE, download
from maze import encode, picture

DEV = [0, 1, 7, 12, 24, 48, 3, 19, 53]
TEST = list(range(64, 128))
POLICIES = ["Drift", "Mean", "Fitted", "Glide"]
RULES = [0, 5, 4, 3]
LIMIT = 2400


def prepare(cache, rom):
    for path in (cache, rom.parent):
        path.mkdir(parents=True, exist_ok=True)
    rom.write_bytes(download(sources()["flappy"], cache))


def check_probe(p):
    assert p["kind"] == "probe" and p["tap"] == 60 and len(p["rows"]) == 73
    g, fall, flap, offset = p["model"]
    assert 0 < g <= 256 and fall >= 0 > flap and 0 <= offset < 256
    for i, y in enumerate(p["rows"]):
        a = min(31, i)
        b = i-a
        assert y == p["rows"][0] + (offset + a*(fall+a*g) + b*(flap+b*g))//256


def verify(r, models):
    rows = r["observed"]
    stop = LIMIT if r["end"] is None else r["end"]
    assert 0 < stop <= LIMIT and len(rows) == (stop+1)//2
    assert all(0 <= y < 208 for y in rows)
    assert r["scores"] == list(range(230, stop+1, 256))
    assert sorted(set(r["taps"])) == r["taps"]
    assert all(t in range(0, LIMIT, 2) for t in r["taps"])
    r.update(duration=stop, score=len(r["scores"]), presses=sum(t < stop for t in r["taps"]),
             predictions=0, error_pixels=0)
    pred = r["predicted"]
    assert len(pred) == len(rows)-1
    if r["policy"] == "Drift":
        assert r["model"] is None and all(v is None for v in pred)
        return

    def residual(model):
        g, fall, _, offset = model
        return sum(abs(rows[0]+(offset+i*(fall+i*g))//256-y) for i, y in enumerate(rows[:12]))

    mean = [sum(pair)//2 for pair in zip(*models)]
    expected = mean if r["policy"] == "Mean" else min(models, key=residual)
    assert r["model"] == expected and pred[:11] == [None]*11
    assert all(t >= 22 for t in r["taps"])
    # Independently propagate lower and upper bounds on the latent height.
    g, v, flap, _ = expected
    base = rows[0]*256 + 11*(v+11*g)
    v += 22*g
    lo, hi = base, base+255
    taps = set(r["taps"])
    for i in range(11, len(pred)):
        row = rows[i]*256
        lo, hi = max(lo, row), min(hi, row+255)
        if lo > hi:
            lo, hi = row, row+255
        lo += v+g
        hi += v+g
        v = flap if 2*i in taps else v+2*g
        assert pred[i] == (lo+hi)//512
        r["error_pixels"] += abs(rows[i+1]-pred[i])
        r["predictions"] += 1


def check_images(r, frames):
    interval = 12 if r["delay"] in (19, 24) else 48 if r["delay"] in DEV else 64
    assert [s["t"] for s in r["samples"]] == list(range(0, r["duration"], interval))
    for s, frame in zip(r["samples"], frames, strict=True):
        top, bottom = frame.find("H")//256, frame.rfind("H")//256
        assert top >= 0 and (top+bottom+1)//2 == r["observed"][s["t"]//2]
        x, y = s["target"]
        assert (x == 256 and y == 96) or (38 <= x < 256 and y in range(32, 153, 8))


def export(rom, log, out):
    source = sources()["flappy"]
    assert sha256(rom.read_bytes()).hexdigest() == source["sha256"]
    tiles, runs, screens, trials = {}, [], [], {}
    with log.open() as f:
        probes = [json.loads(next(f)) for _ in range(2)]
        assert [p["delay"] for p in probes] == [0, 1]
        for p in probes:
            check_probe(p)
        models = [p["model"] for p in probes]
        for case in product(DEV, RULES):
            r = json.loads(next(f))
            assert r["policy"] == "Trial" and (r["delay"], r["climb"]) == case
            assert not r.pop("pictures") and not r.pop("samples")
            verify(r, models)
            trials[case] = r
        choice = json.loads(next(f))
        eligible = [rule for rule in RULES if all(trials[d, 0]["duration"] < LIMIT or
                    trials[d, rule]["duration"] == LIMIT for d in DEV)]
        climb = max(eligible, key=lambda rule: sum(trials[d, rule]["duration"] for d in DEV))
        assert choice == dict(kind="selection", climb=climb, dev=DEV, rules=RULES, limit=LIMIT)
        for delay, policy in product(DEV+TEST, POLICIES):
            r = json.loads(next(f))
            assert (r["delay"], r["policy"]) == (delay, policy)
            assert r["climb"] == (climb if policy in ("Mean", "Glide") else 0)
            verify(r, models)
            if delay in DEV and policy in ("Fitted", "Glide"):
                trial = trials[delay, r["climb"]]
                assert all(r[k] == trial[k] for k in ("observed", "taps", "predicted", "end", "scores"))
            frames = r.pop("pictures")
            check_images(r, frames)
            screens.append([pack(picture(frame, tiles)) for frame in frames])
            runs.append(r)
        assert not f.read()
    assert [(r["delay"], r["end"]) for r in runs if r["policy"] == "Drift"
            and r["delay"] in DEV and r["end"]] == [(24, 694), (19, 1205)]
    out.mkdir(parents=True, exist_ok=True)
    data = dict(format="glide/1", source=source, probes=probes, selection=choice,
                trials=list(trials.values()), runs=runs)
    (out/"Glide.json").write_text(encode(data)+"\n")
    fields = "set delay policy climb duration end score presses error_pixels predictions".split()
    with (out/"Glide.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.DictWriter(f, fields, extrasaction="ignore")
        writer.writeheader()
        for r in list(trials.values())+runs:
            group = "trial" if r["policy"] == "Trial" else "dev" if r["delay"] in DEV else "test"
            writer.writerow(dict(r, set=group))
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    colors = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(colors) == 64
    for r, screen in zip(runs, screens):
        r["pictures"] = screen
    data["trials"] = [[trials[d, rule]["duration"] for rule in RULES] for d in DEV]
    packed = [re.sub(r"(.)\1{4,}", lambda m: "!%02x%s" % (len(m[0])-1, m[1]), tile) for tile in tiles]
    payload = encode(dict(data, colors=colors, tiles=packed)).replace("<", r"\u003c")
    (out/"Glide.html").write_text((HERE/"glide.html").read_text().replace("__DATA__", payload))
    print("Glide verified", len(probes), "probes", len(trials), "trials", len(runs),
          "flights", sum(map(len, screens)), "screens")


if __name__ == "__main__":
    {"prepare": prepare, "export": export}[sys.argv[1]](*map(Path, sys.argv[2:]))
