"""Run the same seven blind studies under three host policies, in rotating order."""
import argparse
import csv
from hashlib import sha256
import json
from pathlib import Path
import statistics
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from weave import validate

ENGINES = ["cold", "session", "snapshot"]
CASES = [(37, "cold"), (37, "singles"), (101, "cold"), (101, "transfer"),
         (47, "cold"), (47, "transfer"), (202, "cold")]


def ordered_trials(row):
    # Reconstruct the exact probe order from the frozen graph. The root is
    # calibrated first, then the newest node with outstanding inputs is used.
    nodes = row["nodes"]
    used = [0] * len(nodes)
    known = {0}
    trials = [[0, 0, -1, 0], [0, 0, -1, 1]]
    for i in range(2, row["trials"]):
        source = 0 if used[0] < len(nodes[0]["keys"]) else max(
            j for j in known if used[j] < len(nodes[j]["keys"]))
        n = nodes[source]
        pos = used[source]
        key = n["keys"][pos]
        dest = n["edges"][pos]
        if dest not in known:
            assert nodes[dest]["first"] == i + 1
            assert nodes[dest]["route"] == n["route"] + [key]
            known.add(dest)
        used[source] += 1
        trials.append([source, key, dest, 0])
    assert len(known) == len(nodes)
    cache = []
    for i, entry in enumerate(trials):
        prefix = [0] * (i + 1) if i < 2 else nodes[entry[0]]["route"]
        entry[3] = max((len(p) for p in cache if prefix[:len(p)] == p), default=0)
        if prefix and prefix not in cache:
            cache = (cache + [prefix])[-32:]
    return trials


def play(cmd, engine):
    start = perf_counter_ns()
    payload = subprocess.check_output([*cmd, "--engine", engine], timeout=180)
    elapsed = (perf_counter_ns() - start) // 1000
    row = json.loads(payload)
    counts = row.pop("execution")
    assert counts["engine"] == engine
    assert counts["probe_processes"] == (row["trials"] if engine == "cold" else 1)
    lengths = counts.pop("prefix_lengths")
    assert len(lengths) == row["trials"]
    assert sum(lengths) == counts["reused"] == row["frames"] - counts["advanced"]
    assert counts["checked"] == counts["advanced"] >= row["trials"]
    assert sum(n > 0 for n in lengths) == counts["prefix_hits"]
    assert (counts["reused"] > 0) == (engine == "snapshot")
    assert all(0 <= n <= 31 for n in lengths)
    if engine == "snapshot":
        assert lengths == [e[3] for e in ordered_trials(row)]
    counts["histogram"] = [lengths.count(i) for i in range(max(lengths) + 1)]
    return row, counts, elapsed


def study(cmd, label, file, shift):
    reference = None
    series = {}
    for repeat in range(3):
        offset = (shift + repeat) % 3
        for engine in ENGINES[offset:] + ENGINES[:offset]:
            row, counts, elapsed = play(cmd, engine)
            validate(row)
            digest = counts.pop("probe_sha256")
            if reference is None:
                reference, trace = row, digest
                assert reference["sha256"] == sha256(file.read_bytes()).hexdigest()
            assert row == reference, (file.name, engine, "graph, route or review mismatch")
            assert trace == digest, (file.name, engine, "controller input or raw RAM mismatch")
            if engine not in series:
                series[engine] = {"cost": counts, "us": []}
            assert series[engine]["cost"] == counts
            series[engine]["us"].append(elapsed)
    for engine in ENGINES:
        series[engine]["median_us"] = statistics.median(series[engine]["us"])
    reference["label"] = label
    result = {k: reference[k] for k in ["profile", "sha256", "label", "trials", "frames",
                                        "first", "finish", "sinks"]}
    result.update(engines={k: series[k] for k in ENGINES}, probe_sha256=trace,
                  states=len(reference["nodes"]), order_offset=shift % 3,
                  review_processes=2 * len(reference["reviews"]))
    return result, reference


def write_summary(report, output):
    (output / "Rewind.json").write_text(json.dumps(report, separators=(",", ":")) + "\n",
                                        encoding="utf-8")
    with (output / "Rewind.csv").open("w", newline="", encoding="utf-8-sig") as f:
        writer = csv.writer(f)
        writer.writerow(["profile", "case", "engine", "trials", "logical_frames", "first",
                         "finish", "probe_processes", "review_processes", "prefix_hits",
                         "reused_frames", "advanced_frames", "checked_frames",
                         "us_1", "us_2", "us_3", "median_us", "probe_sha256"])
        for row in report["cases"]:
            for engine, series in row["engines"].items():
                c = series["cost"]
                writer.writerow([row["profile"], row["label"], engine, row["trials"], row["frames"],
                                 row["first"], row["finish"], c["probe_processes"],
                                 row["review_processes"], c["prefix_hits"], c["reused"],
                                 c["advanced"], c["checked"], *series["us"], series["median_us"],
                                 row["probe_sha256"]])


def main():
    parser = argparse.ArgumentParser()
    for field in ("studio", "host", "output"):
        parser.add_argument(field, type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    report = {"format": "rewind/1", "cases": []}
    evidence = []
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        prior = folder / "parts.json"
        for i, (number, label) in enumerate(CASES):
            cart = folder / f"sample-{i}.nes"
            subprocess.run([args.host, "--make-rom", "weave", str(number), cart], check=True)
            cmd = [args.studio, args.host, "--weave-rom", cart]
            if label == "transfer":
                cmd.extend(["--prior", prior])
            if label == "singles":
                cmd.append("--singles")
            result, reference = study(cmd, label, cart, i)
            assert result["profile"] == f"Weave {number}"
            if i == 0:
                assert len(reference["phrases"]) == 3
                prior.write_text(json.dumps(reference["phrases"]))
            if number == 202:
                assert len(result["sinks"]) == 2 and not reference["phrases"]
            report["cases"].append(result)
            evidence.append(reference)
            print("Rewind case", json.dumps(result, separators=(",", ":")), flush=True)
    write_summary(report, args.output)
    (args.output / "Weave.json").write_text(
        json.dumps({"format": "weave-study/1", "sets": evidence}, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
