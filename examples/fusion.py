"""Pair the two-control search with the Regions baseline from the same replay bank."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import sys

from regions import GAMES


def verify(check, points):
    assert 1 <= check["length"] <= 31
    assert 0 <= check["strict"] <= check["support"] <= points
    counts = check["contrast"]
    if counts is None:
        assert check["support"] < points and not check["matched"]
    else:
        prefix, last, joint = counts
        assert check["strict"] > 0 and check["support"] == points
        assert 0 <= joint <= min(prefix, last) <= max(prefix, last) <= 2048
        assert check["matched"] == (joint > 0)


def pair(run, ref, style, points):
    baseline = ref["styles"][style]["regions"]
    # An unsubmitted, damaged route exposes the full ordered list of sinks.
    path = ref["styles"]["damaged"]["regions"]["checks"]
    checks = run["checks"]
    assert checks and len(checks) <= len(path)
    for i, check in enumerate(checks):
        verify(check, points)
        n, at, _, ok = path[i]
        assert [check[k] for k in ["length", "at", "win"]] == [n, at, ok]
        if i < len(baseline["checks"]):
            assert check["strict"] == baseline["checks"][i][2]
        assert not check["matched"] or i == len(checks) - 1
    end = checks[-1]
    if end["matched"]:
        assert run["probes"] == end["at"] and run["frames"] <= ref["frames"]
        assert style != "damaged"
    else:
        assert len(checks) == len(path)
        assert (run["probes"], run["frames"]) == (ref["full"], ref["frames"])
    run["correct"] = end["win"] if end["matched"] else None
    run["visual_frames"] = sum(c["length"] + 2 for c in checks)
    run["control_frames"] = sum(2 * (c["length"] + 2) for c in checks if c["contrast"] is not None)
    run["controls"] = sum(2 for c in checks if c["contrast"] is not None)
    run["logical"] = run["frames"] + run["visual_frames"] + run["control_frames"]


def parse(log, source):
    ref = json.loads((source / "Regions.json").read_text(encoding="utf-8"))
    template = (source / "Beacon-goal.json").read_bytes()
    assert ref["format"] == "beacon-regions/1" and len(ref["cases"]) == 736
    assert ref["template_sha256"] == sha256(template).hexdigest()
    points = ref["points"]
    rows = [json.loads(x[12:]) for x in log.splitlines() if x.startswith("Fusion case ")]
    relay = [json.loads(x[13:]) for x in log.splitlines() if x.startswith("Fusion relay ")]
    assert [i for i, _ in relay] == list(range(128))
    for _, check in relay:
        verify(check, points)
    for row, old in zip(rows, ref["cases"], strict=True):
        assert (row["game"], row["id"]) == (old["game"], old["id"])
        for style in ["mixed", "damaged"]:
            pair(row[style], old, style, points)
        exact = old["styles"]["mixed"]["regions"]
        row["regions"] = {k: exact[k] for k in ("probes", "frames", "visual_frames", "correct")}
        row["regions"]["logical"] = exact["frames"] + exact["visual_frames"]
        assert ("short" in row) == ("late" in row) == bool(old["decoy"])
        if old["decoy"]:
            for name in ["short", "late"]:
                verify(row[name], points)
            assert row["short"]["strict"] == old["decoy"][1]
            win, = [c for c in row["damaged"]["checks"] if c["win"]]
            assert row["late"]["length"] == win["length"]
    return dict(format="fusion-study/1", points=points, template_sha256=ref["template_sha256"],
                cases=rows, relay=relay), template


def write(data, template, out):
    out.mkdir(parents=True, exist_ok=False)
    (out / "Beacon-goal.json").write_bytes(template)
    (out / "Fusion.json").write_text(json.dumps(data, separators=(",", ":")) + "\n",
                                     encoding="utf-8", newline="\n")
    rows = data["cases"]
    with (out / "Fusion.csv").open("w", newline="", encoding="utf-8-sig") as f:
        writer = csv.writer(f)
        fields = ["probes", "logical", "correct"]
        writer.writerow(["game", "seed"] + [mode+"_"+k for mode in ("regions", "mixed") for k in fields]
                        + ["visual_frames", "control_frames", "control_runs", "damaged_correct"])
        for r in rows:
            writer.writerow([r["game"], r["id"]] +
                            [r[mode][k] for mode in ("regions", "mixed") for k in fields] +
                            [r["mixed"][k] for k in ("visual_frames", "control_frames", "controls")] +
                            [r["damaged"]["correct"]])
    with (out / "Losses.csv").open("w", newline="", encoding="utf-8-sig") as f:
        writer = csv.writer(f)
        writer.writerow(["condition", "seed", "length", "strict", "support", "prefix", "last", "joint", "matched"])
        for name in ["short", "late", "relay"]:
            cases = data["relay"] if name == "relay" else [(r["id"], r[name]) for r in rows if name in r]
            for seed, c in cases:
                writer.writerow([name, seed, c["length"], c["strict"], c["support"],
                                 *(c["contrast"] or [None]*3), c["matched"]])
            print(name, len(cases), "visual matches", sum(c["strict"] == data["points"] for _, c in cases),
                  "fusion matches", sum(c["matched"] for _, c in cases))
    for game in [*GAMES, "all"]:
        for mode in ["regions", "mixed", "damaged"]:
            group = [r[mode] for r in rows if game in [r["game"], "all"]]
            print(game, mode, "correct", sum(c["correct"] is True for c in group),
                  "wrong", sum(c["correct"] is False for c in group),
                  {k: sum(c.get(k, 0) for c in group) for k in
                   ["probes", "frames", "visual_frames", "control_frames", "controls", "logical"]})


if __name__ == "__main__":
    log, source, out = map(Path, sys.argv[1:])
    write(*parse(log.read_text(encoding="utf-8"), source), out)
