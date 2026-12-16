"""Run identical timing probes with fixed ordering, prior pairs and two CPU planners."""
import argparse
import hashlib
from http.server import HTTPServer, BaseHTTPRequestHandler
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import threading

PROMPT = """Choose one follow-up button to advance an unfamiliar game. Each row is
[index,route,RAM changes,pixel change count]. Only the last button is proposed.
RAM and pixels describe the common state before that button versus waiting.
Masks 0 wait, 1 A, 2 B, 4 select, 8 start, 16 up, 32 down, 64 left, 128 right.
Reply with the index digit only."""


def fingerprint(state):
    data = json.dumps(state, sort_keys=True, separators=(",", ":")).encode()
    return hashlib.sha256(data).hexdigest()


class Replay(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        size = int(self.headers["Content-Length"])
        if self.path != "/api/chat" or not 0 < size < 65536 or "Authorization" in self.headers:
            return self.send_error(400)
        req = json.loads(self.rfile.read(size))
        msg = req["messages"][1]
        state = json.loads(msg["content"])
        i = len(self.server.states)
        record = self.server.expected
        if (req["model"] != record["name"] or "images" in msg
                or i >= len(record["states"]) or fingerprint(state) != record["states"][i]):
            return self.send_error(400)
        self.server.capture(state)
        call = record["calls"][i]
        data = json.dumps({"done": True, "message": {
            "content": json.dumps({"choice": call["choice"]})}}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def experiment(args, server, folder, records, models):
    results = []
    prior = folder / "buttons.json"
    for number in (37, 101, 47):
        cart = folder / f"{number}.nes"
        subprocess.run([args.host, "--make-rom", "tempo", str(number), cart], check=True)
        base = [args.studio, args.host, "--timing-rom", cart]

        def play(flags, label):
            proc = subprocess.run(base + flags, check=True, timeout=180, text=True,
                                  stdout=subprocess.PIPE, env={**os.environ, "OLLAMA_API_KEY": ""})
            data = json.loads(proc.stdout)
            assert data["profile"] == f"Tempo {number}" and data["result"]["finish"] == len(data["route"])
            assert len(data["beats"]) == 3 and data["result"]["replays"] == 2
            assert data["trials"] == data["replays"] <= 3 * 21 + 9
            data["label"] = label
            results.append(data)
            print(number, label, "reverse", data["reverse"], "trials", data["trials"],
                  "finish", data["result"]["finish"], "attempts",
                  [len(b["attempts"]) for b in data["beats"]], flush=True)
            return data

        for reverse in (False, True):
            flags = ["--reverse"] if reverse else []
            save = ["--save-prior", prior] if number == 37 and not reverse else []
            plain = play(flags + save, "Rust")
            second = play(flags + ["--second"], "Second")
            assert second["route"] == plain["route"]
            for name, digest in models.items():
                server.calls = {name: []}
                server.states = []
                if not args.models:
                    server.expected = records[len([r for r in results if r["model"]])]
                    assert (server.expected["id"], server.expected["reverse"],
                            server.expected["name"]) == (number, reverse, name)
                data = play(flags + ["--node", str(server.server_port), name], name)
                assert data["route"] == plain["route"]
                if args.models:
                    row = {"id": number, "reverse": reverse, "name": name, "sha256": digest,
                           "states": server.states, "calls": server.calls[name]}
                    records.append(row)
                else:
                    row = server.expected
                assert row["states"] == server.states and len(server.states) == len(row["calls"]) == 3
                for i, (beat, call) in enumerate(zip(data["beats"], row["calls"])):
                    assert call["turn"] == i + 1 and beat["source"] == "model"
                    assert len(call["logits"]) == 7 and call["tokens"] > 0 and call["us"] > 0
                    assert beat["choice"] == call["choice"] == call["logits"].index(max(call["logits"]))
                    assert beat["attempts"][0] == beat["menu"][call["choice"]]
                data["cpu"] = row
            if number != 37 and not reverse:
                warm = play(["--prior", prior], "Transfer")
                screened = play(["--prior", prior, "--screen-prior"], "Screened")
                assert warm["route"] == plain["route"] == screened["route"]
    assert len(results) == 28 and len(records) == 12
    return results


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
        models = {NAME: SHA, LARGE: DIGEST}
        records = []
    else:
        handler = Replay
        records = json.loads(Path("tests/fixtures/tempo.json").read_text())
        models = {r["name"]: r["sha256"] for r in records}
    with TemporaryDirectory() as temp, HTTPServer(("127.0.0.1", 0), handler) as server:
        if args.models:
            server.decoders = {n: Decoder(d, n, sha) for (n, sha), d in zip(models.items(), args.models)}
        server.prompt = PROMPT
        server.capture = lambda state: server.states.append(fingerprint(state))
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            results = experiment(args, server, Path(temp), records, models)
        finally:
            server.shutdown()
    (args.output / "decisions.json").write_text(json.dumps(records, indent=2) + "\n")
    data = {"format": "tempo/1", "sets": results, "live": bool(args.models)}
    (args.output / "Tempo.json").write_text(json.dumps(data, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
