"""Counterbalance the original Tempo menus in seven cyclic positions."""
import argparse
from http.server import HTTPServer
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import threading

from tempo import Replay, PROMPT, fingerprint


def verify(state, original, step):
    # All seven rotations must map back to the original pre-action observation.
    items = state["options"]
    assert len(items) == 7 and all(c["index"] == i for i, c in enumerate(items))
    shift = step % 7
    reset = items[-shift:] + items[:-shift]
    canonical = {"turn": state["turn"], "options": [dict(c, index=i) for i, c in enumerate(reset)]}
    assert state["turn"] == 1 + step // 7
    assert fingerprint(canonical) == original["states"][step // 7]


def run(args, server, directory):
    old = json.loads(Path("tests/fixtures/tempo.json").read_text())
    path = Path("tests/fixtures/rotation.json")
    archive = [] if args.models else json.loads(path.read_text())
    totals = []
    for index, original in enumerate(old):
        name = original["name"]
        cart = directory / f"trial-{index}.nes"
        subprocess.run([args.host, "--make-rom", "tempo", str(original["id"]), cart], check=True)
        server.calls = {name: []}
        server.states = []

        def capture(state):
            verify(state, original, len(server.states))
            server.states.append(fingerprint(state))

        server.capture = capture
        if not args.models:
            server.expected = archive[index]
        cmd = [args.studio, args.host, "--timing-rom", cart, "--node", str(server.server_port),
               name, "--balanced"] + (["--reverse"] if original["reverse"] else [])
        game = json.loads(subprocess.check_output(cmd, timeout=300,
                          env={**os.environ, "OLLAMA_API_KEY": ""}))
        assert len(server.states) == 21 and game["result"]["finish"] == 18
        if args.models:
            calls = server.calls[name]
            archive.append({"name": name, "states": server.states, "calls": calls})
        calls = archive[index]["calls"]
        assert len(calls) == 21 and archive[index]["name"] == name
        rows = []
        for i, b in enumerate(game["beats"]):
            group = calls[7*i:7*i+7]
            counts = [0]*7
            for shift, call in enumerate(group):
                assert call["turn"] == i+1 and call["choice"] == call["logits"].index(max(call["logits"]))
                assert len(call["logits"]) == 7 and call["us"] > 0 and call["tokens"] > 0
                counts[(call["choice"] + shift) % 7] += 1
            tied = counts.count(max(counts)) > 1
            assert counts == b["votes"] and b["source"] == ("tie" if tied else "vote")
            assert b["choice"] == (0 if tied else counts.index(max(counts)))
            rows.append({"positions": [c["choice"] for c in group], "menu": b["menu"],
                         "votes": counts, "tie": tied, "choice": b["choice"], "tap": b["tap"],
                         "attempts": b["attempts"]})
        assert len(rows) == 3
        totals.append({"profile": game["profile"], "name": name, "sha256": original["sha256"],
                       "reverse": original["reverse"], "trials": game["trials"], "beats": rows,
                       "us": sum(c["us"] for c in calls)})
        print(name, game["profile"], game["reverse"], game["trials"], [b["votes"] for b in rows], flush=True)
    assert len(archive) == 12
    (args.output / "rotation.json").write_text(json.dumps(archive, separators=(",", ":")) + "\n")
    (args.output / "votes.json").write_text(json.dumps(totals, separators=(",", ":")) + "\n")


def main():
    parser = argparse.ArgumentParser()
    for field in ("studio", "host", "output"):
        parser.add_argument(field, type=Path)
    parser.add_argument("--models", nargs=2, type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    if args.models:
        from seed_cpu import NAME, SHA, LARGE, DIGEST, PlanningChat, Decoder
        handler = PlanningChat
    else:
        handler = Replay
    with TemporaryDirectory() as temp, HTTPServer(("127.0.0.1", 0), handler) as server:
        if args.models:
            server.decoders = {NAME: Decoder(args.models[0]), LARGE: Decoder(args.models[1], LARGE, DIGEST)}
        server.prompt = PROMPT
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            run(args, server, Path(temp))
        finally:
            server.shutdown()


if __name__ == "__main__":
    main()
