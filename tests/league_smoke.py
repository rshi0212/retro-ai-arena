"""Offline checks for the real challenge host, match loop and inference routes."""

import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import threading
import time

HOST = "target/rae/target/debug/rae-host"
LEAGUE = ["target/debug/arena-league", HOST]


def run(*args, fails=False):
    result = subprocess.run(LEAGUE + list(args), capture_output=True, text=True,
                            env={**os.environ, "OLLAMA_API_KEY": ""}, timeout=40)
    assert (result.returncode != 0) == fails, (result.stdout[-300:], result.stderr[-300:])
    return result.stderr if fails else json.loads(result.stdout)


def baselines(root):
    folder = root / "league"
    report = run("--out", folder)
    assert report == json.loads((folder / "report.json").read_text())
    assert len(list(folder.glob("*.rae"))) == 9
    page = folder / "report.html"
    embedded = page.read_text().split('id="data" type="application/json">', 1)[1].split('</script>', 1)[0]
    assert json.loads(embedded) == report
    trace = folder / "entry-1-round-3.rae"
    assert run("--challenge", "37", "--verify", trace) == {
        "verified_frames": 16, "challenge": 37, "finish": 6}
    assert "diverged" in run("--challenge", "255", "--verify", trace, fails=True)
    subprocess.run(["python3", "tests/browser_smoke.py", str(page), "league"], check=True, timeout=35)
    assert "new output directory" in run("--out", folder, fails=True)
    assert report["challenge"] == 37 and report["fps"] is None
    player, probe, idle = report["players"]
    attempts = player["attempts"]
    assert [a["finish"] for a in attempts] == [None, None, 6]
    assert [a["plan"] for a in attempts] == ["Baseline", "Scan", "Repeat(16)"]
    assert attempts[1]["effects"] == [{"button": 16, "offset": 140, "increment": 1, "samples": 2}]
    assert all(a["finish"] is None for p in [probe, idle] for a in p["attempts"])
    first, shortest = report["tables"]
    assert first["metric"] == "first_clear_us"
    assert first["rows"][0]["value"] == attempts[2]["offset_us"] + attempts[2]["clear_us"]
    assert shortest["rows"][0] == {"name": "learner", "place": 1, "value": 6}
    assert [row["place"] for row in shortest["rows"]] == [1, None, None]
    for p in report["players"]:
        assert all(a["verified_frames"] == 16 and a["misses"] == 0 for a in p["attempts"])
    variant = run("--challenge", "255")
    arm = variant["players"][0]["attempts"]
    assert arm[1]["effects"][0]["offset"] == 221 and arm[2]["finish"] == 6
    assert arm[2]["plan"] == "Repeat(64)"
    print("League passed: IDs 37 and 255 discovered independently, first clear after two trials")
    return report


class Service(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        assert self.path == "/api/chat" and not self.headers.get("Authorization")
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        model = request["model"]
        msg = request["messages"][1]
        obs = json.loads(msg["content"])
        step = obs["boundary"]
        assert not {"challenge", "goal", "effects", "finish", "verdict"} & obs.keys()
        if model == "slow":
            self.server.steps.append(step)
            assert obs["previous_buttons"] == 0 and "images" not in msg
            time.sleep(0.15)
            button = 16
        else:
            count = self.server.count.get(model, 0)
            assert step == count % 16
            assert ("images" in msg) == bool(step)
            if count < 16:
                assert "prior_episodes" not in obs
                button = 0
            else:
                prior = obs["prior_episodes"]
                assert len(prior) == 1 and len(prior[0]) == 16
                assert all(row[0] == 0 for row in prior[0])
                button = 16 if model == "alpha" else 1
            self.server.count[model] = count + 1
        body = json.dumps({"done": True, "message": {"content": json.dumps({"buttons": button})}}).encode()
        try:
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        except (ConnectionResetError, BrokenPipeError):
            assert model == "slow"


def models():
    with ThreadingHTTPServer(("127.0.0.1", 0), Service) as server:
        server.count, server.steps = {}, []
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            port = str(server.server_port)
            data = run("--local", "alpha", "--local", "beta", "--ollama-port", port,
                       "--rounds", "2", "--vision")
            assert server.count == {"alpha": 32, "beta": 32}
            assert all(t["group"] == "Local" for t in data["tables"])
            assert data["tables"][1]["rows"] == [
                {"name": "alpha", "place": 1, "value": 6},
                {"name": "beta", "place": None, "value": None}]
            slow = run("--local", "slow", "--ollama-port", port, "--fps", "20")
            attempt = slow["players"][0]["attempts"][0]
            assert slow["fps"] == 20 and 0 < attempt["requests"] < 16
            assert attempt["misses"] == 16 and attempt["elapsed_us"] >= 790000
            assert attempt["finish"] is None and all(b == 0 for b, _ in attempt["history"])
            assert server.steps and server.steps[0] == 0
            assert "OLLAMA_API_KEY" in run("--cloud", "fixture", fails=True)
        finally:
            server.shutdown()
            thread.join()
    print("Timing passed: 150 ms mock at 20 fps, all expired inputs neutral, no request backlog")
    print("Memory passed: two isolated loopback models, two attempts each, 64 decisions with optional images")


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        baselines(Path(directory))
        models()
