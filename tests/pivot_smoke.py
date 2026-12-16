"""Cross-check the paired study with real Studio processes and export cold replay clips."""
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

from regions_smoke import invoke, reject
from pivot import STYLES, encode


def check(studio, host, out, carts, temp):
    study = json.loads((out / "Pivot.json").read_bytes())
    cases = {r["id"]: r for r in study["cases"]}
    template = out / "Beacon-goal.json"
    context = ["--context", out / "Context-model.json"]
    mode = ["--challenge", "pivot"]

    def command(style, seed, engine="snapshot"):
        return [studio, host, "--weave-rom", carts / f"{style}-{seed}.nes", "--engine", engine,
                "--singles", "--goal", template, "--goal-mode", "fusion", *context]

    def verify(style, seed, *flags):
        run = invoke(command(style, seed), *mode, *flags)
        arm = cases[seed][style]
        p, info = arm["pivot"], run["goal"]
        ch = info["challenge"]
        assert ch["format"] == "pivot/1" and ch["mode"] == "pivot"
        assert info["context"]["sha256"] == study["model_sha256"]
        assert all(ch[k] == v for k, v in p.items() if k not in ["tests", "selected"])
        assert all(run[k] == arm[k] for k in ("stop", "trials", "frames"))
        assert all(info[k] == arm[k] for k in ("visual_frames", "control_frames"))
        assert ch["extra_probes"] == len(p["tests"])
        assert ch["extra_frames"] == arm["frames"]-p["map_frames"]
        assert info["candidate"] == p["selected"]
        assert len(info["checks"]) == arm["checks"]
        matched = [c for c in info["checks"] if c["matched"]]
        assert [c["node"] for c in matched] == p["nodes"]
        nodes = run["nodes"]
        for c, (route, at, _) in zip(matched, arm["hits"], strict=True):
            assert nodes[c["node"]]["route"] == route and c["at"] == at
            assert nodes[c["node"]]["edges"] == [c["node"]] * 9
        for test, (keys, expected, observed) in zip(ch["tests"], p["tests"], strict=True):
            assert test == dict(keys=keys, expected=expected, observed=observed)
            node = 0
            for key in keys:
                node = nodes[node]["edges"][nodes[node]["keys"].index(key)]
            assert node == expected
        if p["selected"] is None:
            assert not run["reviews"] and info["verdict"] == "not-submitted"
        else:
            review, = run["reviews"]
            assert review["node"] == p["selected"] and review["replays"] == 2
            assert info["verdict"] == ("verified" if style == "clean" and seed in [37, 165] else "unscored")
        return run

    for style in STYLES:
        for seed in (1, 37, 165):
            verify(style, seed)
    print("Pivot live probes and independent graph predictions match all thirteen conditions", flush=True)

    # Preserve actual divergent frames. Identical frames share an entry.
    pictures, clips = {}, {}
    for style in STYLES:
        p = cases[1][style]["pivot"]
        if not p["tests"]:
            continue
        clips[style] = []
        for keys, _, _ in p["tests"]:
            diag = [studio, host, "--check-goal", command(style, 1)[3], template, json.dumps(keys[:-2])]
            images = invoke(diag, *context)["images"]
            assert len(images) == len(keys) == 8
            clips[style].append([pictures.setdefault(img, len(pictures)) for img in images])
    assert clips["twin"][0] == clips["twin"][-1]
    assert clips["alias"][-1][:5] == clips["alias"][-2][:5]
    assert clips["alias"][-1][5:] != clips["alias"][-2][5:]
    (out / "Pivot-demo.json").write_bytes(encode(dict(images=list(pictures), clips=clips)) + b"\n")

    for style in ["twin", "fork6", "alias"]:
        cmd = command(style, 1)
        cache = ["--memory", temp / style]
        arm = cases[1][style]
        total, start = arm["trials"], arm["pivot"]["map_trials"]
        for cap in [start-1, start, total-1]:
            cut = invoke(cmd, *mode, *cache, "--probes", str(cap))
            ch = cut["goal"]["challenge"]
            assert cut["stop"] == "budget" and cut["trials"] == cap
            assert ch["status"] == "incomplete" and not cut["reviews"] and cut["goal"]["candidate"] is None
            assert ch["extra_probes"] == max(0, cap-start)
        reject(cmd, *cache, "--challenge", "auto", needle="different experiment")
        reject(cmd, *cache, "--challenge", "1", needle="different experiment")
        resumed = verify(style, 1, *cache, "--probes", str(total))
        assert resumed["memory"]["fresh"] == 1
        audited = verify(style, 1, *cache, "--verify-memory")
        assert audited["memory"]["verified"] == total
        session = invoke(command(style, 1, "session"), *mode)
        for run in [audited, session]:
            assert run["goal"] == resumed["goal"]
            assert run["execution"]["probe_sha256"] == resumed["execution"]["probe_sha256"]
    cmd = command("twin", 1)
    reject(cmd, *mode, "--finish-map", needle="--weave-rom")
    reject(cmd, *mode, "--challenge", "auto", needle="--weave-rom")
    reject(cmd[:7], *mode, needle="--weave-rom")
    reject(cmd[:6] + cmd[7:], *mode, needle="--weave-rom")
    # Publish only these two original Relay fixtures, with the shared MIT
    # license of the arena and the pinned emulator's cartridge generator.
    for name in ("twin-1.nes", "alias-1.nes"):
        (out / name).write_bytes((carts / name).read_bytes())
    (out / "LICENSE").write_bytes((Path(__file__).resolve().parents[1] / "LICENSE").read_bytes())
    print("Pivot cold clips, interruption boundaries, mode isolation, strict Recall and sessions passed")


if __name__ == "__main__":
    with TemporaryDirectory() as tmp:
        check(sys.argv[1], sys.argv[2], Path(sys.argv[3]), Path(sys.argv[4]), Path(tmp))
