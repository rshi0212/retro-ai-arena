"""Matched menus on two local ONNX decoders. No external inference or credentials."""
import argparse
import json
import os
from http.server import HTTPServer
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
import threading

from cpu_trial import Decoder, NAME, SHA
from plan_cpu import PlanningChat

LARGE = "SmolLM2-360M-Instruct-int8"
DIGEST = "5ee6c8dc6791050d8779687a16c8167643a234e00ea41e06a92e05f88003dbb3"


def match(args, folder, server, game, seed):
    stem = f"{game}-{seed}"
    cart = folder / f"{stem}.nes"
    subprocess.run([args.host, "--make-rom", game, "37", cart], check=True)
    cmd = [args.studio, args.host, "--plan-rom", cart, "--seed", str(seed),
           "--memory", folder / "episodes"]
    for name in server.decoders:
        cmd += ["--node", str(server.server_port), name]
    reports = []
    for phase in ("cold", "retry"):
        server.calls = {name: [] for name in server.decoders}
        page = folder / f"{stem}-{phase}.html"
        subprocess.run([*cmd, "--export", page], check=True, timeout=300,
                       env={**os.environ, "OLLAMA_API_KEY": ""}, stdout=subprocess.DEVNULL)
        report = json.loads(re.search(r'id="plans">(.+?)</script>', page.read_text())[1])
        report["phase"] = phase
        assert report["seed"] == seed and len(report["players"]) == 5
        for index, player in enumerate(report["players"]):
            assert player["status"] == "verified"
            if player["group"] == "Local":
                name = player["name"]
                calls = server.calls[name]
                turns = [t for t in player["turns"] if len(t["menu"]) > 1]
                assert player["requests"] == len(calls) == len(turns)
                for call, turn in zip(calls, turns):
                    assert call["turn"] == turn["turn"]
                    assert len(call["logits"]) == len(turn["menu"])
                    assert call["choice"] == turn["choice"] == call["logits"].index(max(call["logits"]))
                player["cpu"] = {"sha256": SHA if name == NAME else DIGEST, "calls": calls}
            if phase == "cold":
                assert not player["memory"]
                assert player["group"] != "Local" or player["requests"] > 0
            else:
                old = reports[0]["players"][index]
                assert bool(player["memory"]) == (old["finish"] is not None)
                if player["memory"]:
                    assert player["requests"] == 0 and player["probes"] == 1
                    assert all(player[k] == old[k] for k in ("route", "events", "film", "finish"))
            # The loopback port is ephemeral and has no role in the exported experiment.
            for table in report["tables"]:
                for row in table["rows"]:
                    if row["name"] == player["label"]:
                        row["name"] = player["name"]
            player["label"] = player["name"]
        reports.append(report)
        print("Seeded passed:", stem, phase,
              [(p["name"], p["finish"], p["first_probe"], p["requests"], p["memory"])
               for p in report["players"]], flush=True)
    return reports


def run(args):
    with TemporaryDirectory() as temp, HTTPServer(("127.0.0.1", 0), PlanningChat) as server:
        server.decoders = {NAME: Decoder(args.small), LARGE: Decoder(args.large, LARGE, DIGEST)}
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            sets = [report for game in ("dock", "pulse") for seed in (7, 37, 103)
                    for report in match(args, Path(temp), server, game, seed)]
        finally:
            server.shutdown()
    # Intern repeated images to keep the raw evidence portable.
    images = {}
    for report in sets:
        for p in report["players"]:
            for node in p.get("nodes", []):
                node["png"] = images.setdefault(node["png"], len(images))
            if "film" in p:
                p["film"] = [images.setdefault(v, len(images)) for v in p["film"]]
    with args.output.open("x") as out:
        json.dump({"sets": sets, "images": list(images)}, out, separators=(",", ":"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for arg in ("studio", "host", "small", "large", "output"):
        parser.add_argument(arg, type=Path)
    run(parser.parse_args())
