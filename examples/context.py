"""Validate paired Relay histories, then export the model and per-run evidence."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import sys

STYLES = ["clean", "badge", "copy", "twin"]
MODES = ["fusion", "context", "audit"]


def verify(arms, full):
    base, context, audit = arms
    assert full == audit["trials"] == 119 and audit["stop"] == "complete"
    assert len(audit["checks"]) == 7 and sum(c[4] for c in audit["checks"]) == 1
    # Same planner and ordering. Compare each prefix including the first
    # rejected route, independently of the evaluator's after-the-fact label.
    for i, run in enumerate(arms):
        checks = run["checks"]
        assert 0 < len(checks) <= 7
        for j, (route, at, hit, status, win) in enumerate(checks):
            assert 0 < len(route) <= 6 and all(k in [1 << bit for bit in range(8)] for k in route)
            assert 11 < at <= run["trials"] and (not j or at > checks[j-1][1])
            ref = audit["checks"][j]
            assert [route, at, hit, win] == [*ref[:3], ref[4]]
            assert status == (ref[3] if i else None)
            if i:
                assert (status in ["supported", "unknown", "opposed", "conflict"]) == hit
        assert run["visual_frames"] == sum(len(c[0]) + 2 for c in checks)
        # In these fixtures, only Fusion hits have a complete visual match.
        assert run["control_frames"] == sum(2 * (len(c[0]) + 2) for c in checks if c[2])
        run["logical"] = run["frames"] + run["visual_frames"] + run["control_frames"]
        hits = [c for c in checks if c[3] == "supported"] if i else [c for c in checks if c[2]]
        if i == 2:
            run["status"] = "ambiguous" if len(hits) > 1 else "unique" if hits else "none"
        elif hits:
            assert hits == [checks[-1]] and run["stop"] == "candidate"
            assert run["trials"] == hits[0][1]
            run["status"] = "correct" if hits[0][4] else "wrong"
        else:
            assert run["stop"] == "complete" and run["trials"] == full
            run["status"] = "none"
    assert base["trials"] <= context["trials"] <= audit["trials"]


def encode(data):
    return json.dumps(data, separators=(",", ":")).encode()


def export(log, goal, out):
    lines = log.read_text(encoding="utf-8").splitlines()
    def records(key):
        return [json.loads(line[len(key)+1:]) for line in lines if line.startswith(key+" ")]
    training, = records("Training")
    replay = records("Replay")
    rows = records("Context")
    ids = training["ids"]
    assert len(set(ids)) == len(ids) == 32 and all((i ^ 128) in ids for i in ids)
    assert [row["id"] for row in rows] == [i for i in range(256) if i not in ids]
    assert [r[0] for r in replay] == list(range(128))
    assert all(hit and status == "opposed" for _, hit, status in replay)
    template = goal.read_bytes()
    digest = sha256(template).hexdigest()
    assert digest == "5fe9003c8304e0bd87f7e3ed65b29bf3c8c22dbf36e9feebc9378b99265146ff"
    model = encode(["context/1", digest, len(ids), training.pop("rows")])
    for row in rows:
        keys, hit, decision = row["padded"]
        assert len(keys) == 6 and keys[:4] == [0] * 4 and hit and decision == "conflict"
        for style in STYLES:
            verify(row[style], row["full"])
    out.mkdir(parents=True, exist_ok=False)
    (out / "Beacon-goal.json").write_bytes(template)
    (out / "Context-model.json").write_bytes(model)
    data = dict(format="context-study/1", template_sha256=digest, model_sha256=sha256(model).hexdigest(),
                training=training, replay=replay, cases=rows)
    (out / "Context.json").write_bytes(encode(data) + b"\n")
    fields = ["status", "trials", "frames", "visual_frames", "control_frames", "logical"]
    with (out / "Context.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["id", "style", "mode", *fields])
        for style in STYLES:
            for i, mode in enumerate(MODES):
                runs = [r[style][i] for r in rows]
                for row, run in zip(rows, runs, strict=True):
                    writer.writerow([row["id"], style, mode, *[run[k] for k in fields]])
                print(style, mode, {s:sum(r["status"] == s for r in runs) for s in
                      ["correct", "wrong", "unique", "ambiguous", "none"]},
                      "trials", sum(r["trials"] for r in runs), "logical", sum(r["logical"] for r in runs))


if __name__ == "__main__":
    export(*map(Path, sys.argv[1:]))
