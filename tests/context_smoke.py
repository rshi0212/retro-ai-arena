"""Check live training, search, recovery and diagnostics against the held-out matrix."""
from hashlib import sha256
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

from regions_smoke import invoke, reject
from context import STYLES, encode


def check(studio, host, out, carts, tmp):
    data = json.loads((out / "Context.json").read_bytes())
    rows = {r["id"]: r for r in data["cases"]}
    training = data["training"]
    template = out / "Beacon-goal.json"
    model = out / "Context-model.json"
    assert sha256(template.read_bytes()).hexdigest() == data["template_sha256"]
    assert sha256(model.read_bytes()).hexdigest() == data["model_sha256"]
    train = [studio, host, "--learn-context", template]
    files = [carts / f"train-{i}.nes" for i in training["ids"]]
    live = tmp / "live.json"
    actual = invoke(train, live, *files)
    assert live.read_bytes() == model.read_bytes()
    assert actual["sha256"] == data["model_sha256"] and actual["eligible_indices"] == list(range(32))
    assert all(actual[k] == training[k] for k in ("trials", "visual_frames", "control_frames"))
    print("Rebuilt the frozen model in Studio from 32 disjoint histories", flush=True)
    reject(train, live, *files[:2], needle="--learn-context")
    reject(train, tmp / "dup.json", files[0], files[0], needle="duplicate")
    assert not (tmp / "dup.json").exists()
    small = tmp / "small.json"
    invoke(train, small, *files[:2])
    assert model.read_bytes() != small.read_bytes()

    def command(style, seed):
        return [studio, host, "--weave-rom", carts / f"{style}-{seed}.nes", "--engine", "snapshot",
                "--singles", "--goal", template, "--goal-mode", "fusion"]

    history = ["--context", model]
    memory = ["--memory", tmp / "history"]
    for seed in [1, 37, 165]:
        for style in STYLES:
            cmd = command(style, seed)
            for i, flags in enumerate([[], history, [*history, "--finish-map"]]):
                run = invoke(cmd, *flags)
                goal = run["goal"]
                ref = rows[seed][style][i]
                assert run["singles"] and len(run["excluded"]) == 2
                assert all(run[k] == ref[k] for k in ["trials", "frames", "stop"])
                assert all(goal[k] == ref[k] for k in ["visual_frames", "control_frames"])
                assert ("context" in goal) == bool(i)
                if i:
                    assert goal["context"]["sha256"] == data["model_sha256"]
                for check, expected in zip(goal["checks"], ref["checks"], strict=True):
                    route, at, hit, status, _ = expected
                    assert at == check["at"] and route == run["nodes"][check["node"]]["route"]
                    assert (check["fusion_matched"] if i else check["matched"]) == hit
                    assert check["matched"] == (status == "supported" if i else hit)
                    if i:
                        assert (check["context"] or {}).get("status") == status
                assert all(v["replays"] == 2 for v in run["reviews"])
                if i == 2:
                    audit = goal["context"]["audit"]
                    assert audit["status"] == ref["status"]
                    assert audit["nodes"] == [c["node"] for c in goal["checks"] if c["matched"]]
                    assert goal["candidate"] is None and goal["verdict"] == "not-submitted"
                    assert len(run["sinks"]) == len(run["reviews"]) == 7
                else:
                    registered = style == "clean" and seed in (37, 165)
                    assert goal["verdict"] == ("verified" if registered else "unscored")
                    assert len(run["reviews"]) == 1 and run["reviews"][0]["route"] == ref["checks"][-1][0]
        print("Verified both search modes and full-map audit on Relay", seed, flush=True)

    cmd = command("copy", 1)
    cutoff = rows[1]["copy"][1]["trials"]
    partial = invoke(cmd, *history, *memory, "--probes", str(cutoff-1))
    assert partial["stop"] == "budget" and not partial["reviews"]
    reject(cmd, *memory, needle="different experiment")
    reject(cmd, *memory, "--context", small, needle="different experiment")
    final = invoke(cmd, *history, *memory, "--probes", str(cutoff))
    assert final["memory"]["fresh"] == 1 and final["stop"] == "candidate"
    verified = invoke(cmd, *history, *memory, "--verify-memory")
    assert verified["goal"] == final["goal"] and verified["memory"]["verified"] == cutoff
    partial_audit = invoke(cmd, *history, *memory, "--finish-map", "--probes", str(cutoff))
    assert partial_audit["goal"]["context"]["audit"]["status"] == "incomplete"
    assert partial_audit["goal"]["context"]["audit"]["nodes"] == [final["goal"]["candidate"]]
    audit = invoke(cmd, *history, *memory, "--finish-map")
    plain = invoke(cmd, "--finish-map")
    assert audit["execution"]["probe_sha256"] == plain["execution"]["probe_sha256"]
    assert audit["reviews"] == plain["reviews"]
    assert audit["goal"]["context"]["audit"]["status"] == "unique"
    reject(cmd[:-2], *history, needle="--weave-rom")
    reject(cmd, *history, *history, needle="--weave-rom")
    bad = tmp / "invalid.json"
    version, digest, n, votes = json.loads(model.read_bytes())
    for contents, needle in [
        (encode([version, "0"*64, n, votes]), "template mismatch"),
        (encode([version, digest, n, votes[::-1]]), "invalid Context"),
        (encode([version, digest, n+1, votes]), "invalid Context"),
        (b" " * 1_048_577, "oversize Context")
    ]:
        bad.write_bytes(contents)
        reject(cmd, "--context", bad, needle=needle)

    demo = {}
    for style in STYLES:
        route, at, hit, status, win = next(c for c in rows[1][style][2]["checks"] if c[2])
        cart = carts / f"{style}-1.nes"
        diagnosis = invoke([studio, host, "--check-goal", cart, template, json.dumps(route)], *history)
        assert diagnosis["context"]["sha256"] == data["model_sha256"]
        assert diagnosis["sha256"] == sha256(cart.read_bytes()).hexdigest()
        assert diagnosis["check"]["fusion_matched"] == hit and "verdict" not in diagnosis
        assert diagnosis["check"]["context"]["status"] == status
        assert diagnosis["route"] == route and len(diagnosis["images"]) == len(route)+2
        assert win == (style == "clean")
        demo[style] = dict(at=at, route=route, frames=diagnosis["images"], win=win, **diagnosis["check"]["context"])
    assert demo["copy"]["frames"][-3:] == demo["clean"]["frames"][-3:]
    assert demo["twin"]["frames"] == demo["clean"]["frames"]
    assert demo["twin"]["route"][-1] != demo["clean"]["route"][-1]
    (out / "Context-demo.json").write_bytes(encode(demo) + b"\n")
    print("Budget, Recall model isolation, malformed inputs, exact terminal and entire visual twins passed")


if __name__ == "__main__":
    with TemporaryDirectory() as root:
        check(sys.argv[1], sys.argv[2], Path(sys.argv[3]), Path(sys.argv[4]), Path(root))
