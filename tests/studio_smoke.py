"""Paired LAB/1, persisted experience and trusted dashboard tests."""
import base64
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.error import HTTPError
from urllib.request import Request, urlopen

STUDIO = ["target/debug/arena-studio", "target/rae/target/debug/rae-host"]


def export(path, *flags, fail=False):
    result = subprocess.run(STUDIO + ["--export", path, *flags], timeout=45, text=True,
                            capture_output=True, env={**os.environ, "OLLAMA_API_KEY": ""})
    assert bool(result.returncode) == fail, (result.stdout, result.stderr)
    if not path.exists():
        assert fail
        return None
    body = path.read_text()
    return json.loads(re.search(r'id="match">(.+?)</script>', body).group(1))


def check_cold(path):
    data = export(path, "--jobs", "3")
    print("Studio cold", [(p["name"], p["finish"], p["bindings"]) for p in data["players"]])
    assert data["status"] == "verified"
    tracker, probe, idle = data["players"]
    assert tracker["finish"] == 11 and idle["finish"] is None
    assert all(len(v) == 1 for v in tracker["bindings"].values())
    assert all(not idle["bindings"][k] for k in ["score", "stage", "x", "y"])
    addresses = [108, 109, 110, 106, 107]
    assert [tracker["bindings"][k][0] for k in ["x","y","lives","score","stage"]] == addresses
    assert tracker["frames"][-1]["values"] == [208, 120, 1, 12, 3]
    for player in data["players"]:
        assert len(player["frames"]) == 16
        for frame in player["frames"]:
            assert base64.b64decode(frame["png"]).startswith(b"\x89PNG")
            assert 1550 < len(base64.b64decode(frame["pcm"])) < 1650
    return data


def memory_test(root):
    directory = root / "store"
    opts = ["--memory", directory]
    a = export(root / "first.html", *opts)
    first = next(f for f in directory.rglob("*.rae") if "tracker".encode().hex() in f.parts)
    b = export(root / "second.html", *opts)
    assert [(p["memory"], p["finish"]) for p in [a["players"][0], b["players"][0]]] == [(0,11),(1,6)]
    c = export(root / "other.html", "--challenge", "255", *opts)
    assert c["players"][0]["memory"] == 0 and c["players"][0]["finish"] == 13
    assert c["players"][0]["bindings"] != a["players"][0]["bindings"]
    # A decodable archive with modified input must fail independent replay.
    changed = bytearray(first.read_bytes())
    changed[2060] ^= 16
    first.write_bytes(changed)
    mixed = export(root / "modified.html", *opts, fail=True)
    assert [p["status"] for p in mixed["players"]] == ["failed", "verified", "verified"]
    for file in directory.rglob("*.rae"):
        file.write_bytes(b"corrupt")
    bad = export(root / "rejected.html", *opts, fail=True)
    assert bad["status"] == "partial" and all(p["status"] == "failed" for p in bad["players"])
    print("Archive passed: verified cold 11, recalled 6, isolated variant 255, corrupted experience refused")


class Chat(BaseHTTPRequestHandler):
    """Reject sequential inference by holding both first replies at a barrier."""
    def log_message(self, *args):
        pass

    def do_POST(self):
        assert self.path == "/api/chat" and not self.headers.get("Authorization")
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        model = request["model"]
        if hasattr(self.server, "identity"):
            assert model == "duet"
            model = self.server.identity
        button = {"alpha": 16, "beta": 1}[model]
        msg = request["messages"][1]
        obs = json.loads(msg["content"])
        assert not {"challenge", "goal", "bindings", "values", "finish", "verdict"} & obs.keys()
        count = self.server.count[model]
        step = obs["boundary"]
        assert step == count % 16 and ("images" in msg) == bool(step)
        if step:
            assert base64.b64decode(msg["images"][0]).startswith(b"\x89PNG")
        if count < 16:
            assert "prior_episodes" not in obs
        else:
            prior = obs["prior_episodes"]
            assert len(prior) == 1 and [row[0] for row in prior[0]] == [button] * 16
        if count == 0:
            self.server.barrier.wait(10)
            assert self.server.release.wait(10)
        self.server.count[model] += 1
        reply = {"done": True, "message": {"content": json.dumps({"buttons": button})}}
        body = json.dumps(reply).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def live(root, split=False):
    with ThreadingHTTPServer(("127.0.0.1", 0), Chat) as server, ThreadingHTTPServer(("127.0.0.1", 0), Chat) as peer:
        server.count = {"alpha": 0, "beta": 0}
        server.barrier = threading.Barrier(3)
        server.release = threading.Event()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        if split:
            server.identity, peer.identity = "alpha", "beta"
            peer.barrier, peer.release, peer.count = server.barrier, server.release, server.count
            threading.Thread(target=peer.serve_forever, daemon=True).start()
            flags = ["--node", str(server.server_port), "duet", "--node", str(peer.server_port), "duet", "--echo"]
        else:
            flags = ["--local", "alpha", "--local", "beta", "--ollama-port", str(server.server_port)]
        proc = subprocess.Popen(STUDIO + flags + ["--vision", "--jobs", "2", "--matches", "2",
                                "--memory", root / "models", "--port", "0"],
                                text=True, stdout=subprocess.PIPE, env={**os.environ, "OLLAMA_API_KEY": ""})
        try:
            url = proc.stdout.readline().strip()
            assert url.startswith("http://127.0.0.1:")
            with urlopen(url, timeout=4) as response:
                assert b'id="match">null</script>' in response.read()

            def snapshot():
                with urlopen(url + "state", timeout=4) as response:
                    return json.load(response)

            def start(number, origin=url.rstrip("/")):
                headers = {"Origin": origin, "X-Studio-Match": str(number)}
                try:
                    with urlopen(Request(url + "start", data=b"", headers=headers), timeout=4) as response:
                        return response.status
                except HTTPError as err:
                    return err.code

            assert snapshot()["status"] == "ready"
            assert start(1, "http://example.invalid") == 403
            for match in (1, 2):
                assert start(match) == 202
                if match == 1:
                    server.barrier.wait(10)
                    assert all(p["status"] == "playing" for p in snapshot()["players"])
                    assert start(2) == 409
                    server.release.set()
                deadline = time.monotonic() + 30
                while (data := snapshot())["status"] == "running":
                    assert time.monotonic() < deadline
                    time.sleep(0.05)
                assert data["match"] == match and data["status"] == "verified"
                assert [p["finish"] for p in data["players"]] == [8 if split else 6, None]
                shortest, earliest = data["tables"]
                assert shortest["memory"] == match - 1 and shortest["metric"] == "frames"
                assert shortest["group"] == "Local" and earliest["metric"] == "time_us"
                for table in [shortest, earliest]:
                    assert [r["place"] for r in table["rows"]] == [1, None]
                    assert len({r["name"] for r in table["rows"]}) == 2
                assert earliest["rows"][0]["value"] == data["players"][0]["frames"][7 if split else 5]["us"]
                assert all(p["memory"] == match - 1 and p["requests"] == 16 for p in data["players"])
                assert start(match) == 409
            assert start(3) == 409
            assert server.count == {"alpha": 32, "beta": 32}
        finally:
            server.release.set()
            proc.terminate()
            proc.wait(timeout=4)
            server.shutdown()
            if split:
                peer.shutdown()
    scenario = "same model on two ports" if split else "two models on one port"
    print("Studio live passed:", scenario, "overlapping requests, separate histories, stale starts and match cap")


def inspect_rom(root):
    # Independent homebrew cartridge. A decrements $71, B increments $72.
    code = bytes.fromhex("ad 02 20 10 fb a9 01 8d 16 40 a9 00 8d 16 40 "
                         "ad 16 40 29 01 f0 02 c6 71 ad 16 40 29 01 f0 02 e6 72 4c 00 80")
    rom = bytearray(16 + 16384)
    rom[:5] = b"NES\x1a\x01"
    rom[16:16+len(code)] = code
    rom[-3] = 128
    path = root / "local.nes"
    path.write_bytes(rom)
    report = json.loads(subprocess.check_output(STUDIO + ["--inspect-rom", path], timeout=30))
    assert report["unique_action"] is None
    assert report["weights"] == [{"button": 1, "offset": 113, "delta": -1, "lag": 0},
                                  {"button": 2, "offset": 114, "delta": 1, "lag": 0}]
    later = json.loads(subprocess.check_output(STUDIO + ["--inspect-rom", path, "--skip", "7"], timeout=30))
    assert later["skip"] == 7 and later["weights"] == report["weights"]
    assert subprocess.run(STUDIO + ["--inspect-rom", path, "--skip", "3600"],
                          capture_output=True, timeout=5).returncode != 0
    evidence = root / "local.rae"
    command = STUDIO + ["--explore-rom",path,"--frames","96","--save",evidence]
    long_run = json.loads(subprocess.check_output(command,timeout=30))
    assert long_run["verified"] and long_run["finish"] is None and long_run["frames"]==96
    assert long_run["states"] > 1 and evidence.read_bytes().startswith(b"RAEDIAG1")
    assert subprocess.run(command, capture_output=True, timeout=5).returncode != 0
    assert path.read_bytes() == rom
    print("ROM passed: two independent effects, negative delta, ambiguous policy abstains")


def experiment(root):
    data = export(root / "echo.html", "--learn", "--echo", "--baselines", "--jobs", "4")
    assert data["profile"] == "ECHO" and data["status"] == "verified"
    p = data["players"][0]
    assert p["group"] == "Research" and p["finish"] == 8
    study = p["study"]
    assert study["trials"] == 5 and study["unique_action"] == 16
    assert {"button": 16, "offset": 140, "delta": 1, "lag": 2} in study["weights"]
    assert all(w["lag"] == 2 for w in study["weights"])
    assert {t["group"] for t in data["tables"]} == {"Baseline", "Research"}
    print("Impulse passed: ECHO 37 reached frame 8 after five reset trials", study)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        check_cold(root / "studio.html")
        subprocess.run(["python3", "tests/browser_smoke.py", str(root / "studio.html"), "studio"],
                       timeout=40, check=True)
        memory_test(root)
        live(root)
        live(root, split=True)
        inspect_rom(root)
        experiment(root)
        subprocess.run(["python3", "tests/browser_smoke.py", str(root / "echo.html"), "studio"],
                       timeout=40, check=True)
