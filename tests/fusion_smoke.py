"""Cross-check Fusion and the standalone diagnostic using the real process boundary."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from regions_smoke import invoke, reject


def verify(actual, expected):
    for field in ["strict", "support", "matched"]:
        assert actual[field] == expected[field]
    assert actual["support"] == sum(region["pixels"] for region in actual["regions"])
    counts = actual["contrast"]
    if counts is None:
        assert expected["contrast"] is None
    else:
        assert [counts[k] for k in ("prefix", "last", "joint")] == expected["contrast"]


def check(studio, host, out, carts, tmp):
    data = json.loads((out / "Fusion.json").read_text())
    cases = {(r["game"], r["id"]): r for r in data["cases"]}
    goal = out / "Beacon-goal.json"
    assert data["template_sha256"] == sha256(goal.read_bytes()).hexdigest()
    mode = ["--goal", goal, "--goal-mode", "fusion"]

    def command(cart):
        return [studio, host, "--weave-rom", cart, "--engine", "snapshot"]

    def search(cart, expected, registered=False):
        run = invoke(command(cart), *mode)
        gate = run["goal"]
        assert gate["mode"] == "fusion/1" and gate["sha256"] == data["template_sha256"]
        assert run["trials"] == expected["probes"] and run["frames"] == expected["frames"]
        assert gate["control_processes"] == expected["controls"]
        for k in ("control_frames", "visual_frames"):
            assert gate[k] == expected[k]
        for check, ref in zip(gate["checks"], expected["checks"], strict=True):
            assert check["at"] == ref["at"]
            assert len(run["nodes"][check["node"]]["route"]) == ref["length"]
            verify(check, ref)
        if expected["correct"]:
            assert run["stop"] == "candidate" and not run["sinks"] and not run["phrases"]
            assert gate["verdict"] == ("verified" if registered else "unscored")
            assert gate["candidate"] == run["reviews"][0]["node"]
        else:
            assert run["stop"] == "complete" and gate["verdict"] == "not-submitted"
        assert all(v["replays"] == 2 for v in run["reviews"])
        return run

    for game in ["Weave", "Pulse", "Tempo"]:
        study = cases[game, 37]
        for style in ("mixed", "damaged"):
            search(carts / f"{game}-37-{style}.nes", study[style])
        search(carts / f"{game}-37-original.nes", study["mixed"], registered=True)
        print(game, "live reviews, control counts and damaged images passed", flush=True)

    pulse = tmp / "pulse7.nes"
    subprocess.run([host, "--make-rom", "pulse", "7", pulse], check=True)
    hit = search(pulse, cases["Pulse", 7]["mixed"])
    cmd = command(pulse)
    cache = ["--memory", tmp / "history"]
    cutoff = hit["trials"]
    partial = invoke(cmd, *mode, *cache, "--probes", str(cutoff - 1))
    assert partial["stop"] == "budget" and partial["goal"]["control_frames"] == 0
    assert not partial["reviews"]
    for other in ["exact", "regions"]:
        reject(cmd, *cache, "--goal", goal, "--goal-mode", other, needle="different experiment")
    recovered = invoke(cmd, *cache, *mode, "--probes", str(cutoff))
    assert recovered["memory"]["fresh"] == 1 and recovered["goal"] == hit["goal"]
    strict = invoke(cmd, *cache, *mode, "--verify-memory")
    assert strict["memory"]["verified"] == cutoff and strict["goal"] == hit["goal"]
    full = invoke(cmd, *cache, *mode, "--finish-map")
    base = invoke(cmd, "--goal", goal, "--goal-mode", "regions")
    assert full["stop"] == base["stop"] == "complete"
    assert full["execution"]["probe_sha256"] == base["execution"]["probe_sha256"]
    assert full["goal"]["control_frames"] == 10 and full["reviews"] == base["reviews"]
    assert base["goal"]["checks"][0]["support"] == 64
    online = invoke(command(carts / "Weave-37-original.nes"), *mode, "--policy", "online")
    assert online["goal"]["verdict"] == "verified" and online["goal"]["control_processes"] == 2

    demo = {}
    diagnose = [studio, host, "--check-goal"]

    def capture(label, cart, route, expected):
        item = invoke(diagnose, cart, goal, json.dumps(route))
        assert item["format"] == "fusion-diagnostic/1" and item["route"] == route
        assert item["sha256"] == sha256(cart.read_bytes()).hexdigest()
        assert item["template_sha256"] == data["template_sha256"]
        assert "verdict" not in item and "candidate" not in item
        assert item["visual_frames"] == len(item["images"]) == len(route) + 2
        assert all(f.startswith("iVBOR") for f in item["images"])
        assert item["control_processes"] == (2 if expected["contrast"] is not None else 0)
        assert item["control_frames"] == item["control_processes"] * item["visual_frames"]
        verify(item["check"], expected)
        # Control probes in Studio are RAM-only. Render separate illustrative
        # replays after the decision, outside the measured search.
        if item["control_processes"]:
            item["comparisons"] = []
            for keys in [[0] * (len(route) - 1) + route[-1:], route[:-1] + [0]]:
                replay = invoke(diagnose, cart, goal, json.dumps(keys))
                assert replay["route"] == keys and replay["sha256"] == item["sha256"]
                assert len(replay["images"]) == len(item["images"])
                assert not replay["check"]["matched"]
                item["comparisons"].append(replay["images"])
            assert item["comparisons"][1][:-3] == item["images"][:-3]
        demo[label] = item

    sample = cases["Weave", 128]
    routes = json.loads((carts / "weave-routes.json").read_text())
    assert routes["late"][:-1] == routes["win"][:-1] and routes["late"][-1] != routes["win"][-1]
    for label in ["late", "short"]:
        capture(label, carts / "weave-loss.nes", routes[label], sample[label])
    capture("win", carts / "weave-loss.nes", routes["win"], sample["mixed"]["checks"][-1])
    assert demo["win"]["images"][:-3] == demo["late"]["images"][:-3]
    capture("pulse", pulse, hit["reviews"][0]["route"], cases["Pulse", 7]["mixed"]["checks"][-1])
    assert demo["pulse"]["images"][:-2] == hit["reviews"][0]["images"]
    capture("relay", carts / "relay-loss.nes", json.loads((carts / "relay-route.json").read_text()),
            dict(data["relay"])[37])
    capture("damaged", carts / "Weave-128-damaged.nes", routes["win"],
            next(c for c in sample["damaged"]["checks"] if c["win"]))
    for route in ["[]", "[48]", "[7]", "[256]", "[1.1]", " " * 1025, json.dumps([1] * 32)]:
        reject(diagnose, pulse, goal, route, needle="--check-goal")
    (out / "Fusion-demo.json").write_text(json.dumps(demo, separators=(",", ":")) + "\n",
                                          encoding="utf-8", newline="\n")
    print("Matched late loss, Relay counterexample, return of a lamp, Recall and independent reviews")


if __name__ == "__main__":
    with TemporaryDirectory() as root:
        check(sys.argv[1], sys.argv[2], Path(sys.argv[3]), Path(sys.argv[4]), Path(root))
