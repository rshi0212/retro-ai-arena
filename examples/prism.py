"""Check each split against its Pivot prefix, controls and independent replay labels."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import sys

from pivot import STYLES as PRIOR, encode

NEW = ["early", "double", "moving", "delayed"]
STYLES = PRIOR + NEW
DEMO = {"alias": 1, "early": 17, "double": 1, "moving": 1, "delayed": 1}


def verify(style, run, old):
    p, b = run["prism"], old["pivot"]
    diag, replay = p["diagnostics"], p["replay"]
    assert run["hits"] == old["hits"] and p["nodes"] == b["nodes"]
    assert sum(win for _, _, win in run["hits"]) == 1
    assert p["start"] == old["trials"] and p["frames"] == old["frames"]
    assert run["trials"] == p["start"] + len(diag) + len(replay)
    assert run["frames"] == p["frames"] + sum(len(t[0]) for t in diag + replay)
    assert run["checks"] == old["checks"] + int(bool(p["split"] and p["split"]["added"]))
    assert (p["selected"] is None) == (run["stop"] == "ambiguous")
    run["logical"] = run["frames"] + run["visual_frames"] + run["control_frames"]
    run["pivot_logical"] = old["frames"] + old["visual_frames"] + old["control_frames"]
    run["pivot_selected"] = b["selected"]
    run["fork"] = b["fork"]
    if style not in DEMO:
        assert p["split"] is None and not diag and not replay
        assert all(run[k] == old[k] for k in ("visual_frames", "control_frames", "stop", "logical"))
        assert all(p[k] == b[k] for k in ("selected", "status", "reason"))
        return

    assert b["reason"] == "diverged" and b["selected"] is None and b["proposal"] in p["nodes"]
    split = p["split"]
    assert split and split["trigger"] >= b["fork"]
    failed, expected, actual = b["tests"][-1]
    assert expected != actual and failed[split["trigger"]-1] == split["key"]
    run["failure"] = b["tests"][-1]
    original = split["original"]
    prefix = failed[:b["fork"]-1] + [split["key"]]
    witness = split["witness"]
    assert diag[0] == [prefix, original]
    assert diag[1][0][-2:] == [0, witness] and diag[1][1] != original
    offset = 2
    if split["trigger"] > b["fork"]:
        history = failed[:split["trigger"]]
        assert diag[2:4] == [[history, original], [history+[witness], original]]
        offset += 2
    keys = [0] + [1 << i for i in range(8)]
    controls = [prefix + [key] + tail for tail in ([], [witness]) for key in keys]
    assert [d[0] for d in diag[offset:]] == controls[:len(diag)-offset]
    if style in ("moving", "delayed"):
        assert diag[-1][1] != original and all(n == original for _, n in diag[offset:-1])
        assert (len(diag)-offset <= 9) == (style == "moving")
        assert p["reason"] == style and split["added"] is None and not replay
        assert p["selected"] is None
        return
    assert len(diag) == offset+18 and all(n == original for _, n in diag[offset:])
    assert split["added"] == (b["map_trials"]-2)//9 < 32
    assert p["nodes"] == b["nodes"] and split["added"] not in p["nodes"]
    assert run["visual_frames"] == old["visual_frames"] + len(prefix) + 2
    plan = []
    for route, _, _ in run["hits"]:
        for key in keys[1:]:
            test = route[:b["fork"]-1]+[key]+route[b["fork"]:]+[0, 0]
            if test not in plan:
                plan.append(test)
    assert len(plan) == b["planned"]
    assert [r[0] for r in replay] == plan[:len(replay)]
    assert replay[len(b["tests"])-1] == [failed, split["added"], original]
    for prior, retest in zip(b["tests"], replay):
        assert prior[0] == retest[0] and prior[2] == retest[2]
    errors = [i for i, (_, predicted, observed) in enumerate(replay)
              if observed != (original if predicted == split["added"] else predicted)]
    if style == "double":
        assert errors == [len(replay)-1] and p["reason"] == "residual"
        assert p["selected"] is None
    else:
        assert not errors and len(replay) == len(plan)
        assert p["reason"] == "repaired" and p["status"] == "resolved"
        assert p["selected"] == b["proposal"]
        assert run["hits"][p["nodes"].index(p["selected"])][2]


def export(log, source, out):
    prev = json.loads((source / "Pivot.json").read_bytes())
    assert prev["format"] == "pivot-study/1" and prev["styles"] == PRIOR
    rows = [json.loads(s[6:]) for s in log.read_text(encoding="utf-8").splitlines() if s.startswith("Prism ")]
    assert len(rows) == len({r["id"] for r in rows}) == 224
    for row, previous in zip(rows, prev["cases"], strict=True):
        assert row["id"] == previous["id"]
        for style in STYLES:
            run = row[style]
            old = run.pop("baseline") if style in NEW else previous[style]
            verify(style, run, old)
            p = run["prism"]
            if p["selected"] is not None:
                assert run["hits"][p["nodes"].index(p["selected"])][2]
    out.mkdir(parents=True, exist_ok=False)
    for key, name in [("template_sha256", "Beacon-goal.json"), ("model_sha256", "Context-model.json")]:
        raw = (source / name).read_bytes()
        assert sha256(raw).hexdigest() == prev[key]
        (out / name).write_bytes(raw)
    data = dict(format="prism-study/1", template_sha256=prev["template_sha256"],
                model_sha256=prev["model_sha256"], styles=STYLES, cases=rows)
    (out / "Prism.json").write_bytes(encode(data) + b"\n")
    with (out / "Prism.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        fields = ["trials", "frames", "visual_frames", "control_frames", "logical", "pivot_logical"]
        writer.writerow(["id", "style", "pivot_selected", "selected", "status", "reason", "fork",
                         "trigger", "original", "added", "pivot_trials", "diagnostics", "replay", *fields])
        for row in rows:
            for style in STYLES:
                r = row[style]
                p = r["prism"]
                split = p["split"] or {}
                writer.writerow([row["id"], style, r["pivot_selected"], p["selected"], p["status"],
                                 p["reason"], r["fork"], split.get("trigger"), split.get("original"),
                                 split.get("added"), p["start"], len(p["diagnostics"]), len(p["replay"]),
                                 *[r[k] for k in fields]])
    print("group pivot_hits hits repaired abstained pivot_trials trials pivot_logical logical")
    for group in [*STYLES, "prior", "new", "all"]:
        styles = {"prior": PRIOR, "new": NEW, "all": STYLES}.get(group, [group])
        runs = [r[s] for r in rows for s in styles]
        print(group, sum(r["pivot_selected"] is not None for r in runs),
              sum(r["prism"]["selected"] is not None for r in runs),
              sum(r["prism"]["reason"] == "repaired" for r in runs),
              sum(r["prism"]["selected"] is None for r in runs),
              sum(r["prism"]["start"] for r in runs),
              *[sum(r[k] for r in runs) for k in ("trials", "pivot_logical", "logical")])


if __name__ == "__main__":
    export(*map(Path, sys.argv[1:]))
