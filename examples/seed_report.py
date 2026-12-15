"""Check a seed_cpu.json experiment and render it offline. Standard library only."""
import argparse
import base64
import hashlib
import json
import math
from pathlib import Path


def check(player, seed):
    assert player["status"] == "verified"
    if player["memory"]:
        assert not player["turns"] and player["requests"] == 0
        assert player["probes"] == 1 and player["frames"] == player["finish"]
    else:
        assert player["probes"] == 9 * len(player["turns"])
        pending = [0]
        total = 0
        nodes = player["nodes"]
        assert len(nodes) == player["states"]
        for n, t in enumerate(player["turns"], 1):
            def priority(slot):
                return hashlib.sha256(f"planning-v1/{seed}/{n}/{slot}".encode()).digest()
            options = pending[:8]
            expected = [options[i] for i in sorted(range(len(options)), key=priority)]
            assert t["menu"] == expected and t["turn"] == n
            assert 0 <= t["choice"] < len(expected)
            selected = expected[t["choice"]]
            assert t["selected"] == selected and len(t["targets"]) == 9
            assert all(0 <= v < len(nodes) for v in t["targets"])
            pending.remove(selected)
            total += 9 * (len(nodes[selected]["route"]) + 1)
            before = 1 + sum(event["new"] for event in player["turns"][:n-1])
            pending.extend(range(before, before + t["new"]))
        assert total == player["frames"]
    if player["group"] == "Local":
        calls = player["cpu"]["calls"]
        turns = [t for t in player["turns"] if len(t["menu"]) > 1]
        assert len(calls) == player["requests"] == len(turns)
        for c, t in zip(calls, turns):
            assert c["turn"] == t["turn"] and len(c["logits"]) == len(t["menu"])
            assert all(math.isfinite(v) for v in c["logits"])
            assert c["choice"] == t["choice"] == c["logits"].index(max(c["logits"]))
    if player["finish"] is not None:
        assert player["finish"] == len(player["film"]) == len(player["events"]) == len(player["route"])
        assert 1 <= player["first_probe"] <= player["probes"]


def render(raw, target):
    data = json.loads(raw.read_text())
    images = data["images"]
    for png in images:
        assert base64.b64decode(png, validate=True).startswith(b"\x89PNG\r\n\x1a\n")
    seen = {}
    experiments = set()
    for report in data["sets"]:
        key = (report["profile"], report["seed"])
        assert (key, report["phase"]) not in experiments
        experiments.add((key, report["phase"]))
        assert report["phase"] in ("cold", "retry")
        assert len(report["players"]) == 5
        assert len({p["name"] for p in report["players"]}) == 5
        for p in report["players"]:
            check(p, report["seed"])
            for node in p.get("nodes", []):
                assert 0 <= node["png"] < len(images)
            if "film" in p:
                assert all(0 <= i < len(images) for i in p["film"])
            trial = key + (p["name"],)
            if report["phase"] == "cold":
                assert trial not in seen and not p["memory"]
                seen[trial] = p
            else:
                old = seen.pop(trial)
                assert bool(p["memory"]) == (old["finish"] is not None)
                if p["memory"]:
                    assert all(p[k] == old[k] for k in ("route", "events", "film", "finish"))
    assert not seen and len(data["sets"]) == 12
    template = Path(__file__).resolve().parents[1] / "apps/studio/src/planning.html"
    payload = json.dumps(data, separators=(",", ":"), allow_nan=False).replace("<", "\\u003c")
    with target.open("x") as f:
        f.write(template.read_text().replace("__PLANS__", payload, 1))
    print("Seed report passed: verified menus, decoder choices, frame counts and route reuse")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("raw", type=Path)
    parser.add_argument("html", type=Path)
    args = parser.parse_args()
    render(args.raw, args.html)
