"""Audit paired button substitutions independently of Studio, then export the study."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import sys

from horizon import STYLES as PRIOR, encode

CONTROLS = ["equal", "drift", "shuffle", "alias"]
STYLES = PRIOR + CONTROLS
MODES = ["first", "counts", "pattern", "pivot"]


def choose(nodes, profiles, ordered):
    def consistent(rows):
        first = rows[0]
        return "+" in first and "x" in first and all(
            row in first * 2 if ordered else sorted(row) == sorted(first) for row in rows)
    ok = [node for node, profile in zip(nodes, profiles, strict=True) if consistent(profile)]
    return ok[0] if len(ok) == 1 else None


def verify(run, style, old):
    p, hits = run["pivot"], run["hits"]
    tests, nodes = p["tests"], p["nodes"]
    assert len(nodes) == len(set(nodes)) == len(hits) == (1 if style in PRIOR[:3] else 2)
    assert all(len(route) == 6 and at <= p["map_trials"] for route, at, _ in hits)
    assert sum(win for _, _, win in hits) == 1
    assert p["map_trials"] + len(tests) == run["trials"]
    assert p["map_frames"] + sum(len(t[0]) for t in tests) == run["frames"]
    run["logical"] = run["frames"] + run["visual_frames"] + run["control_frames"]
    if style in PRIOR:
        full = old[style][4]
        for key in ("hits", "checks", "visual_frames", "control_frames"):
            assert run[key] == full[key]
        assert p["map_trials"] == full["trials"] and p["map_frames"] == full["frames"]
        assert hits[0] == old[style][0]["hits"][0]
        run["horizon_trials"] = old[style][3]["trials"]
    if len(hits) == 1:
        assert p["selected"] == nodes[0] and p["status"] == "unique"
        assert not p["profiles"] and not tests and p["planned"] == 0
        assert p["reason"] == "single"
    else:
        a, b = [h[0] for h in hits]
        i = next(i for i in range(6) if a[i] != b[i])
        assert p["fork"] == i+1
        for route, rows in zip((a, b), p["profiles"], strict=True):
            for key, row in zip(route, rows, strict=True):
                assert len(row) == 8 and set(row) <= set("+x.")
                assert row[key.bit_length()-1] == "+"
        assert p["counts"] == choose(nodes, p["profiles"], False)
        assert p["proposal"] == choose(nodes, p["profiles"], True)
        plan = []
        if p["proposal"] is not None:
            for route in (a, b):
                for j in range(8):
                    variant = route[:i] + [1 << j] + route[i+1:] + [0, 0]
                    if variant not in plan:
                        plan.append(variant)
        assert p["planned"] == len(plan)
        assert [t[0] for t in tests] == plan[:len(tests)]
        if style in PRIOR:
            assert p["status"] == "resolved" and p["reason"] == "verified-pattern"
            assert len(tests) == len(plan) in (8, 16)
            assert p["selected"] == p["proposal"] == p["counts"]
            for j, route in enumerate((a, b)):
                applicable = [t for t in tests if t[0][i+1:-2] == route[i+1:]]
                assert len(applicable) == 8
                for (_, expected, reached), role in zip(applicable, p["profiles"][j][i], strict=True):
                    assert reached == expected and (reached == nodes[j]) == (role == "+")
        else:
            assert p["status"] == "ambiguous" and p["selected"] is None
            if style == "alias":
                assert p["reason"] == "diverged" and p["proposal"] in nodes
                assert tests[-1][1] != tests[-1][2] and all(t[1] == t[2] for t in tests[:-1])
            else:
                assert p["reason"] == "no-consensus" and not plan and p["proposal"] is None
    assert run["stop"] == ("candidate" if p["selected"] is not None else "ambiguous")
    def score(node):
        if node is None:
            return "abstain"
        return "correct" if hits[nodes.index(node)][2] else "wrong"
    run["results"] = [score(nodes[0]), score(p["counts"]), score(p["proposal"]), score(p["selected"])]
    if len(hits) == 1:
        run["results"] = ["correct"] * len(MODES)
    assert run["results"][-1] == ("correct" if style in PRIOR else "abstain")
    if style == "drift":
        assert run["results"][1] == "wrong"


def export(log, source, out):
    old = json.loads((source / "Horizon.json").read_bytes())
    assert old["format"] == "horizon-study/1" and old["styles"] == PRIOR
    rows = [json.loads(line[6:]) for line in log.read_text(encoding="utf-8").splitlines()
            if line.startswith("Pivot ")]
    assert len(rows) == len({r["id"] for r in rows}) == 224
    for row, reference in zip(rows, old["cases"], strict=True):
        assert row["id"] == reference["id"]
        for style in STYLES:
            verify(row[style], style, reference)
    out.mkdir(parents=True, exist_ok=False)
    for key, name in [("template_sha256", "Beacon-goal.json"), ("model_sha256", "Context-model.json")]:
        raw = (source / name).read_bytes()
        assert sha256(raw).hexdigest() == old[key]
        (out / name).write_bytes(raw)
    data = dict(format="pivot-study/1", template_sha256=old["template_sha256"],
                model_sha256=old["model_sha256"], styles=STYLES, modes=MODES, cases=rows)
    (out / "Pivot.json").write_bytes(encode(data) + b"\n")
    with (out / "Pivot.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        costs = ["trials", "frames", "visual_frames", "control_frames", "logical"]
        writer.writerow(["id", "style", *MODES, "status", "reason", "fork", "selected",
                         "map_trials", "planned", "interventions", *costs, "horizon_trials"])
        for row in rows:
            for style in STYLES:
                run = row[style]
                p = run["pivot"]
                writer.writerow([row["id"], style, *run["results"], p["status"], p["reason"],
                                 p["fork"], p["selected"], p["map_trials"], p["planned"], len(p["tests"]),
                                 *[run[k] for k in costs], run.get("horizon_trials")])
    print("group | correct/wrong/abstain for first, counts, pattern, pivot | tests trials logical")
    for group in [*STYLES, "prior", "controls", "all"]:
        styles = {"prior": PRIOR, "controls": CONTROLS, "all": STYLES}.get(group, [group])
        runs = [r[s] for r in rows for s in styles]
        print(group, *["/".join(str(sum(r["results"][i] == k for r in runs))
                      for k in ("correct", "wrong", "abstain")) for i in range(len(MODES))],
              sum(len(r["pivot"]["tests"]) for r in runs), sum(r["trials"] for r in runs),
              sum(r["logical"] for r in runs))


if __name__ == "__main__":
    export(*map(Path, sys.argv[1:]))
