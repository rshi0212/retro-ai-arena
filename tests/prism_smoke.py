"""Verify the actual redirected graph, controls and journal boundaries via Studio."""
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

from regions_smoke import invoke, reject
from prism import STYLES, DEMO, encode


def follow(nodes, keys, original=None):
    node = 0
    for key in keys:
        source = nodes[node]
        if original and node == original["parent"] and key == original["key"]:
            node = original["original"]
        else:
            node = source["edges"][source["keys"].index(key)]
    return node


def check(studio, host, out, carts, temp):
    study = json.loads((out / "Prism.json").read_bytes())
    cases = {row["id"]: row for row in study["cases"]}
    template = out / "Beacon-goal.json"
    context = ["--context", out / "Context-model.json"]
    mode = ["--challenge", "prism"]

    def path(style, seed):
        return carts / f"{style}-{seed}.nes"

    def command(style, seed, engine="snapshot"):
        return [studio, host, "--weave-rom", path(style, seed), "--engine", engine,
                "--singles", "--goal", template, "--goal-mode", "fusion", *context]

    def verify(style, seed, *extra):
        run = invoke(command(style, seed), *mode, *extra)
        arm = cases[seed][style]
        p, info, nodes = arm["prism"], run["goal"], run["nodes"]
        ch = info["challenge"]
        assert ch["format"] == "prism/1" and ch["mode"] == "prism"
        assert info["context"]["sha256"] == study["model_sha256"]
        assert all(ch[k] == p[k] for k in ("status", "reason", "nodes"))
        assert ch["fork"] == arm["fork"]
        assert info["candidate"] == p["selected"]
        assert all(run[k] == arm[k] for k in ("trials", "frames", "stop"))
        assert all(info[k] == arm[k] for k in ("visual_frames", "control_frames"))
        assert len(info["checks"]) == arm["checks"]
        assert ch["extra_probes"] + ch["map_trials"] == run["trials"]
        assert ch["extra_frames"] + ch["map_frames"] == run["frames"]
        audit = ch["refinement"]
        assert all(audit[k] == p[k] for k in ("start", "frames", "diagnostics", "split"))
        split = p["split"]
        for t in ch["tests"]:
            assert follow(nodes, t["keys"], split) == t["expected"]
        for t, (keys, predicted, observed) in zip(audit["replay"], p["replay"], strict=True):
            assert t == dict(keys=keys, expected=predicted, observed=observed)
            assert follow(nodes, keys) == predicted
        if split:
            assert [ch["tests"][-1][k] for k in ("keys", "expected", "observed")] == arm["failure"]
            original, added = split["original"], split["added"]
            parent = nodes[split["parent"]]
            edge = parent["edges"][parent["keys"].index(split["key"])]
            assert edge == (original if added is None else added)
            canonical = nodes[original]["route"]
            assert follow(nodes, canonical) == original
            assert follow(nodes, [*canonical, 0, split["witness"]]) != original
            if added is not None:
                assert added == len(nodes)-1 and nodes[added]["edges"] == [added]*9
                assert nodes[added]["route"] == parent["route"]+[split["key"]]
                assert nodes[added]["first"] == p["start"]+len(p["diagnostics"])
                assert info["checks"][-1]["node"] == added and not info["checks"][-1]["matched"]
            if p["reason"] == "repaired":
                assert len(audit["replay"]) == ch["planned"]
                assert follow(nodes, arm["failure"][0]) == added
        if p["selected"] is None:
            assert not run["reviews"] and info["verdict"] == "not-submitted"
        else:
            review, = run["reviews"]
            assert review["node"] == p["selected"] and review["replays"] == 2
            assert info["verdict"] == ("verified" if style == "clean" and seed in [37, 165] else "unscored")
        return run

    for style in STYLES:
        verify(style, 37)
        if style in DEMO:
            verify(style, 165)
    print("Prism live graph, control responses and replay costs match all seventeen conditions", flush=True)

    images, demos = {}, {}
    for style, seed in DEMO.items():
        arm = cases[seed][style]
        p = arm["prism"]
        run = verify(style, seed)
        split = p["split"]
        canonical = run["nodes"][split["original"]]["route"]
        other = p["diagnostics"][0][0]
        assert canonical[:-1] == other[:-1]
        tail = [0, split["witness"]]
        if style in ("moving", "delayed"):
            tail = p["diagnostics"][-1][0][len(other):]
        videos = []
        for prefix in (canonical, other):
            cmd = [studio, host, "--check-goal", path(style, seed), template, json.dumps(prefix+tail)]
            clip = invoke(cmd, *context)["images"]
            assert len(clip) == len(prefix+tail)+2
            videos.append([images.setdefault(img, len(images)) for img in clip])
        assert videos[0][:len(other)] == videos[1][:len(other)]
        assert videos[0][-1] != videos[1][-1]
        demos[style] = dict(seed=seed, canonical=canonical, alternate=other, tail=tail, videos=videos)
        (out / path(style, seed).name).write_bytes(path(style, seed).read_bytes())
    (out / "Prism-demo.json").write_bytes(encode(dict(images=list(images), demos=demos)) + b"\n")
    (out / "LICENSE").write_bytes((Path(__file__).resolve().parents[1] / "LICENSE").read_bytes())

    for style in ("alias", "early", "double"):
        seed = DEMO[style]
        cmd = command(style, seed)
        arm = cases[seed][style]
        p = arm["prism"]
        start, end = p["start"], arm["trials"]
        added_at = start + len(p["diagnostics"])
        cache = ["--memory", temp / style]
        last = 0
        for n in (start-1, start, added_at-1, added_at, end-1):
            cut = invoke(cmd, *mode, *cache, "--probes", str(n))
            ch = cut["goal"]["challenge"]
            assert cut["trials"] == n and cut["stop"] == "budget"
            assert ch["status"] == "incomplete" and not cut["reviews"] and cut["goal"]["candidate"] is None
            assert (len(cut["nodes"]) > p["split"]["added"]) == (n >= added_at)
            assert cut["memory"]["fresh"] == n-last
            last = n
        reject(cmd, "--challenge", "pivot", *cache, needle="different experiment")
        resumed = verify(style, seed, *cache, "--probes", str(end))
        assert resumed["memory"]["fresh"] == 1
        strict = verify(style, seed, *cache, "--verify-memory")
        assert strict["memory"]["verified"] == end
        other = invoke(command(style, seed, "session"), *mode)
        for r in (strict, other):
            assert r["goal"] == resumed["goal"] and r["nodes"] == resumed["nodes"]
            assert r["execution"]["probe_sha256"] == resumed["execution"]["probe_sha256"]
    cmd = command("alias", 1)
    reject(cmd, *mode, "--finish-map", needle="--weave-rom")
    reject(cmd[:6]+cmd[7:], *mode, needle="--weave-rom")
    reject(cmd[:7], *mode, needle="--weave-rom")
    print("Prism paired video, split budgets, isolated Recall, strict replay and sessions passed")


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        check(sys.argv[1], sys.argv[2], Path(sys.argv[3]), Path(sys.argv[4]), Path(directory))
