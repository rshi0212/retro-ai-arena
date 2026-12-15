"""Two public Relay variants, fixed budgets, optional loopback CPU planners."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import threading
from http.server import HTTPServer


def read_page(page):
    match = re.search(r'<script\b[^>]*\bid="learn"[^>]*>(.*?)</script>', page.read_text(), re.S)
    if not match:
        raise ValueError("missing embedded learning report")
    return json.loads(match[1])


def play(args, rom, policy, label, budget, flags=(), server=None):
    page = args.output / (rom.stem + "-" + policy + "-" + label + ".html")
    command = [args.studio, args.host, "--learn-rom", rom, "--rounds", str(budget),
               "--export", page, *flags]
    if server:
        server.calls = {policy: []}
        command += ["--node", str(server.server_port), policy]
    else:
        command += ["--policy", policy]
    proc = subprocess.run(command, check=True, timeout=150, text=True, stdout=subprocess.PIPE,
                          env={**os.environ, "OLLAMA_API_KEY": ""})
    state = read_page(page)
    assert state["result"]["finish"] == json.loads(proc.stdout)["result"]["finish"]
    state["label"] = label
    if server:
        calls = server.calls[policy]
        decisions = [t for t in state["turns"] if len(t["menu"]) > 1 and not t["restored"]]
        assert len(calls) == state["requests"] == len(decisions)
        for c, t in zip(calls, decisions):
            assert t["menu"][c["choice"]] == t["id"]
            assert c["choice"] == c["logits"].index(max(c["logits"]))
            assert c["turn"] == state["turns"].index(t) + 1
            t["cpu"] = c
    print("Learner passed:", state["profile"], policy, label, state["sense"],
          "restored/new", state["restored"], state["new_rounds"], "requests", state["requests"],
          "finish", state["result"]["finish"], "probe", state["result"]["first_probe"], flush=True)
    return state


def compare(args, server):
    reports = []
    memory = ["--memory", args.output / "journal"]
    for code in (37, 165):
        rom = args.output / f"relay-{code}.nes"
        subprocess.run([args.host, "--make-rom", "relay", str(code), rom], check=True)
        first = play(args, rom, "adaptive", "first", 4, memory)
        second = play(args, rom, "adaptive", "resume", 4, memory)
        full = play(args, rom, "adaptive", "continuous", 8)
        assert first["restored"] == 0 and second["restored"] == 4
        assert second["result"] == full["result"] and second["nodes"] == full["nodes"]
        assert [dict(t, restored=False) for t in second["turns"]] == full["turns"]
        reports.extend([first, second, full])
        for policy in ("fifo", "rare"):
            reports.append(play(args, rom, policy, "continuous", 8))
        for sense in ("ram", "video"):
            reports.append(play(args, rom, "adaptive", sense, 8, ["--sense", sense]))
        if server:
            for name in server.decoders:
                for phase in ("first", "resume"):
                    reports.append(play(args, rom, name, phase, 4, memory, server))
    images = {}
    for state in reports:
        for node in state["nodes"]:
            node["png"] = images.setdefault(node["png"], len(images))
        verdict = state["result"]
        if "film" in verdict:
            verdict["film"] = [images.setdefault(p, len(images)) for p in verdict["film"]]
    payload = {"sets": reports, "images": list(images)}
    with (args.output / "results.json").open("x") as out:
        json.dump(payload, out, separators=(",", ":"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for name in ("studio", "host", "output"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--models", nargs=2, type=Path, metavar=("SMALL", "LARGE"))
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    if args.models:
        from cpu_trial import Decoder, NAME
        from plan_cpu import PlanningChat
        from seed_cpu import LARGE, DIGEST
        with HTTPServer(("127.0.0.1", 0), PlanningChat) as local:
            local.decoders = {NAME: Decoder(args.models[0]),
                              LARGE: Decoder(args.models[1], LARGE, DIGEST)}
            threading.Thread(target=local.serve_forever, daemon=True).start()
            try:
                compare(args, local)
            finally:
                local.shutdown()
    else:
        compare(args, None)
