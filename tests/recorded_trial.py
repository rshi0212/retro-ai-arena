"""Reapply the 16 recorded public model decisions. No weights or network service needed."""
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread

record = json.loads(Path("tests/fixtures/smollm2-echo-37.json").read_text())
calls = record["calls"]
assert record["profile"] == "ECHO" and record["challenge"] == 37 and len(calls) == 16


class Recording(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        req = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert req["model"] == record["model"]
        obs = json.loads(req["messages"][1]["content"])
        index = self.server.count
        call = calls[index]
        assert index == obs["boundary"] == call["frame"] - 1
        logits = call["logits"]
        assert len(logits) == 9 and record["masks"][logits.index(max(logits))] == call["mask"]
        self.server.count += 1
        content = json.dumps({"buttons": call["mask"]})
        data = json.dumps({"done": True, "message": {"content": content}}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


with TemporaryDirectory() as directory, HTTPServer(("127.0.0.1", 0), Recording) as server:
    page = Path(directory) / "recorded.html"
    server.count = 0
    Thread(target=server.serve_forever, daemon=True).start()
    try:
        subprocess.run(["target/debug/arena-studio", "target/rae/target/debug/rae-host",
                        "--local", record["model"], "--ollama-port", str(server.server_port),
                        "--echo", "--challenge", "37", "--baselines", "--export", page],
                       check=True, timeout=45, capture_output=True)
    finally:
        server.shutdown()
    body = page.read_text()
    match = re.search(r'id="match">(.+?)</script>', body)
    data = json.loads(match[1])
    p = data["players"][0]
    assert server.count == p["requests"] == 16 and p["status"] == "verified"
    assert [f["buttons"] for f in p["frames"]] == [c["mask"] for c in calls]
    assert p["finish"] == record["finish"] is None
    data["cpu"] = record
    payload = json.dumps(data, separators=(",", ":")).replace("<", chr(92) + "u003c")
    page.write_text(body[:match.start(1)] + payload + body[match.end(1):])
    subprocess.run(["python3", "tests/browser_smoke.py", str(page), "cpu"], check=True, timeout=40)
    print("Recorded input replay passed: ECHO 37 unfinished, 16 decisions, no model inference")
