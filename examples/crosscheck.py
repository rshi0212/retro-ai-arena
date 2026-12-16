"""Check each bounded search against its first hit and independent complete map."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import sys

from context import encode, STYLES as ORIGINAL

STYLES = ORIGINAL + ["fork2", "fork3", "fork4"]
MODES = ["first", "1", "2", "3", "4", "full"]


def verify(arms, style, old):
    first, *bounds, full = arms
    assert len(arms) == len(MODES)
    assert first["stop"] == "candidate" and full["stop"] == "complete"
    assert first["trials"] == first["hits"][0][1]
    assert full["checks"] == 7 and full["trials"] == 119 + 9 * max(0, STYLES.index(style)-3)
    reference = {tuple(route):win for route, _, win in full["hits"]}
    assert len(reference) == len(full["hits"]) and sum(reference.values()) == 1
    assert len(reference) == (1 if style in ORIGINAL[:3] else 2)
    if style in ORIGINAL:
        for arm, previous in zip((first, full), old[style][1:], strict=True):
            for k in ["stop", "trials", "frames", "visual_frames", "control_frames"]:
                assert arm[k] == previous[k]
            assert arm["hits"] == [[c[0], c[1], c[-1]] for c in previous["checks"] if c[3] == "supported"]
    for arm in arms:
        arm["logical"] = arm["frames"] + arm["visual_frames"] + arm["control_frames"]
    for index, arm in enumerate(arms):
        hits = arm["hits"]
        assert hits[0] == first["hits"][0] and len(hits) in (1, 2)
        assert len({tuple(h[0]) for h in hits}) == len(hits)
        assert len(hits) <= arm["checks"] <= 7
        for keys, at, win in hits:
            assert reference[tuple(keys)] == win and len(keys) == 6 and at <= arm["trials"]
        if arm is full:
            status = "unique" if len(hits) == 1 else "ambiguous"
        elif len(hits) == 2:
            assert arm["stop"] == "ambiguous" and hits[-1][1] == arm["trials"]
            status = "ambiguous"
        else:
            assert arm["stop"] == "candidate"
            status = "correct" if hits[0][2] else "wrong"
        if index in range(1, 5):
            # In the controlled fixtures each rival has a distinct state,
            # and the only branching point is on the first discovery route.
            prefix = hits[0][0][:-index]
            reachable = {r for r in reference if r[:len(prefix)] == tuple(prefix)}
            assert {tuple(h[0]) for h in hits} == reachable
        arm["status"] = status
        for k in ["trials", "frames", "visual_frames", "control_frames", "logical"]:
            assert first[k] <= arm[k] <= full[k]


def export(log, source, out):
    context = json.loads((source / "Context.json").read_bytes())
    assert context["format"] == "context-study/1"
    rows = [json.loads(s[10:]) for s in log.read_text(encoding="utf-8").splitlines()
            if s.startswith("Challenge ")]
    assert len(rows) == 224 and len({r["id"] for r in rows}) == 224
    for row, old in zip(rows, context["cases"], strict=True):
        assert row["id"] == old["id"] and row["id"] not in context["training"]["ids"]
        for style in STYLES:
            verify(row[style], style, old)
    out.mkdir(parents=True, exist_ok=False)
    for key, name in [("template_sha256", "Beacon-goal.json"), ("model_sha256", "Context-model.json")]:
        raw = (source / name).read_bytes()
        assert sha256(raw).hexdigest() == context[key]
        (out / name).write_bytes(raw)
    data = dict(format="crosscheck-study/1", template_sha256=context["template_sha256"],
                model_sha256=context["model_sha256"], modes=MODES, styles=STYLES, cases=rows)
    (out / "Crosscheck.json").write_bytes(encode(data) + b"\n")
    fields = ["status", "trials", "frames", "visual_frames", "control_frames", "logical", "checks"]
    with (out / "Crosscheck.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["id", "style", "scope", *fields, "first_at", "extra_probes", "extra_logical"])
        for style in STYLES:
            for i, mode in enumerate(MODES):
                for row in rows:
                    run, base = row[style][i], row[style][0]
                    writer.writerow([row["id"], style, mode, *[run[k] for k in fields], base["trials"],
                                     run["trials"]-base["trials"], run["logical"]-base["logical"]])
                runs = [r[style][i] for r in rows]
                print(style, mode, *[sum(r["status"] == s for r in runs)
                      for s in ["correct", "wrong", "ambiguous", "unique"]],
                      sum(r["trials"] for r in runs), sum(r["logical"] for r in runs))


if __name__ == "__main__":
    export(*map(Path, sys.argv[1:]))
