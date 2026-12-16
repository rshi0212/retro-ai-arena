"""Reproduce training, live early exits, rejected goals and journal boundaries."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "examples"))
from weave import invoke


def reject(cmd, *args, needle):
    p = subprocess.run([*cmd, *args], capture_output=True, text=True, timeout=90)
    assert p.returncode and not p.stdout and needle in p.stderr, (args, p.stderr[-500:])


def evidence(row):
    return {k: v for k, v in row.items() if k not in ["replays", "execution", "memory", "limit"]}


def exercise(studio, host, out, tmp):
    data = json.loads((out / "Beacon.json").read_text())
    cases = {r["id"]: r for r in data["cases"]}
    carts = {}
    for seed in [*data["train"], 37, 47, 101, 128]:
        cart = tmp / f"{seed}.nes"
        subprocess.run([host, "--make-rom", "weave", str(seed), cart], check=True)
        carts[seed] = cart

    teach = [studio, host, "--learn-goal"]
    trained = tmp / "new.json"
    repeat = invoke(teach, trained, *(carts[i] for i in data["train"]))
    assert [data["train"][i] for i in repeat["eligible_indices"]] == data["examples"]
    assert repeat["trials"] == data["training_probes"]
    assert repeat["visual_frames"] == data["training_visual_frames"]
    assert trained.read_bytes() == (out / "Beacon-goal.json").read_bytes()
    assert repeat["sha256"] == data["template_sha256"] == sha256(trained.read_bytes()).hexdigest()
    print("Independent training matched", repeat, flush=True)
    reject(teach, trained, carts[6], carts[8], needle="--learn-goal")
    denied = tmp / "denied.json"
    reject(teach, denied, carts[6], carts[6], needle="duplicate")
    reject(teach, denied, carts[202], carts[128], needle="insufficient")
    assert not denied.exists()

    goal = ["--goal", trained]
    online = ["--policy", "online", "--load-policy", out / "Stride-model.json"]

    def command(n):
        return [studio, host, "--weave-rom", carts[n], "--engine", "snapshot"]

    demo = {}
    for seed in [37, 47, 101, 128]:
        cmd = command(seed)
        case = cases[seed]
        baseline = invoke(cmd)
        assert baseline["trials"] == case["full"] and baseline["frames"] == case["frames"]
        for name, flags in [("visual", []), ("combined", online)]:
            row = invoke(cmd, *goal, *flags)
            arm = case[name]
            gate = row["goal"]
            assert row["stop"] == "candidate" and not row["sinks"] and not row["phrases"]
            assert row["trials"] == arm["probes"] and row["frames"] == arm["frames"]
            assert gate["visual_frames"] == arm["visual_frames"]
            assert gate["verdict"] == ("unscored" if seed == 128 else "verified")
            assert gate["candidate"] == row["reviews"][0]["node"]
            assert row["reviews"][0] in baseline["reviews"]
            for v, (length, at, score, result) in zip(gate["checks"], arm["checks"], strict=True):
                assert len(row["nodes"][v["node"]]["route"]) == length
                assert (v["at"], v["support"], v["matched"]) == (at, score, result)
            print("Studio Beacon", seed, name, row["trials"], gate["verdict"], flush=True)
        if seed == 128:
            for outcome in baseline["reviews"]:
                key = "trap" if len(outcome["route"]) == 1 else "goal"
                demo[key] = dict(route=outcome["route"], image=outcome["images"][-1])
    assert set(demo) == {"trap", "goal"}
    demo["id"] = 128
    encoded = json.dumps(demo, separators=(",", ":"))
    (out / "Beacon-demo.json").write_text(encoded + "\n", encoding="utf-8", newline="\n")
    for i in range(0, len(encoded), 800):
        print("Beacon demo", encoded[i:i+800], flush=True)

    # The first closed node at 72 is a trap. The final edge that establishes
    # the other self-loop counts even if it exactly exhausts the budget.
    cache = ["--memory", tmp / "checkpoint"]
    cutoff = cases[128]["visual"]["probes"]
    for limit, n in [(71, 0), (72, 1), (cutoff - 1, 1)]:
        row = invoke(cmd, *goal, *cache, "--probes", str(limit))
        assert row["stop"] == "budget" and not row["reviews"]
        assert len(row["goal"]["checks"]) == n and row["goal"]["candidate"] is None
    stopped = invoke(cmd, *goal, *cache, "--probes", str(cutoff))
    assert stopped["memory"]["fresh"] == 1
    repeat = invoke(cmd, *goal, *cache, "--verify-memory")
    assert repeat["memory"]["verified"] == cutoff and repeat["memory"]["fresh"] == 0
    assert evidence(repeat) == evidence(stopped) == evidence(invoke(cmd, *goal))
    reject(cmd, *cache, needle="different experiment")
    bad = tmp / "bad.json"
    bad.write_text(json.dumps(["beacon/1", 2, [[i, 15] for i in range(8)]]))
    reject(cmd, *cache, "--goal", bad, needle="different experiment")
    resumed = invoke(cmd, *goal, *cache, "--finish-map")
    assert resumed["memory"]["restored"] == cutoff and resumed["stop"] == "complete"
    assert resumed["execution"]["probe_sha256"] == baseline["execution"]["probe_sha256"]
    assert {k:v for k,v in evidence(resumed).items() if k != "goal"} == evidence(baseline)

    # An intentionally misleading background signature must never award a win.
    wrong = invoke(command(202), "--goal", bad)
    assert wrong["stop"] == "candidate" and wrong["goal"]["verdict"] == "rejected"
    assert not wrong["reviews"][0]["finish"] and not wrong["phrases"]
    print("Untrusted template submitted a losing route; independent replay rejected it")
    for content, message in [
        ('["beacon/9",2,[]]', "unknown Beacon version"),
        ('["beacon/1",2,[[1,2]]]', "invalid or insufficient"),
        ('["beacon/1",2,[[1,2],[1,2],[2,2],[3,2],[4,2],[5,2],[6,2],[7,2]]]', "insufficient"),
        (" " * 1048577, "oversize Beacon file"),
    ]:
        bad.write_text(content)
        reject(cmd, "--goal", bad, needle=message)
    for flags in [goal + ["--singles"], goal + goal, ["--finish-map"],
                  goal + ["--save-prior", denied], goal + online + ["--save-policy", denied]]:
        reject(cmd, *flags, needle="--weave-rom")
    assert not denied.exists()
    print("Beacon boundaries, input checks, cold judge, strict recall and finish-map passed")


with TemporaryDirectory() as root:
    exercise(sys.argv[1], sys.argv[2], Path(sys.argv[3]), Path(root))
