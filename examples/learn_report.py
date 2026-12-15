"""Recompute graph diagnostics from a recorded experiment and build a standalone page."""
import argparse
import base64
from fractions import Fraction
import json
import math
from pathlib import Path

KEYS = [0, 1, 2, 4, 8, 16, 32, 64, 128]


def check(s, images):
    nodes, turns = s["nodes"], s["turns"]
    assert len(turns) == s["restored"] + s["new_rounds"] <= 16
    assert s["restored_probes"] == s["restored"] * 9
    assert s["verification_probes"] == s["new_probes"] == s["new_rounds"] * 9
    assert len(nodes) == s["states"] and nodes[0]["route"] == [0]*s["boot"]
    counts = [[0, 0] for _ in range(9)]
    pending = {0}
    found = 1
    calls = 0
    for i, turn in enumerate(turns):
        def estimate(idx):
            yes, total = counts[nodes[idx]["multiplicity"]]
            return [yes + 1, total + 2]

        def priority(idx):
            if s["provider"] != "builtin" or s["policy"] == "fifo":
                return idx
            value = Fraction(*estimate(idx)) if s["policy"] == "adaptive" else 0
            return -value, nodes[idx]["multiplicity"], idx

        menu = sorted(pending, key=priority)
        if s["provider"] != "builtin":
            menu = menu[:8]
        src = turn["id"]
        assert menu == turn["menu"] and src in pending and turn["estimate"] == estimate(src)
        assert turn["restored"] == (i < s["restored"])
        if s["provider"] == "builtin" or len(menu) == 1:
            assert src == menu[0]
        elif not turn["restored"]:
            calls += 1
            cpu = turn["cpu"]
            assert cpu["turn"] == i + 1 and len(cpu["logits"]) == len(menu)
            assert all(math.isfinite(v) for v in cpu["logits"])
            assert cpu["choice"] == cpu["logits"].index(max(cpu["logits"]))
            assert src == menu[cpu["choice"]]
        pending.remove(src)
        trials = turn["trials"]
        assert [t["key"] for t in trials] == KEYS
        assert not trials[0]["effects"] and trials[0]["pixels"] == 0
        targets = [t["target"] for t in trials]
        assert turn["responsive"] == (len(set(targets)) > 1)
        m = nodes[src]["multiplicity"]
        if m:
            counts[m][0] += int(turn["responsive"])
            counts[m][1] += 1
        for t in trials:
            dest = t["target"]
            assert 0 <= dest <= found
            if dest == found:
                assert nodes[dest]["multiplicity"] == targets[1:].count(dest)
                assert nodes[dest]["route"] == nodes[src]["route"] + [t["key"], 0]
                pending.add(dest)
                found += 1
            for e in t["effects"]:
                assert 0 <= e["offset"] < 2048
                a, b, c, d = e["values"]
                assert all(0 <= v <= 255 for v in e["values"]) and (a != b or c != d)
                assert e["kind"] == ("transient" if c == d else "delayed" if a == b else "persistent")
    assert found == len(nodes) and counts == s["counts"] and s["requests"] == calls
    for i, n in enumerate(nodes):
        assert n["expanded"] == (i not in pending) and 0 <= n["png"] < len(images)
    v = s["result"]
    if v["finish"] is not None:
        assert len(v["film"]) == len(v["route"]) == v["finish"]
        assert all(0 <= pos < len(images) for pos in v["film"])
        assert all(key in KEYS for key in v["route"])
        assert v["first_probe"] is None or 1 <= v["first_probe"] <= 9 * len(turns)


def render(raw, out):
    if not __debug__:
        raise SystemExit("run without -O to validate the record")
    data = json.loads(raw.read_text())
    for image in data["images"]:
        assert base64.b64decode(image, validate=True).startswith(b"\x89PNG\r\n\x1a\n")
    reports = {}
    for s in data["sets"]:
        check(s, data["images"])
        key = (s["sha256"], s["policy"], s["label"])
        assert key not in reports
        reports[key] = s
    for (sha, policy, label), s in reports.items():
        if label == "resume":
            old = reports[sha, policy, "first"]
            assert len(old["turns"]) == s["restored"]
            for a, b in zip(old["turns"], s["turns"]):
                expected = dict(a, restored=True)
                expected.pop("cpu", None)
                assert b == expected
            if policy == "adaptive":
                full = reports[sha, policy, "continuous"]
                assert full["result"] == s["result"] and full["nodes"] == s["nodes"]
                assert full["turns"] == [dict(t, restored=False) for t in s["turns"]]
    template = Path(__file__).resolve().parents[1] / "apps/studio/src/learn.html"
    payload = json.dumps(data, separators=(",", ":"), allow_nan=False).replace("<", "\\u003c")
    with out.open("x") as file:
        file.write(template.read_text().replace("__LEARN__", payload, 1))
    print("Relay report passed:", len(reports), "runs, verified effects, action menus, policies, CPU decisions and history")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("raw", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    render(args.raw, args.out)
