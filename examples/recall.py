"""Reproduce Recall with fresh processes. Store no private observations in reports."""
import argparse
import csv
from hashlib import sha256
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from rewind import CASES
from weave import invoke, validate


def comparable(row):
    return {k: v for k, v in row.items() if k not in ("execution", "replays", "memory")}


def check(reference, row, old, strict):
    assert comparable(reference) == comparable(row), "graph or independent review mismatch"
    ex = row["execution"]
    m = row["memory"]
    assert reference["execution"]["probe_sha256"] == ex["probe_sha256"]
    assert m["format"] == "recall/1" and m["strict"] == strict
    assert m["restored"] == old
    assert m["verified"] == (old if strict else min(3, old))
    assert m["fresh"] + old == row["trials"]
    assert row["replays"] == m["fresh"] + m["verified"] == len(ex["prefix_lengths"])
    assert ex["advanced"] == ex["checked"] == m["audit_frames"] + m["fresh_frames"]
    assert ex["reused"] == sum(ex["prefix_lengths"])
    assert row["frames"] == m["skipped_frames"] + ex["advanced"] + ex["reused"]
    assert m["batches_written"] == (m["fresh"] + 31) // 32
    assert ex["probe_processes"] == max(1, m["batches_written"])
    if row["stop"] == "budget":
        assert not (row["reviews"] or row["sinks"] or row["phrases"])
    return dict(trials=row["trials"], states=len(row["nodes"]), stop=row["stop"],
                frames=row["frames"], restart_frames=reference["execution"]["advanced"],
                advanced=ex["advanced"], probes=row["replays"], processes=ex["probe_processes"],
                reviews=2 * len(row["reviews"]), probe_sha256=ex["probe_sha256"],
                **{k: v for k, v in m.items() if k != "format"})


def study(cmd, memory, save, label):
    phases = []
    old = 0
    for budget in ([1122] if label == "singles" else [64, 160, 1122]):
        options = ["--engine", "snapshot", "--probes", str(budget)]
        reference = invoke(cmd, *options)
        row = invoke(cmd, *options, "--memory", memory)
        stage = check(reference, row, old, False)
        assert stage["bytes"] == sum(p.stat().st_size for p in memory.rglob("*.rae"))
        assert stage["stop"] == ("complete" if budget == 1122 else "budget")
        phases.append(stage)
        old = stage["trials"]
    for strict in [False, True]:
        flags = ["--verify-memory"] if strict else save
        row = invoke(cmd, "--engine", "session" if strict else "snapshot", "--memory", memory, *flags)
        stage = check(reference, row, old, strict)
        assert stage["fresh"] == 0 and stage["bytes"] == phases[-1]["bytes"]
        assert not strict or stage["advanced"] == stage["frames"]
        phases.append(stage)
    assert sum(s["fresh"] for s in phases) == old
    validate(reference)
    reference.pop("execution")
    reference["label"] = label
    return reference, dict(
        profile=row["profile"], label=label, sha256=row["sha256"], phases=phases,
        first=reference["first"], finish=reference["finish"], phrases=row["phrases"],
        sinks=row["sinks"], routes=[dict(route=r["route"], finish=r["finish"], node=r["node"])
                                    for r in row["reviews"]])


def write_report(data, out):
    out.mkdir(parents=True, exist_ok=False)
    (out / "Recall.json").write_text(json.dumps(data, separators=(",", ":")) + "\n",
                                     encoding="utf-8", newline="\n")
    with (out / "Recall.csv").open("w", newline="", encoding="utf-8-sig") as f:
        writer = csv.writer(f)
        writer.writerow(["profile", "strategy", "phase", *data["cases"][0]["phases"][0]])
        for row in data["cases"]:
            labels = ["start", "resume", "finish", "reopen", "verify"]
            if len(row["phases"]) == 3:
                labels = ["finish", "reopen", "verify"]
            for label, stage in zip(labels, row["phases"], strict=True):
                writer.writerow([row["profile"], row["label"], label, *stage.values()])


def main():
    parser = argparse.ArgumentParser()
    for field in ("studio", "host", "output"):
        parser.add_argument(field, type=Path)
    args = parser.parse_args()
    cases = []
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
            save = ["--save-prior", prior] if i == 0 else []
            reference, result = study(cmd, folder / str(i), save, label)
            evidence.append(reference)
            assert result["profile"] == f"Weave {number}"
            assert result["sha256"] == sha256(cart.read_bytes()).hexdigest()
            if i == 0:
                assert len(result["phrases"]) == 3 and json.loads(prior.read_text()) == result["phrases"]
            if number == 202:
                assert len(result["sinks"]) == 2 and not result["phrases"]
            cases.append(result)
            print("Recall case", json.dumps(result, separators=(",", ":")), flush=True)
    assert cases[3]["first"] < cases[2]["first"] and cases[4]["first"] == cases[5]["first"]
    write_report({"format": "recall-study/1", "cases": cases}, args.output)
    (args.output / "Weave.json").write_text(
        json.dumps({"format": "weave-study/1", "sets": evidence}, separators=(",", ":")) + "\n",
        encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
