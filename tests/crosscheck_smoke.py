"""Verify the opt-in search against the paired experiment through real host processes."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from regions_smoke import invoke, reject
from crosscheck import encode, STYLES


def check(studio, host, out, carts, temp):
    data = json.loads((out / "Crosscheck.json").read_bytes())
    rows = {r["id"]: r for r in data["cases"]}
    template = out / "Beacon-goal.json"
    model = out / "Context-model.json"
    assert sha256(template.read_bytes()).hexdigest() == data["template_sha256"]
    assert sha256(model.read_bytes()).hexdigest() == data["model_sha256"]
    goal = ["--goal", template, "--goal-mode", "fusion"]
    context = ["--context", model]

    def path(style, seed):
        return carts / f"{style}-{seed}.nes"

    def command(style, seed):
        return [studio, host, "--weave-rom", path(style, seed), "--engine", "snapshot",
                "--singles", *goal, *context]

    def verify(style, seed, depth):
        run = invoke(command(style, seed), "--challenge", str(depth))
        base, expected = (rows[seed][style][k] for k in [0, depth])
        info = run["goal"]
        report = info["challenge"]
        assert report["format"] == "challenge/1" and report["depth"] == depth
        assert report["first_at"] == base["trials"]
        assert info["context"]["sha256"] == data["model_sha256"]
        assert "audit" not in info["context"] and not run["sinks"] and not run["phrases"]
        assert all(run[k] == expected[k] for k in ("trials", "frames", "stop"))
        assert len(info["checks"]) == expected["checks"]
        assert all(info[k] == expected[k] for k in ("visual_frames", "control_frames"))
        for key in ("frames", "trials", "visual_frames", "control_frames"):
            field = "extra_probes" if key == "trials" else "extra_" + key
            assert report[field] == expected[key]-base[key]
        hits = [c for c in info["checks"] if c["matched"]]
        assert report["nodes"] == [c["node"] for c in hits]
        for hit, (route, at, _) in zip(hits, expected["hits"], strict=True):
            node = run["nodes"][hit["node"]]
            assert node["route"] == route and hit["at"] == at
            assert node["edges"] == [hit["node"]] * 9
        anchor = run["nodes"][report["anchor"]]
        assert anchor["route"] == expected["hits"][0][0][:-depth]
        if expected["status"] == "ambiguous":
            assert report["status"] == "ambiguous" and info["candidate"] is None
            assert not run["reviews"] and info["verdict"] == "not-submitted"
        else:
            assert report["status"] == "local-only" and info["candidate"] == hits[0]["node"]
            assert len(run["reviews"]) == 1 and run["reviews"][0]["replays"] == 2
            assert info["verdict"] == ("verified" if style == "clean" and seed in [37, 165] else "unscored")
        return run

    for style in STYLES:
        depth = max(1, STYLES.index(style)-2)
        verify(style, 1, depth)
        verify(style, 37, max(depth-1, 1))
        verify(style, 165, depth)
    print("Live costs and candidate handling match all seven Relay conditions", flush=True)
    demo = {}
    for style in STYLES[3:]:
        depth = STYLES.index(style)-2
        hits = rows[1][style][depth]["hits"]
        clips = []
        for keys, _, _ in hits:
            item = invoke([studio, host, "--check-goal", path(style, 1), template, json.dumps(keys)], *context)
            assert item["check"]["matched"] and not item.get("verdict")
            assert len(item["images"]) == len(keys)+2
            clips.append(item["images"])
        assert len(clips) == 2 and clips[0] == clips[1]
        demo[style] = clips[0]
    (out / "Crosscheck-demo.json").write_bytes(encode(demo) + b"\n")

    cmd = command("twin", 1)
    mode = ["--challenge", "1"]
    cache = ["--memory", temp / "cache"]
    first, end = [rows[1]["twin"][i]["trials"] for i in [0, 1]]
    for n in [first-1, first, end-1]:
        run = invoke(cmd, *mode, *cache, "--probes", str(n))
        g = run["goal"]
        assert run["stop"] == "budget" and not run["reviews"]
        assert g["verdict"] == "not-submitted" and g["candidate"] is None
        assert g["challenge"]["status"] == "incomplete"
        assert len(g["challenge"]["nodes"]) == int(n >= first)
    reject(cmd, *cache, needle="different experiment")
    reject(cmd, *cache, "--challenge", "2", needle="different experiment")
    resumed = invoke(cmd, *mode, *cache, "--probes", str(end))
    assert resumed["stop"] == "ambiguous" and resumed["memory"]["fresh"] == 1
    strict = invoke(cmd, *mode, *cache, "--verify-memory")
    assert strict["memory"]["verified"] == end
    assert strict["goal"] == resumed["goal"] == verify("twin", 1, 1)["goal"]
    assert strict["execution"]["probe_sha256"] == resumed["execution"]["probe_sha256"]
    for flags in [["--challenge", v] for v in ["-1", "0", "32", "1.1"]] + [
        [*mode, "--finish-map"], [*mode, *mode], ["--challenge"]]:
        reject(cmd, *flags, needle="--weave-rom")
    reject(cmd[:6], *mode, needle="--weave-rom")
    # Original mixed-input planner and Stride also support local search.
    rom = temp / "pulse.nes"
    subprocess.run([host, "--make-rom", "pulse", "37", rom], check=True)
    mixed = [studio, host, "--weave-rom", rom, "--engine", "snapshot", *goal, "--policy", "online"]
    run = invoke(mixed, *mode)
    assert run["goal"]["verdict"] == "verified" and run["goal"]["challenge"]["extra_probes"] > 0
    assert len(run["nodes"][0]["edges"]) == 35
    cut = invoke(mixed, *mode, "--probes", str(run["trials"]-1))
    assert cut["stop"] == "budget" and cut["goal"]["candidate"] is None and not cut["reviews"]
    assert invoke(mixed, *mode, "--probes", str(run["trials"]))["goal"] == run["goal"]
    print("Identical renderings, strict Recall, both budget boundaries, mode isolation and mixed Stride passed")


if __name__ == "__main__":
    with TemporaryDirectory() as tmp:
        check(sys.argv[1], sys.argv[2], Path(sys.argv[3]), Path(sys.argv[4]), Path(tmp))
