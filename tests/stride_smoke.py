"""Check independent Studio sessions against the held-out matrix and Recall."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "examples"))
from stride import split
from weave import invoke


def reject(cmd, *flags, needle):
    run = subprocess.run([*cmd, *flags], text=True, capture_output=True, timeout=30)
    assert run.returncode and not run.stdout and needle in run.stderr, (flags, run.stderr[-500:])


def comparable(row):
    return {k: v for k, v in row.items() if k not in ["memory", "execution", "replays"]}


def check(studio, host, folder, tmp):
    report = json.loads((folder / "Stride.json").read_text())
    model = folder / "Stride-model.json"
    assert sha256(model.read_bytes()).hexdigest() == report["model_sha256"]
    cases = {r["id"]: r for r in report["cases"]}
    assert report["train"] == split()
    assert len(cases) == 224 and sum(int(r["seen"]) for r in cases.values()) == 11

    def command(number):
        cart = tmp / f"{number}.nes"
        subprocess.run([host, "--make-rom", "weave", str(number), cart], check=True)
        return [studio, host, "--weave-rom", cart, "--engine", "snapshot"]

    # Train again with 32 separate executables and 32 create-only exports.
    load = []
    expected = 0
    for seed in report["train"]:
        output = tmp / f"training-{seed}.json"
        row = invoke(command(seed), "--policy", "collect", *load, "--save-policy", output)
        stats = row["policy"]
        assert stats["initial_menus"] == expected
        expected += len(row["nodes"]) - 1
        assert stats["saved_menus"] == expected
        assert stats["saved_sha256"] == sha256(output.read_bytes()).hexdigest()
        load = ["--load-policy", output]
    assert output.read_bytes() == model.read_bytes()
    print("Stride model identical after 32 Studio exports", report["model_sha256"], flush=True)

    load = ["--load-policy", model]
    live = ["--policy", "online", *load]
    for number in (37, 47, 101, 201):
        cmd = command(number)
        case = cases[number]
        for j, flags in enumerate([[], ["--policy", "online"], ["--policy", "frozen", *load], live]):
            row = invoke(cmd, *flags)
            if j == 0:
                reference = row
            assert row["reviews"] == reference["reviews"]
            assert row["trials"] == case["trials"] and row["frames"] == case["frames"]
            route = case["route"]
            assert any(r["route"] == route for r in row["reviews"])
            if number == 201:
                assert row["profile"] is None and all(r["finish"] is None for r in row["reviews"])
            else:
                assert next(r["route"] for r in row["reviews"] if r["finish"]) == route
            first = {tuple(n["route"]): n["first"] for n in row["nodes"]}
            assert [first[tuple(route[:i])] for i in range(1, len(route)+1)] == case["milestones"][j]
        print("Stride Studio verified", number, case["first"], flush=True)

    # Last sample has two sinks. Neither is fed back as a terminal label.
    assert len(row["sinks"]) == 2 and not row["phrases"]
    memory = ["--memory", tmp / "resume"]
    one = invoke(cmd, *live, *memory, "--probes", "64")
    assert one["stop"] == "budget" and not one["sinks"]
    for flags in ([], ["--policy", "online"], ["--policy", "frozen", *load]):
        reject(cmd, *flags, *memory, needle="different experiment")
    two = invoke(cmd, *live, *memory)
    assert two["memory"]["restored"] == 64 and two["memory"]["verified"] == 3
    full = invoke(cmd, *live, *memory, "--verify-memory")
    assert full["memory"]["verified"] == row["trials"]
    for run in [two, full]:
        assert comparable(run) == comparable(row)
        assert run["execution"]["probe_sha256"] == row["execution"]["probe_sha256"]
    new = tmp / "new.json"
    reject(cmd, *live, "--save-policy", new, "--probes", "64", needle="completed full-menu")
    assert not new.exists()
    trained = invoke(cmd, *live, *memory, "--save-policy", new)
    assert trained["policy"]["saved_menus"] == expected + len(row["nodes"]) - 1
    reject(cmd, *live, "--save-policy", new, needle="--weave-rom")
    reject(cmd, "--policy", "frozen", needle="--weave-rom")
    reject(cmd, *live, "--singles", needle="--weave-rom")
    reject(cmd, *live, "--policy", "online", needle="--weave-rom")
    reject(cmd, "--policy", "frozen", *load, "--save-policy", tmp / "x", needle="--weave-rom")
    bad = tmp / "bad.json"
    for content, msg in [('["stride/0",[]]', "invalid Stride model"),
                         ('["stride/1",[[[1],1,[[3,9]]]]]', "invalid Stride statistics"),
                         (" " * 1048577, "oversize Stride model")]:
        bad.write_text(content)
        reject(cmd, "--policy", "online", "--load-policy", bad, needle=msg)
    print("Stride Recall resumed, verified, rejected mismatches, truncation and bad models")


with TemporaryDirectory() as scratch:
    check(sys.argv[1], sys.argv[2], Path(sys.argv[3]), Path(scratch))
