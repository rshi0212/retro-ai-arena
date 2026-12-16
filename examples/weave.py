"""Reproduce the Weave experiment. No model endpoint or external ROM needed."""
import argparse
import csv
from hashlib import sha256
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory


def invoke(cmd, *args):
    return json.loads(subprocess.check_output([*cmd, *args], timeout=240))


def validate(row):
    assert row["format"] == "weave/1" and row["stop"] == "complete"
    nodes = row["nodes"]
    width = 9 if row["singles"] else 35
    assert row["replays"] == row["trials"] == len(nodes) * width + 2
    assert row["frames"] == 5 + sum((len(n["route"]) + 1) * width for n in nodes)
    assert len(row["excluded"]) == 2
    for i, n in enumerate(nodes):
        assert len(set(n["keys"])) == len(n["edges"]) == width
        assert all(k not in [48, 192] and k.bit_count() <= 2 for k in n["keys"])
        assert all(0 <= v < len(nodes) for v in n["edges"])
        if n["rollback"] is not None:
            assert n["edges"].count(n["rollback"]) > width / 2
        if i:
            parent = next(v for v in nodes if v["route"] == n["route"][:-1])
            assert parent["edges"][parent["keys"].index(n["route"][-1])] == i
    assert row["sinks"] == [i for i, n in enumerate(nodes) if i and set(n["edges"]) == {i}]
    assert row["sinks"] == [v["node"] for v in row["reviews"]]
    for v in row["reviews"]:
        assert v["route"] == nodes[v["node"]]["route"]
        assert v["replays"] == 2 and len(v["images"]) == len(v["route"])
        assert all(p.startswith("iVBOR") for p in v["images"])
    winners = [v for v in row["reviews"] if v["finish"] is not None]
    assert len(winners) == int(not row["singles"])
    if winners:
        win = winners[0]
        assert win["finish"] == len(win["route"])
        row["first"] = nodes[win["node"]]["first"]
        row["finish"] = win["finish"]
    else:
        row["first"] = row["finish"] = None


def run(args, folder):
    parts = folder / "phrases.json"
    rows = []
    for number in (37, 101, 47, 202):
        cart = folder / f"input-{number}.nes"
        subprocess.run([args.host, "--make-rom", "weave", str(number), cart], check=True)
        cmd = [args.studio, args.host, "--weave-rom", cart]

        def play(label, *options):
            row = invoke(cmd, *options)
            assert row["sha256"] == sha256(cart.read_bytes()).hexdigest()
            assert row["profile"] == f"Weave {number}"
            row["label"] = label
            validate(row)
            rows.append(row)
            print(row["profile"], label, "states", len(row["nodes"]), "first", row["first"],
                  "total", row["trials"], "finish", row["finish"], "sinks", row["sinks"],
                  "phrases", row["phrases"], flush=True)
            return row

        save = ["--save-prior", parts] if number == 37 else []
        plain = play("cold", *save)
        if number == 37:
            assert plain["phrases"] == json.loads(parts.read_text())
            assert len(plain["phrases"]) == 3
            single = play("singles", "--singles")
            assert len(single["nodes"]) == 1 and not single["reviews"]
        if number in (101, 47):
            warm = play("transfer", "--prior", parts)
            assert warm["reviews"] == plain["reviews"]
            assert warm["phrases"] == plain["phrases"]
            assert warm["trials"] == plain["trials"]
            assert (warm["phrases"] == warm["prior"]) == (number == 101)
            if number == 101:
                assert warm["first"] < plain["first"]
        if number == 202:
            assert not plain["phrases"] and len(plain["sinks"]) == 2
            assert any(v["finish"] is None and len(v["route"]) == 1 for v in plain["reviews"])
    return {"format": "weave-study/1", "sets": rows}


def main():
    parser = argparse.ArgumentParser()
    for field in ("studio", "host", "output"):
        parser.add_argument(field, type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    with TemporaryDirectory() as tmp:
        report = run(args, Path(tmp))
    (args.output / "Weave.json").write_text(json.dumps(report, separators=(",", ":")) + "\n")
    with (args.output / "Weave.csv").open("w", newline="", encoding="utf-8-sig") as f:
        writer = csv.writer(f)
        writer.writerow(["profile", "mode", "states", "sinks", "first", "trials", "frames",
                         "replays", "review_runs", "finish", "sha256"])
        for s in report["sets"]:
            writer.writerow([s["profile"], s["label"], len(s["nodes"]), len(s["sinks"]),
                             s["first"], s["trials"], s["frames"], s["replays"],
                             2 * len(s["reviews"]), s["finish"], s["sha256"]])


if __name__ == "__main__":
    main()
