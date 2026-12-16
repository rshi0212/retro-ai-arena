"""Independently compare both split histories and exercise Studio resumption."""
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

from regions_smoke import invoke, reject


def run(studio, host, log, source, out):
    cases = json.loads((source/"Prism.json").read_bytes())["cases"]
    batch = [json.loads(s[8:]) for s in log.read_text().splitlines() if s.startswith("Cascade ")]
    assert len(batch) == len(cases) == 224
    for row, old in zip(batch, cases, strict=True):
        assert row["id"] == old["id"]
        r, previous = row["double"], old["double"]
        p, first = r.pop("prism"), previous["prism"]
        r["second"] = p
        assert first["reason"] == "residual" and p["reason"] == "repaired"
        assert p["start"] == previous["trials"] and p["frames"] == previous["frames"]
        a, b = first["split"], p["split"]
        assert a["key"] != b["key"] and a["parent"] == b["parent"] and a["original"] == b["original"]
        assert b["added"] == a["added"]+1
        assert r["hits"] == previous["hits"] and r["hits"][p["nodes"].index(p["selected"])][2]
        assert len(p["diagnostics"]) == 20 and len(p["replay"]) in (8, 16)
        assert r["trials"] == p["start"]+20+len(p["replay"])
        assert r["frames"] == p["frames"]+sum(len(t[0]) for t in p["diagnostics"]+p["replay"])
        aliases = {a["added"]: a["original"], b["added"]: b["original"]}
        for i, (keys, predicted, actual) in enumerate(p["replay"]):
            assert aliases.get(predicted, predicted) == actual
            if i < len(first["replay"]):
                prior = first["replay"][i]
                assert (keys, actual) == (prior[0], prior[2])
        assert p["replay"][len(first["replay"])-1][1] == b["added"]
        r["first"] = first
    print("Cascade", len(batch), sum(t["double"]["trials"] for t in batch))
    out.mkdir(exist_ok=True)
    (out/"Cascade.json").write_text(json.dumps(batch, separators=(",", ":"), sort_keys=True)+"\n")
    with TemporaryDirectory() as tmp:
        def command(cart):
            return [studio, host, "--weave-rom", source/cart, "--engine", "snapshot", "--singles",
                    "--goal", source/"Beacon-goal.json", "--goal-mode", "fusion",
                    "--context", source/"Context-model.json"]
        args = command("double-1.nes") + ["--memory", tmp]
        mode = ["--challenge", "cascade"]
        for n in [163, 182, 183, 198]:
            cut = invoke(args, *mode, "--probes", str(n))
            assert cut["stop"] == "budget" and not cut["reviews"] and cut["trials"] == n
            assert (len(cut["nodes"]) == 16) == (n >= 183)
        reject(args, "--challenge", "prism", needle="different experiment")
        done = invoke(args, *mode, "--verify-memory", "--probes", "199")
        assert done["memory"]["verified"] == 198 and done["memory"]["fresh"] == 1
        ch = done["goal"]["challenge"]
        assert ch["format"] == "cascade/1" and done["goal"]["candidate"] == 9
        assert ch["second"]["split"]["added"] == 15 and len(ch["second"]["replay"]) == 16
        assert done["nodes"][6]["edges"][-2:] == [14, 15]
        for filename in ("moving-1.nes", "delayed-1.nes", "alias-1.nes", "early-17.nes"):
            result = invoke(command(filename), *mode)
            assert result["goal"]["challenge"]["second"]["split"] is None
            assert bool(result["reviews"]) == filename.startswith(("alias", "early"))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
