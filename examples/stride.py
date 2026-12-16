"""Build Stride evidence from the independent Rust matrix. No external packages."""
import argparse
import csv
from hashlib import sha256
import json
from pathlib import Path

ARMS = ["fixed", "scratch", "frozen", "online"]


def split():
    return sorted(sorted(range(256), key=lambda i: sha256(f"stride-v1/{i}".encode()).digest())[:32])


def parse(log):
    train = split()
    paths = {}
    model = []
    raw = []
    fit = None
    for line in log.splitlines():
        if line.startswith("Stride case "):
            raw.append(list(map(int, line.split()[2:])))
        if line.startswith("Stride path "):
            i, path, ranks = json.loads(line[12:])
            assert i not in paths
            paths[i] = path, ranks
        if line.startswith("Stride model "):
            model.append(line[13:])
        if line.startswith("Stride fit "):
            assert fit is None
            fit = list(map(int, line.split()[2:]))
    encoded = "".join(model).encode("ascii")
    version, rows = json.loads(encoded)
    assert version == "stride/1" and fit[:2] == [sum(x[1] for x in rows), len(rows)]
    assert fit[2] == sum(x[1] * 35 for x in rows) + len(train) * 37
    assert [r[0] for r in raw] == sorted(paths) == sorted(set(range(256)) - set(train))
    sets = []
    for i, seen, sinks, length, trials, frames, *first in raw:
        route, milestones = paths[i]
        assert len(milestones) == len(first) == len(ARMS)
        assert length == len(route) and trials == 2 + 35 * (length + sinks)
        for row, finish in zip(milestones, first, strict=True):
            assert len(row) == length and row[-1] == finish
            assert sorted(set(row)) == row and 3 <= row[0] <= 37 and finish <= trials
        sets.append(dict(id=i, seen=bool(seen), sinks=sinks, route=route, trials=trials,
                         frames=frames, first=first, milestones=milestones))
    return dict(format="stride-study/1", arms=ARMS, train=train, menus=fit[0], contexts=fit[1],
                training_trials=fit[2], model_sha256=sha256(encoded).hexdigest(), cases=sets), encoded


def write(data, model, folder):
    folder.mkdir(parents=True, exist_ok=False)
    (folder / "Stride-model.json").write_bytes(model)
    (folder / "Stride.json").write_text(json.dumps(data, separators=(",", ":")) + "\n",
                                        encoding="utf-8", newline="\n")
    with (folder / "Stride.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["seed", "route_in_train", "sinks", "route_length", "trials",
                         "logical_frames", *ARMS, "fixed_minus_online", "winning_masks"])
        for r in data["cases"]:
            writer.writerow([r["id"], int(r["seen"]), r["sinks"], len(r["route"]), r["trials"],
                             r["frames"], *r["first"], r["first"][0] - r["first"][3],
                             " ".join(f"{k:02X}" for k in r["route"])])
    for j, name in enumerate(ARMS):
        values = [r["first"][j] for r in data["cases"]]
        baseline = [r["first"][0] for r in data["cases"]]
        print(name, "mean", sum(values) / len(values), "ahead", sum(x < y for x, y in zip(values, baseline)),
              "same", sum(x == y for x, y in zip(values, baseline)),
              "behind", sum(x > y for x, y in zip(values, baseline)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("log", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    write(*parse(args.log.read_text(encoding="utf-8")), args.output)
