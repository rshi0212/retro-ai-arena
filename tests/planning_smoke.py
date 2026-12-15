"""Planner isolation, menu validation, independent awards and unknown-ROM behavior."""
import base64
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
from threading import Thread

HOST = "target/rae/target/release/rae-host"
STUDIO = "target/debug/arena-studio"


class Replies(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        assert self.path == "/api/chat" and "Authorization" not in self.headers
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        user = body["messages"][1]
        menu = json.loads(user["content"])
        assert set(menu) == {"turn", "options"}
        assert body["stream"] is False and 1 <= menu["turn"] <= 16
        items = menu["options"]
        assert 2 <= len(items) <= 8 and len(user["images"]) == len(items)
        for i, (option, image) in enumerate(zip(items, user["images"])):
            assert set(option) == {"index", "route", "pixels", "ram"}
            assert option["index"] == i and 0 < len(option["route"]) < 16
            assert all(pair[0] != 2 for pair in option["ram"])
            assert base64.b64decode(image).startswith(b"\x89PNG")
        name = body["model"]
        self.server.calls[name] += 1
        pick = 0 if name == "old" else len(items)-1
        if name == "invalid":
            pick = len(items)
        payload = {"done": True, "message": {"content": json.dumps({"choice": pick})}}
        result = json.dumps(payload).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(result)))
        self.end_headers()
        self.wfile.write(result)


def run(rom, *flags, fail=False):
    cmd = [STUDIO, HOST, "--plan-rom", rom, *flags]
    proc = subprocess.run(cmd, text=True, capture_output=True, timeout=135,
                          env={**os.environ, "OLLAMA_API_KEY": ""})
    assert (proc.returncode != 0) == fail, proc.stderr[-450:]
    if proc.stdout:
        return json.loads(proc.stdout)


def shape(p):
    assert p["status"] == "verified"
    assert len(p["turns"]) * 9 == p["probes"]
    return [(t["selected"], t["targets"]) for t in p["turns"]]


with tempfile.TemporaryDirectory() as tmp, HTTPServer(("127.0.0.1", 0), Replies) as server:
    server.calls = {"old":0, "recent":0, "invalid":0}
    Thread(target=server.serve_forever, daemon=True).start()
    port = str(server.server_port)
    root = Path(tmp)
    games = []
    for game in ("dock", "pulse"):
        rom = root / (game + ".nes")
        subprocess.run([HOST, "--make-rom", game, "37", rom],check=True)
        page = root / (game + ".html")
        args = ["--export",page]
        if game == "pulse":
            args.extend(["--node",port,"old","--node",port,"recent","--vision"])
        report = run(rom,*args)
        assert report["profile"].lower() == game + " 37"
        fifo, recent, second = report["players"][-3:]
        assert fifo["finish"] == (7 if game=="dock" else 3)
        assert fifo["clear_us"] <= fifo["elapsed_us"]
        assert fifo["first_probe"] <= fifo["probes"]
        assert fifo["requests"] == recent["requests"] == second["requests"] == 0
        assert all(t["choice"] == int(len(t["menu"])>1) for t in second["turns"])
        assert len(report["tables"]) == (2 if game=="dock" else 4)
        if game == "pulse":
            old, new = report["players"][:2]
            assert shape(old) == shape(fifo) and shape(new) == shape(recent)
            assert shape(old) != shape(new)
            assert old["requests"] == server.calls["old"] > 0
            assert new["requests"] == server.calls["recent"] > 0
            assert all(p["finish"] is not None for p in report["players"])
            assert all(len({row["name"] for row in t["rows"]})==(2 if t["group"]=="Local" else 3) for t in report["tables"])
        embedded = json.loads(re.search(r'id="plans">(.+?)</script>',page.read_text())[1])
        assert all(p["states"] == len(p["nodes"]) for p in embedded["players"])
        games.append(embedded)
    dual = root / "both.html"
    markup = re.sub(r'(?<=id="plans">).+?(?=</script>)',
                    lambda _: json.dumps({"sets": games}), page.read_text())
    dual.write_text(markup)
    subprocess.run(["python3","tests/browser_smoke.py",dual,"plans"],check=True,timeout=40)
    reverse = run(rom,"--reverse")
    by_age, latest, second_reversed = reverse["players"]
    assert shape(by_age)==shape(fifo) and shape(latest)==shape(recent)
    assert shape(second_reversed)!=shape(second)
    assert all(t["menu"]==sorted(t["menu"],reverse=True) for t in second_reversed["turns"])
    bad = run(rom,"--rounds","2","--node",port,"invalid","--vision",fail=True)
    assert bad["players"][0]["status"]=="failed" and server.calls["invalid"]==1
    assert all(p["status"]=="verified" for p in bad["players"][1:])
    assert all(t["group"]=="Baseline" for t in bad["tables"])
    assert run(rom,"--rounds","0",fail=True) is None
    assert run(rom,"--boot","33",fail=True) is None
    assert run(rom,"--export",page,fail=True) is None
    assert run(rom,"--node",port,"old","--node",port,"old",fail=True) is None
    no_key = run(rom,"--cloud","none","--rounds","1",fail=True)
    assert no_key["players"][0]["status"]=="failed"
    changed = bytearray(rom.read_bytes())
    changed[16+0x2fff] ^= 1
    rom.write_bytes(changed)
    unknown = run(rom)
    assert not unknown["tables"] and unknown["profile"] is None
    assert all(p["finish"] is None and p["states"] == 8 for p in unknown["players"])
    print("Planner passed: isolated menus, nine-action batches, order effects, unknown hash, invalid pick, no key")
    server.shutdown()
