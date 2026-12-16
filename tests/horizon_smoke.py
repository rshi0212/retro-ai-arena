"""Replay real host probes, terminal checks and interrupted adaptive challenges."""
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from regions_smoke import invoke, reject
from horizon import STYLES, encode


def check(studio, host, out, carts, temp):
    study = json.loads((out / "Horizon.json").read_bytes())
    rows = {r["id"]: r for r in study["cases"]}
    template = out / "Beacon-goal.json"
    context = ["--context", out / "Context-model.json"]
    goal = ["--goal", template, "--goal-mode", "fusion"]
    auto = ["--challenge", "auto"]

    def path(style, seed):
        return carts / f"{style}-{seed}.nes"

    def command(style, seed):
        return [studio, host, "--weave-rom", path(style, seed), "--engine", "snapshot",
                "--singles", *goal, *context]

    def verify(style, seed, capped=False, *extra):
        first, _, _, expected, _, limited = rows[seed][style]
        if capped:
            expected = limited
        run = invoke(command(style, seed), *auto, *(["--probes", "100"] if capped else []), *extra)
        info, nodes = run["goal"], run["nodes"]
        row = info["challenge"]
        assert row["format"] == "horizon/1" and row["mode"] == "auto"
        assert info["context"]["sha256"] == study["model_sha256"]
        assert all(run[k] == expected[k] for k in ["trials", "frames", "stop"])
        assert all(info[k] == expected[k] for k in ["visual_frames", "control_frames"])
        assert len(info["checks"]) == expected["checks"]
        assert row["stages"] == expected["stages"]
        assert row["open"] == expected["open"] == sum(9-len(n["edges"]) for n in nodes)
        assert row["depth"] == (row["stages"][-1]["depth"] if row["stages"] else 0)
        hits = [c for c in info["checks"] if c["matched"]]
        assert row["nodes"] == [c["node"] for c in hits]
        for c, (keys, at, _) in zip(hits, expected["hits"], strict=True):
            assert nodes[c["node"]]["route"] == keys and c["at"] == at
        if hits:
            assert row["first_at"] == first["trials"]
            for s in row["stages"]:
                assert nodes[s["anchor"]]["route"] == first["hits"][0][0][:-s["depth"]]
            for k in ["trials", "frames", "control_frames", "visual_frames"]:
                assert row["extra_" + ("probes" if k == "trials" else k)] == expected[k] - first[k]
        if run["stop"] == "candidate":
            assert row["status"] == "unique" and not row["open"] and len(hits) == 1
            assert info["candidate"] == row["nodes"][0] and run["reviews"][0]["replays"] == 2
            assert info["verdict"] == ("verified" if style == "clean" and seed in [37, 165] else "unscored")
        else:
            assert row["status"] == expected["status"] and info["candidate"] is None
            assert info["verdict"] == "not-submitted" and not run["reviews"]
        if hits and run["stop"] == "budget":
            assert row["min_extra"] == expected["min_extra"] > run["limit"]-run["trials"]
        else:
            assert "min_extra" not in row
        return run

    clips = {}
    for style in STYLES:
        verify(style, 37)
        verify(style, 165, True)
        verify(style, 1)
        if style in STYLES[3:]:
            for keys, _, _ in rows[1][style][3]["hits"]:
                result = invoke([studio, host, "--check-goal", path(style, 1), template, json.dumps(keys)], *context)
                assert result["check"]["matched"] and not result.get("verdict")
                images = result["images"]
                assert len(images) == 8 and clips.setdefault(style, images) == images
    (out / "Horizon-demo.json").write_bytes(encode(clips) + b"\n")
    print("Horizon live probes, evidence, costs and matched replays agree in nine conditions", flush=True)

    for style in ["clean", "fork6"]:
        cmd = command(style, 37)
        cache = ["--memory", temp / style]
        target = rows[37][style][3]
        first, end = target["hits"][0][1], target["trials"]
        last = 0
        for n in [first-1, first, first+1, end-1]:
            cut = invoke(cmd, *auto, "--probes", str(n), *cache)
            assert last <= cut["trials"] <= n and cut["stop"] == "budget"
            assert cut["goal"]["candidate"] is None and not cut["reviews"]
            assert cut["memory"]["fresh"] == cut["trials"]-last
            last = cut["trials"]
            challenge = cut["goal"]["challenge"]
            if n >= first:
                assert last + challenge["min_extra"] > n
            else:
                assert last == n and "first_at" not in challenge
        reject(cmd, *cache, "--challenge", "4", needle="different experiment")
        reject(cmd, *cache, needle="different experiment")
        resumed = verify(style, 37, False, "--probes", str(end), *cache)
        assert resumed["memory"]["fresh"] == end-last
        audited = verify(style, 37, False, *cache, "--verify-memory")
        fresh = verify(style, 37)
        assert audited["memory"]["verified"] == end
        for r in [resumed, audited]:
            assert r["goal"] == fresh["goal"]
            assert r["execution"]["probe_sha256"] == fresh["execution"]["probe_sha256"]
    cmd = command("clean", 1)
    reject(cmd, *auto, "--finish-map", needle="--weave-rom")
    reject(cmd, *auto, "--challenge", "1", needle="--weave-rom")
    reject(cmd[:6], *auto, needle="--weave-rom")
    rom = temp / "pulse.nes"
    subprocess.run([host, "--make-rom", "pulse", "37", rom], check=True)
    mixed = [studio, host, "--weave-rom", rom, "--engine", "snapshot", *goal, "--policy", "online"]
    pulse = invoke(mixed, *auto)
    assert pulse["goal"]["verdict"] == "verified" and pulse["goal"]["challenge"]["status"] == "unique"
    assert all(len(n["edges"]) == 35 for n in pulse["nodes"])
    print("Horizon budget boundaries, strict Recall, mode isolation and mixed Stride passed")


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        check(sys.argv[1], sys.argv[2], Path(sys.argv[3]), Path(sys.argv[4]), Path(directory))
