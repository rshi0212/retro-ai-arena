"""Cross-check visual transfer against the exact Beacon baseline and save paired results."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import sys

from stride import split

GAMES = ["Weave", "Tempo", "Pulse"]
STYLES = ["original", "shift", "palette", "layout", "mixed", "damaged"]
MODES = ["exact", "regions"]


def arm(raw, full, frames, points):
    probes, logical, checks = raw
    assert 37 < probes <= full and logical <= frames and checks
    assert all(0 <= c[2] <= points and c[1] <= probes for c in checks)
    assert all(a[1] < b[1] and a[2] < points for a, b in zip(checks, checks[1:]))
    correct = None
    if checks[-1][2] == points:
        assert probes == checks[-1][1]
        correct = checks[-1][3]
    else:
        assert (probes, logical) == (full, frames)
    return dict(probes=probes, frames=logical, visual_frames=sum(c[0] + 2 for c in checks),
                correct=correct, checks=checks)


def parse(log, source):
    beacon = json.loads((source / "Beacon.json").read_text(encoding="utf-8"))
    template = (source / "Beacon-goal.json").read_bytes()
    assert sha256(template).hexdigest() == beacon["template_sha256"]
    assert len(json.loads(template)[2]) == beacon["points"] == 101
    old = {r["id"]: r["visual"] for r in beacon["cases"]}
    train = split()
    assert train == beacon["train"]
    cases = []
    for line in log.splitlines():
        if not line.startswith("Regions case "):
            continue
        game, seed, full, frames, pairs, decoy = json.loads(line.removeprefix("Regions case "))
        assert [p[0] for p in pairs] == STYLES
        assert (decoy is not None) == (game == "Weave" and seed >= 128)
        styles = {}
        for name, *runs in pairs:
            styles[name] = {m: arm(r, full, frames, beacon["points"])
                            for m, r in zip(MODES, runs, strict=True)}
        # The damaged run must finish the map. Every other search must
        # check the same routes at the same probes up to its first match.
        control = styles["damaged"]["regions"]
        assert control["correct"] is None
        path = [(n, at, ok) for n, at, _, ok in control["checks"]]
        assert sum(ok for _, _, ok in path) == 1
        for pair in styles.values():
            for run in pair.values():
                checks = run["checks"]
                assert [(n, at, ok) for n, at, _, ok in checks] == path[:len(checks)]
                assert run["correct"] is not None or len(checks) == len(path)
        if game == "Weave":
            assert styles["original"]["exact"] == old[seed]
        cases.append(dict(game=game, id=seed, full=full, frames=frames, styles=styles, decoy=decoy))
    assert [(r["game"], r["id"]) for r in cases] == [
        (game, i) for game in GAMES for i in range(256) if game != "Weave" or i not in train]
    return dict(format="beacon-regions/1", template_sha256=beacon["template_sha256"],
                points=beacon["points"], train=train, examples=beacon["examples"], cases=cases), template


def write(data, template, out):
    out.mkdir(parents=True, exist_ok=False)
    (out / "Beacon-goal.json").write_bytes(template)
    (out / "Regions.json").write_text(json.dumps(data, separators=(",", ":")) + "\n",
                                      encoding="utf-8", newline="\n")
    fields = ["probes", "frames", "visual_frames", "correct"]
    with (out / "Regions.csv").open("w", newline="", encoding="utf-8-sig") as f:
        rows = csv.writer(f)
        rows.writerow(["game", "seed", "style", "full_probes", "full_frames"] +
                      [f"{mode}_{k}" for mode in MODES for k in fields])
        for r in data["cases"]:
            for name, pair in r["styles"].items():
                rows.writerow([r["game"], r["id"], name, r["full"], r["frames"]] +
                              [pair[m][k] for m in MODES for k in fields])
    for game in GAMES:
        group = [r for r in data["cases"] if r["game"] == game]
        for style in STYLES:
            for mode in MODES:
                runs = [r["styles"][style][mode] for r in group]
                print(game, style, mode, "correct", sum(r["correct"] is True for r in runs),
                      "wrong", sum(r["correct"] is False for r in runs),
                      [sum(r[k] for r in runs) for k in fields[:3]])
    decoys = [r["decoy"] for r in data["cases"] if r["decoy"]]
    print("Decoy matches", [sum(d[i] == data["points"] for d in decoys) for i in range(2)],
          "out of", len(decoys))


if __name__ == "__main__":
    log, source, out = map(Path, sys.argv[1:])
    write(*parse(log.read_text(encoding="utf-8"), source), out)
