"""Exercise the trusted Rust runner and a loopback planner from fresh processes."""
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Thread
import subprocess
import runpy

HOST = "target/rae/target/release/rae-host"
STUDIO = "target/debug/arena-studio"


def run(rom, *args, fail=False):
    result = subprocess.run([STUDIO, HOST, "--learn-rom", rom, *args], text=True,
                            capture_output=True, env={**os.environ, "OLLAMA_API_KEY": ""}, timeout=90)
    assert (result.returncode != 0) == fail, result.stderr[-600:]
    if fail:
        assert not result.stdout
        return
    return json.loads(result.stdout)


class Menu(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        assert self.path == "/api/chat" and "Authorization" not in self.headers
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        user = body["messages"][1]
        prompt = json.loads(user["content"])
        assert set(prompt) == {"turn", "options"}
        assert len(prompt["options"]) == len(user["images"]) >= 2
        for c in prompt["options"]:
            assert set(c) == {"index", "route", "ram", "pixels"}
            assert all(k == 0 for k in c["route"][1::2])
            assert all(offset not in (2, 36) for offset, _ in c["ram"])
        self.server.turns.append(prompt["turn"])
        choice = 99 if body["model"] == "invalid" else 0
        data = json.dumps({"done": True, "message": {"content": json.dumps({"choice": choice})}}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    db = root / "journal"
    rom = root / "alpha.nes"
    other = root / "beta.nes"
    for code, cart in [(37, rom), (165, other)]:
        subprocess.run([HOST, "--make-rom", "relay", str(code), cart], check=True)
    flags = ["--memory", db, "--rounds", "4"]
    first = run(rom, *flags)
    assert first["result"]["finish"] is None and first["new_probes"] == 36
    record, = db.rglob("*.rae")
    original = record.read_bytes()
    for field in ("idle", "digest", "id", "identity", "truncated"):
        payload = json.loads(original)
        if field == "truncated":
            payload["rows"].pop()
        elif field in ("idle", "identity"):
            payload[field] = None
        else:
            payload["rows"][0][field] = 999
        record.write_text(json.dumps(payload))
        run(rom, *flags, fail=True)
        assert list(db.rglob("*.rae")) == [record]
    record.write_bytes(original)
    copy = root / "anonymous.nes"
    copy.write_bytes(rom.read_bytes())
    page = root / "resume.html"
    second = run(copy, *flags, "--export", page)
    read_page = runpy.run_path("examples/learn_trial.py")["read_page"]
    assert read_page(page)["turns"] == second["turns"]
    reordered = root / "reordered.html"
    reordered.write_text(page.read_text().replace('type="application/json" id="learn"', 'id="learn" type="application/json"'))
    assert read_page(reordered) == read_page(page)
    assert second["restored_probes"] == 36 and second["new_probes"] == 36
    assert second["result"]["finish"] == 6 and second["result"]["measured_frames"] == 11
    assert all(t["restored"] == (i < 4) for i, t in enumerate(second["turns"]))
    direct = run(rom, "--rounds", "8")
    assert second["nodes"] == direct["nodes"] and second["result"] == direct["result"]
    assert [dict(t, restored=False) for t in second["turns"]] == direct["turns"]
    assert run(other, *flags)["restored"] == 0
    assert run(rom, *flags, "--policy", "rare")["restored"] == 0
    video = run(rom, *flags, "--sense", "video")
    assert video["restored"] == 0 and video["result"]["finish"] is None
    coord = {(e["offset"], e["kind"]) for t in first["turns"] for v in t["trials"] for e in v["effects"]}
    assert coord == {(36, "transient"), (101, "persistent")}
    subprocess.run(["python3", "tests/browser_smoke.py", page, "learn"], check=True, timeout=50)
    for bad in [("--rounds", "17"), ("--boot", "17"), ("--rounds", "0"),
                ("--export", page), ("--policy", "other"), ("--vision",),
                ("--local", "x", "--policy", "fifo"), ("--cloud", "x")]:
        run(rom, *bad, fail=True)
    with HTTPServer(("127.0.0.1", 0), Menu) as server:
        server.turns = []
        Thread(target=server.serve_forever, daemon=True).start()
        config = ["--node", str(server.server_port), "test", "--vision", "--memory", db]
        a = run(rom, *config, "--rounds", "3")
        calls = len(server.turns)
        assert a["requests"] == calls > 0 and not a["restored"]
        b = run(rom, *config, "--rounds", "2")
        assert b["restored"] == 3 and b["requests"] == len(server.turns) - calls
        assert all(n > 3 for n in server.turns[calls:])
        run(rom, "--node", str(server.server_port), "invalid", "--vision", fail=True)
        server.shutdown()
    changed = bytearray(rom.read_bytes())
    changed[16 + 0x2fff] ^= 1
    rom.write_bytes(changed)
    unknown = run(rom, "--memory", db, "--rounds", "8")
    assert unknown["profile"] is None and not unknown["restored"]
    assert unknown["result"]["finish"] is None and unknown["result"]["first_probe"] is None
    print("Learning passed: RAM contrast, failed-prefix recall, budget parity, unknown hash, invalid model and tampering")
