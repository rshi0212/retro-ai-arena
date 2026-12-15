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


def test_realtime(root):
    out = root / "realtime.html"
    run("--right", "--fps", "10", "--export", out)
    data = read_recording(out)
    assert data["fps"] == 10 and data["status"] == "verified"
    assert data["frames"][-1]["us"] >= 1590000
    assert data["finish"] is not None and data["finish"] >= 6
    assert data["misses"] == sum(f["buttons"] == 0 for f in data["frames"])
    assert sum(f["buttons"] == 128 for f in data["frames"][:data["finish"]]) == 6
    print("Realtime passed: 16 absolute slots at 10 fps, motion and independent video replay")


def test_video_divergence(root):
    # Leave inputs and RAM untouched. Only the second host reports one
    # different palette index, and only at boundary nine.
    wrapper = root / "video-fixture"
    wrapper.write_text("""#!/usr/bin/env python3
from pathlib import Path
import subprocess
import sys

marker = Path(__file__).with_suffix('.seen')
replaying = marker.exists()
marker.touch()
with subprocess.Popen(['target/rae/target/debug/rae-host', '--demo'],
                      stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as host:
    print(host.stdout.readline(), end='', flush=True)
    for command in sys.stdin:
        host.stdin.write(command)
        host.stdin.flush()
        answer = host.stdout.readline()
        if replaying and answer.startswith('VIDEO 9 '):
            changed = 'A' if answer[-2] != 'A' else 'B'
            answer = answer[:-2] + changed + answer[-1:]
        print(answer, end='', flush=True)
        if command.strip() == 'SEAL':
            break
""")
    wrapper.chmod(0o700)
    report, trace = root / "mismatch.html", root / "mismatch.rae"
    result = subprocess.run([WATCH[0], wrapper, "--export", report, "--trace", trace],
                            capture_output=True, text=True, timeout=25)
    assert result.returncode and "video divergence at boundary 9" in result.stderr, result.stderr
    assert not report.exists() and not trace.exists()
    print("Video check passed: one altered pixel rejected at boundary 9")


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


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        root = Path(directory)
        test_export(root)
        subprocess.run(["python3", "tests/browser_smoke.py", str(root / "probe.html")],
                       check=True, timeout=35)
        test_realtime(root)
        test_video_divergence(root)
        test_model(root)
        test_http()
