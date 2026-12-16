"""Parse and cross-check the independent Beacon matrix."""
import argparse
import csv
from hashlib import sha256
import json
from pathlib import Path
from stride import split


def parse(log):
    examples = []
    cases = []
    blocks = []
    for line in log.splitlines():
        if line.startswith("Beacon fit "):
            examples, training, camera = json.loads(line[11:])
        elif line.startswith("Beacon template "):
            blocks.append(line[16:])
        elif line.startswith("Beacon case "):
            cases.append(json.loads(line[12:]))
    template = "".join(blocks).encode("ascii")
    version, n, points = json.loads(template)
    assert version == "beacon/1" and n == len(examples) and set(examples) <= set(split())
    assert 8 <= len(points) and len(set(p[0] for p in points)) == len(points)
    assert [x[0] for x in cases] == sorted(set(range(256)) - set(split()))
    results = []
    for i, sinks, length, count, frames, first, visual, combined, blocked in cases:
        assert count == 2 + 35 * (length + sinks)
        assert first[0] == visual[4][0][1] and first[2] == 0
        assert first[3] == visual[4][0][3] and len(first[4]) == 1
        assert blocked[:2] == [count, frames] and blocked[3] is None and len(blocked[4]) == sinks
        row = dict(id=i, sinks=sinks, length=length, full=count, frames=frames)
        for name, arm in zip(("first", "visual", "combined", "blocked"),
                             (first, visual, combined, blocked), strict=True):
            probes, logical, extra, verdict, checks = arm
            assert 37 < probes <= count and logical <= frames
            assert all(a[1] < b[1] for a, b in zip(checks, checks[1:]))
            if name != "first":
                assert extra == sum(c[0] + 2 for c in checks)
                assert all(0 <= c[2] <= len(points) for c in checks)
                assert all(c[2] < len(points) for c in (checks if verdict is None else checks[:-1]))
                if verdict is not None:
                    assert checks[-1][2] == len(points)
            if verdict is not None:
                assert checks[-1][1] == probes and checks[-1][3] == verdict
            row[name] = dict(probes=probes, frames=logical, visual_frames=extra,
                             correct=verdict, checks=checks)
        results.append(row)
    return dict(format="beacon-study/1", train=split(), examples=examples, points=len(points),
                training_probes=training, training_visual_frames=camera,
                template_sha256=sha256(template).hexdigest(), cases=results), template


def write(data, template, model, out):
    out.mkdir(parents=True, exist_ok=False)
    (out / "Beacon-goal.json").write_bytes(template)
    assert sha256(model).hexdigest() == "5acb4b4d725ef0bde9f02deb1ef85701f9d674db621770d1c9a25411129f52a7"
    (out / "Stride-model.json").write_bytes(model)
    (out / "Beacon.json").write_text(json.dumps(data, separators=(",", ":")) + "\n",
                                     encoding="utf-8", newline="\n")
    with (out / "Beacon.csv").open("w", newline="", encoding="utf-8-sig") as f:
        writer = csv.writer(f)
        fields = ["probes", "frames", "visual_frames", "correct"]
        header = ["seed", "sinks", "length", "full_probes", "full_frames"]
        arms = ["first", "visual", "combined", "blocked"]
        writer.writerow(header + [f"{a}_{k}" for a in arms for k in fields])
        for r in data["cases"]:
            writer.writerow([r["id"], r["sinks"], r["length"], r["full"], r["frames"]] +
                            [r[a][k] for a in arms for k in fields])
    for name in arms:
        rows = [r[name] for r in data["cases"]]
        print(name, [sum(r[k] for r in rows) for k in fields[:3]],
              "correct", sum(r["correct"] is True for r in rows),
              "wrong", sum(r["correct"] is False for r in rows))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for field in ("log", "model", "output"):
        parser.add_argument(field, type=Path)
    args = parser.parse_args()
    write(*parse(args.log.read_text(encoding="utf-8")), args.model.read_bytes(), args.output)
