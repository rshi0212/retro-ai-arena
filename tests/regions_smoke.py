"""Check the paired matrix in real Studio processes and capture the reviewed images."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "examples"))
from regions import GAMES, MODES, STYLES
from weave import invoke


def reject(cmd, *args, needle):
    p = subprocess.run([*cmd, *args], capture_output=True, text=True, timeout=60)
    assert p.returncode and not p.stdout and needle in p.stderr, (args, p.stderr[-500:])


def check(studio, host, out, carts, tmp):
    data = json.loads((out / "Regions.json").read_text())
    cases = {(r["game"], r["id"]): r for r in data["cases"]}
    assert len(cases) == 736 and sum(bool(r["decoy"]) for r in cases.values()) == 112
    assert all(r["decoy"] == [64, 101] for r in cases.values() if r["decoy"])
    template = out / "Beacon-goal.json"
    assert sha256(template.read_bytes()).hexdigest() == data["template_sha256"]
    goal = ["--goal", template]
    flexible = [*goal, "--goal-mode", "regions"]

    def command(cart):
        return [studio, host, "--weave-rom", cart, "--engine", "snapshot"]

    def verify(cmd, game, seed, style, mode):
        expected = cases[game, seed]["styles"][style][mode]
        run = invoke(cmd, *goal, "--goal-mode", mode)
        info = run["goal"]
        assert run["trials"] == expected["probes"] and run["frames"] == expected["frames"]
        assert info["visual_frames"] == expected["visual_frames"]
        assert info.get("mode") == ("regions/1" if mode == "regions" else None)
        for row, (length, at, score, _) in zip(info["checks"], expected["checks"], strict=True):
            assert len(run["nodes"][row["node"]]["route"]) == length
            assert (row["at"], row["support"], row["matched"]) == (at, score, score == data["points"])
            if mode == "regions":
                assert sum(p["pixels"] for p in row["regions"]) == score
                for region in row["regions"]:
                    x, y, w, h = region["bounds"]
                    assert 0 <= x < x + w <= 256 and 0 <= y < y + h <= 240
        if expected["correct"] is None:
            assert run["stop"] == "complete" and info["verdict"] == "not-submitted"
        else:
            assert expected["correct"] and run["stop"] == "candidate"
            assert not run["sinks"] and not run["phrases"]
            assert info["candidate"] == run["reviews"][0]["node"]
            registered = style == "original" and seed == 37
            assert info["verdict"] == ("verified" if registered else "unscored")
        assert all(r["replays"] == 2 for r in run["reviews"])
        return run

    demo = {}
    for game in GAMES:
        demo[game] = {}
        for style in STYLES:
            cmd = command(carts / f"{game}-37-{style}.nes")
            exact, moved = [verify(cmd, game, 37, style, m) for m in MODES]
            assert exact["reviews"] == moved["reviews"]
            if style == "original":
                assert exact == invoke(cmd, *goal)
            else:
                assert moved["profile"] is None and moved["reviews"][0]["finish"] is None
            review, = moved["reviews"]
            demo[game][style] = dict(image=review["images"][-1],
                                     regions=moved["goal"]["checks"][-1]["regions"])
        print(game, "matched both modes on all six renderings", flush=True)

    # Pulse 7 revisits a previously lit lamp. Keep the whole three-frame example.
    pulse = tmp / "pulse.nes"
    subprocess.run([host, "--make-rom", "pulse", "7", pulse], check=True)
    missed = verify(command(pulse), "Pulse", 7, "original", "regions")
    assert missed["goal"]["checks"][0]["support"] == 64 and missed["stop"] == "complete"
    demo["miss"] = missed["reviews"][0]["images"]
    assert len(demo["miss"]) == 3

    cmd = command(carts / "Weave-128-mixed.nes")
    expected = verify(cmd, "Weave", 128, "mixed", "regions")
    baseline = verify(cmd, "Weave", 128, "mixed", "exact")
    cutoff = expected["trials"]
    cache = ["--memory", tmp / "history"]
    row = invoke(cmd, *flexible, *cache, "--probes", str(cutoff - 1))
    assert row["stop"] == "budget" and not row["reviews"]
    assert len(row["goal"]["checks"]) == 1 and not row["goal"]["checks"][0]["matched"]
    reject(cmd, *goal, *cache, needle="different experiment")
    hit = invoke(cmd, *flexible, *cache, "--probes", str(cutoff))
    assert hit["goal"] == expected["goal"] and hit["memory"]["fresh"] == 1
    strict = invoke(cmd, *flexible, *cache, "--verify-memory")
    assert strict["memory"]["verified"] == cutoff and strict["reviews"] == hit["reviews"]
    full = invoke(cmd, *flexible, *cache, "--finish-map")
    assert full["memory"]["restored"] == cutoff and full["stop"] == "complete"
    assert full["execution"]["probe_sha256"] == baseline["execution"]["probe_sha256"]
    assert full["reviews"] == baseline["reviews"] and full["goal"]["candidate"] is None
    for flags in [["--goal-mode", "regions"], [*goal, "--goal-mode", "unknown"],
                  [*flexible, "--goal-mode", "exact"]]:
        reject(cmd, *flags, needle="--weave-rom")
    weak = tmp / "single.json"
    weak.write_text(json.dumps(["beacon/1", 2, [[i, i % 2] for i in range(8)]]))
    reject(cmd, "--goal", weak, "--goal-mode", "regions", needle="multiple Beacon regions")
    (out / "Regions-demo.json").write_text(json.dumps(demo, separators=(",", ":")) + "\n",
                                           encoding="utf-8", newline="\n")
    print("Cross-game transfer, missed lamp, strict recall, exact budgets and mode isolation passed")


if __name__ == "__main__":
    with TemporaryDirectory() as root:
        check(sys.argv[1], sys.argv[2], Path(sys.argv[3]), Path(sys.argv[4]), Path(root))
