"""Compare adaptive challenges with the previous fixed scopes and an independent full map."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import sys

from crosscheck import STYLES as PREVIOUS, encode

STYLES = PREVIOUS + ["fork5", "fork6"]
MODES = ["first", "1", "4", "auto", "full", "auto100"]
COSTS = ["trials", "frames", "visual_frames", "control_frames", "logical"]


def verify(style, arms, old):
    first, one, four, auto, full, cut = arms
    fork = max(0, STYLES.index(style)-2)
    assert full["stop"] == "complete" and full["checks"] == 7
    assert full["trials"] == 119 + 9 * max(0, fork-1)
    reference = {tuple(r): win for r, _, win in full["hits"]}
    assert len(reference) == len(full["hits"]) == 1 + bool(fork)
    assert sum(reference.values()) == 1
    assert first["trials"] == first["hits"][0][1]
    if fork:
        left, right = reference
        assert next(i for i, pair in enumerate(zip(left, right)) if pair[0] != pair[1]) == 6-fork
    for run in arms:
        run["logical"] = run["frames"] + run["visual_frames"] + run["control_frames"]
        hits = run["hits"]
        assert len(hits) <= run["checks"] <= 7
        assert len({tuple(h[0]) for h in hits}) == len(hits)
        assert hits[:1] == first["hits"] or not hits and run["trials"] < first["trials"]
        for keys, at, win in hits:
            assert len(keys) == 6 and at <= run["trials"] and reference[tuple(keys)] == win
        if run is full:
            status = "ambiguous" if fork else "unique"
        elif run["stop"] == "budget":
            assert run is cut and run["trials"] <= 100 < auto["trials"]
            assert len(hits) <= 1 and run["open"] > 0
            if hits:
                assert 100 < run["trials"] + run["min_extra"] <= auto["trials"]
            else:
                assert run["trials"] == 100
            status = "incomplete"
        elif len(hits) == 2:
            assert run["stop"] == "ambiguous" and hits[-1][1] == run["trials"]
            status = "ambiguous"
        else:
            assert run["stop"] == "candidate" and len(hits) == 1
            status = "correct" if hits[0][2] else "wrong"
        run["status"] = status
    for run in arms:
        assert all(run[k] <= full[k] for k in COSTS)
        if run is not cut:
            assert all(first[k] <= run[k] for k in COSTS)
    assert len(one["hits"]) == 1 + (fork == 1)
    assert len(four["hits"]) == 1 + (0 < fork <= 4)
    if style in PREVIOUS:
        assert [first, one, four, full] == [old[style][i] for i in (0, 1, 4, 5)]
    assert {tuple(h[0]) for h in auto["hits"]} == reference.keys()
    if fork:
        assert auto["status"] == "ambiguous" and auto["stages"][-1]["depth"] == fork
    else:
        assert auto["status"] == "correct" and auto["open"] == 0
        assert all(auto[k] == full[k] for k in COSTS)
    assert all(cut[k] <= auto[k] for k in COSTS)
    assert cut["stages"] == [s for s in auto["stages"] if s["at"] < cut["trials"]]
    if auto["trials"] <= 100:
        assert cut == auto
    else:
        assert cut["status"] == "incomplete"
    # A lower bound is relevant only while a first hit awaits a decision.
    del auto["min_extra"]
    if cut["status"] != "incomplete" or not cut["hits"]:
        del cut["min_extra"]
    depth, at = 0, first["trials"]-1
    for stage in auto["stages"]:
        assert depth < stage["depth"] <= 6 and at < stage["at"] < auto["trials"]
        assert 0 < stage["min_extra"] <= min(stage["open"], auto["trials"]-stage["at"])
        depth, at = stage["depth"], stage["at"]


def export(log, source, out):
    old = json.loads((source / "Crosscheck.json").read_bytes())
    assert old["format"] == "crosscheck-study/1" and old["styles"] == PREVIOUS
    rows = [json.loads(s[8:]) for s in log.read_text(encoding="utf-8").splitlines()
            if s.startswith("Horizon ")]
    assert len(rows) == len({r["id"] for r in rows}) == 224
    for row, previous in zip(rows, old["cases"], strict=True):
        assert row["id"] == previous["id"]
        for style in STYLES:
            verify(style, row[style], previous)
    out.mkdir(parents=True, exist_ok=False)
    for key, name in [("template_sha256", "Beacon-goal.json"), ("model_sha256", "Context-model.json")]:
        raw = (source / name).read_bytes()
        assert sha256(raw).hexdigest() == old[key]
        (out / name).write_bytes(raw)
    data = dict(format="horizon-study/1", template_sha256=old["template_sha256"],
                model_sha256=old["model_sha256"], styles=STYLES, modes=MODES, cases=rows)
    (out / "Horizon.json").write_bytes(encode(data) + b"\n")
    fields = ["status", *COSTS, "checks"]
    with (out / "Horizon.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["id", "style", "scope", *fields, "first_at", "depth", "open", "min_extra"])
        for style in STYLES:
            for row in rows:
                for mode, run in zip(MODES, row[style], strict=True):
                    steps = run.get("stages")
                    depth = steps[-1]["depth"] if steps else 0 if steps == [] else ""
                    writer.writerow([row["id"], style, mode, *[run[k] for k in fields],
                                     run["hits"][0][1] if run["hits"] else "", depth,
                                     run.get("open", ""), run.get("min_extra", "")])
    print("group mode correct wrong unique ambiguous incomplete trials logical")
    for group in [*STYLES, "all"]:
        for i, mode in enumerate(MODES):
            runs = [r[s][i] for r in rows for s in STYLES if group in (s, "all")]
            print(group, mode, *[sum(r["status"] == status for r in runs)
                  for status in ["correct", "wrong", "unique", "ambiguous", "incomplete"]],
                  sum(r["trials"] for r in runs), sum(r["logical"] for r in runs))
    print("Unused probes on incomplete runs",
          sum(100-r[s][-1]["trials"] for r in rows for s in STYLES if r[s][-1]["status"] == "incomplete"))


if __name__ == "__main__":
    export(*map(Path, sys.argv[1:]))
