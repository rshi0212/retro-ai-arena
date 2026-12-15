"""End-to-end test against the paired RAE binary. No real inference or API key."""

import base64
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
import threading
import time
from urllib.error import HTTPError
from urllib.request import urlopen

HOST = "target/rae/target/debug/rae-host"
WATCH = ["target/debug/arena-watch", HOST]


def run(*args, fails=False):
    result = subprocess.run(WATCH + list(args), capture_output=True, text=True,
                            timeout=40, env={**os.environ, "OLLAMA_API_KEY": ""})
    assert (result.returncode != 0) == fails, (result.stdout, result.stderr)
    return result


def read_recording(path):
    body = path.read_text()
    return json.loads(re.search(r'id="payload">(.*?)</script>', body).group(1))


class MockChat(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        assert self.path == "/api/chat" and not self.headers.get("Authorization")
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert request["stream"] is False and request["model"] == "fixture"
        message = request["messages"][1]
        obs = json.loads(message["content"])
        step = self.server.calls
        assert obs["boundary"] == len(obs["history"]) == step
        assert obs["remaining"] == 16 - step and obs["ram_bytes"] == 2048
        assert obs["previous_buttons"] == (128 if step else 0)
        if step and self.server.vision:
            assert len(message["images"]) == 1
            image = base64.b64decode(message["images"][0], validate=True)
            assert image.startswith(b"\x89PNG\r\n\x1a\n")
            self.server.images.append(message["images"][0])
        else:
            assert "images" not in message
        self.server.calls += 1
        action = json.dumps({"buttons": self.server.button})
        body = json.dumps({"done": True, "message": {"content": action}}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def test_model(root):
    with ThreadingHTTPServer(("127.0.0.1", 0), MockChat) as server:
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        try:
            opts = ["--local", "fixture", "--ollama-port", str(server.server_port)]
            for vision in [False, True]:
                server.vision, server.calls, server.images, server.button = vision, 0, [], 128
                out = root / f"model-{vision}.html"
                result = run(*opts, *(["--vision"] if vision else []), "--export", out)
                assert "verified_frames=16 finish=6" in result.stdout
                frames = read_recording(out)["frames"]
                assert server.calls == len(frames) == 16
                if vision:
                    assert server.images == [f["png"] for f in frames[:-1]]
            server.calls, server.button = 0, 192
            out = root / "invalid.html"
            result = run(*opts, "--export", out, fails=True)
            assert "invalid button mask" in result.stderr
            assert server.calls == 1 and not out.exists()
            result = run("--cloud", "fixture", "--export", out, fails=True)
            assert "OLLAMA_API_KEY" in result.stderr and not out.exists()
        finally:
            server.shutdown()
            worker.join()
    print("Mock chat passed: RAM only, RAM + previous PNG, invalid action, absent key")


def test_http():
    proc = subprocess.Popen(WATCH + ["--idle", "--port", "0"], stdout=subprocess.PIPE, text=True)
    try:
        url = proc.stdout.readline().strip()
        assert re.fullmatch(r"http://127\.0\.0\.1:[0-9]+/", url), url
        assert b'id="payload">null</script>' in urlopen(url, timeout=5).read()
        end = time.monotonic() + 20
        while True:
            state = json.load(urlopen(url + "state", timeout=5))
            if state["status"] == "verified":
                break
            assert time.monotonic() < end
            time.sleep(0.1)
        assert len(state["frames"]) == 16 and state["finish"] is None
        try:
            urlopen(url + "state", data=b"", timeout=5)
            raise AssertionError("POST accepted")
        except HTTPError as err:
            assert err.code == 404
    finally:
        proc.terminate()
        proc.wait(timeout=5)
    print("Read-only spectator passed: HTML, verified idle replay, POST denied")


def test_export(root):
    out, trace = root / "probe.html", root / "probe.rae"
    result = run("--export", out, "--trace", trace)
    assert "verified_frames=16 finish=14" in result.stdout
    before = out.read_bytes()
    run("--export", out, fails=True)
    assert out.read_bytes() == before
    data = read_recording(out)
    frames = data["frames"]
    assert data["status"] == "verified" and data["finish"] == 14
    assert [f["id"] for f in frames] == list(range(1, 17))
    assert [f["buttons"] for f in frames] == [0, 1, 2, 4, 8, 16, 32, 64] + [128] * 8
    assert frames[7]["png"] != frames[8]["png"]
    assert [66, 0, 1] in frames[8]["diff"]
    subprocess.run(["target/debug/arena-demo", HOST, "--verify", trace], check=True, timeout=20)
    print("Offline replay passed: probe finish=14, RAM and video changed together")
    return data


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        root = Path(directory)
        data = test_export(root)
        if os.getenv("EXPORT_TEST_FIXTURE") == "1":
            import zlib
            import textwrap
            pics = data["pics"] = list(dict.fromkeys(f["png"] for f in data["frames"]))
            for f in data["frames"]:
                f["png"] = pics.index(f["png"])
            print("ORBIT_BEGIN")
            print(textwrap.fill(base64.b64encode(zlib.compress(json.dumps(data).encode(),9)).decode(),76))
            print("ORBIT_END")
        test_model(root)
        test_http()
