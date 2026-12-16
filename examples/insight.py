"""Audit visual puzzle runs and pack the offline inspection table."""
from collections import Counter
import csv
from hashlib import sha256
from itertools import permutations, product
import json
from pathlib import Path
import re
import sys

from homebrew import HERE, download
from maze import encode, picture

SIZES = [10, 20, 36, 52, 72]
DELAYS = [0, 1, 7, 12, 24, 48]


def sources():
    result = {}
    for key, name, file in [("code", "CodeMaster", "tracker"), ("cards", "Concentration Room", "homebrew")]:
        result[key], = [g for g in json.loads((HERE/(file+".json")).read_text()) if g["name"] == name]
    return result


def prepare(cache, folder):
    for path in (cache, folder):
        path.mkdir(parents=True, exist_ok=True)
    for key, item in sources().items():
        (folder/(key+".nes")).write_bytes(download(item, cache))


def verify_code(r, frames):
    pool = list(product(range(8), repeat=4) if r["hard"] else permutations(range(8), 4))
    assert 1 <= len(frames) == len(r["turns"]) <= 10
    time = 468 if r["challenge"] else 428+r["delay"]
    for i, (t, f) in enumerate(zip(r["turns"], frames)):
        guess = tuple(t["guess"])
        assert guess in pool and len(pool) == t["before"]
        if i == 0:
            assert guess == (0, 1, 2, 3)
        elif not r["partition"]:
            assert guess == pool[0]
        time += 224+18+6*sum(min(k+1, 8-k) for k in guess)
        assert t["time"] == time
        time += 56
        lights = [f[(33+32*(i % 5)+y)*256+107+128*(i//5)+x] for x, y in product([0, 8], repeat=2)]
        assert set(lights) <= set("Fpo")
        assert (lights.count("p"), lights.count("o")) == (t["exact"], t["misplaced"])
        counts = Counter(guess)
        pool = [s for s in pool if sum(a == b for a, b in zip(guess, s)) == t["exact"]
                and sum((counts & Counter(s)).values()) == t["exact"]+t["misplaced"]]
        assert pool and len(pool) == t["after"]
        if r["challenge"]:
            assert tuple(r["challenge"]) in pool
    assert r["win"] == (t["exact"] == 4) and (r["win"] or len(frames) == 10)
    assert r["frames"] == t["time"]


def verify_cards(r, frames):
    assert len(frames) == len(r["turns"])*2+1
    score, left = 20*(1+SIZES.index(r["size"])), r["size"]
    seen, removed, faces = {}, set(), {}
    last = 0
    for n, t in enumerate(r["turns"]):
        i, j = t["slots"]
        assert last < t["first"] < t["second"]
        last = t["second"]+98
        assert i != j and not removed.intersection([i, j])
        observed = []
        for slot, f in zip([i, j], frames[2*n:2*n+2]):
            assert 0 <= slot < 72
            pos = (20+24*(slot % 8))*256+24+24*(slot//8)
            face = "".join(f[k:k+16] for k in range(pos, pos+4096, 256))
            label = faces.setdefault(face, len(faces)+1)
            assert seen.get(slot, label) == label
            observed.append(label)
        other = next((k for k, v in seen.items() if k != i and v == observed[0]), None)
        assert j == (other if r["immediate"] and other is not None else t["planned"])
        assert t["pair"] == (observed[0] == observed[1])
        if t["pair"]:
            left -= 2
            removed.update([i, j])
            seen.pop(i, None)
            seen.pop(j, None)
        else:
            score -= 1
            seen.update(zip([i, j], observed))
        assert (left, score) == (t["left"], t["score"])
        t["faces"] = observed
    assert not seen and not left and 2*len(faces) == r["size"] and score > 0
    assert r["frames"] == last


def export(folder, log, out):
    out.mkdir(parents=True, exist_ok=True)
    manifest = sources()
    for key, item in manifest.items():
        assert sha256((folder/(key+".nes")).read_bytes()).hexdigest() == item["sha256"]
    models, runs, tiles, screens, rows = [], [], {}, [], []
    with log.open() as f:
        for line in f:
            r = json.loads(line)
            if r["game"] == "model":
                assert sum(r["hist"]) == (4096 if r["hard"] else 1680) and len(r["hist"]) == 11
                models.append(r)
                continue
            frames = r.pop("pictures")
            assert all(len(keys) == 2 and d > 0 for keys, d in r["inputs"])
            assert sum(d for _, d in r["inputs"]) == r["frames"]
            if r["game"] == "code":
                verify_code(r, frames)
                mode = "challenge" if r["challenge"] else "hard" if r["hard"] else "normal"
                case = "".join(map(str, r["challenge"])) if r["challenge"] else r["delay"]
                policy = "partition" if r["partition"] else "first"
                win = r["win"]
                score = ""
            else:
                assert r["game"] == "cards"
                verify_cards(r, frames)
                mode, case = "solitaire", r["size"]
                policy = "immediate" if r["immediate"] else "planned"
                win, score = True, r["turns"][-1]["score"]
            rows.append([r["game"], mode, case, policy, int(win), len(r["turns"]), score, r["frames"]])
            runs.append(r)
            screens.append([picture(frame, tiles) for frame in frames])
    flags = [False, True]
    assert [(m["hard"], m["partition"]) for m in models] == list(product(flags, flags))
    assert [(r["size"], r["immediate"]) for r in runs if r["game"] == "cards"] == list(product(SIZES, flags))
    regular = [r for r in runs if r["game"] == "code" and not r["challenge"]]
    assert [(r["hard"], r["delay"], r["partition"]) for r in regular] == list(product(flags, DELAYS, flags))
    challenges = [r for r in runs if r["game"] == "code" and r["challenge"]]
    assert len(challenges) == 2*models[2]["hist"][10] == 4
    assert all(r["win"] == r["partition"] for r in challenges)
    data = dict(format="insight/1", sources=manifest, models=models, runs=runs)
    (out/"Insight.json").write_text(encode(data)+"\n")
    with (out/"Insight.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["game", "mode", "case", "policy", "win", "turns", "score", "frames"])
        writer.writerows(rows)
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    colors = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(colors) == 64
    for r, screen in zip(runs, screens):
        del r["inputs"]
        r["pictures"] = screen
    payload = encode(dict(data, colors=colors, tiles=list(tiles))).replace("<", r"\u003c")
    (out/"Insight.html").write_text((HERE/"insight.html").read_text().replace("__DATA__", payload))
    print("Insight verified", len(runs), "cold replays", sum(map(len, screens)), "screens")


if __name__ == "__main__":
    {"prepare": prepare, "export": export}[sys.argv[1]](*map(Path, sys.argv[2:]))
