"""QUEST cold learning, shorter replay, and fresh-process recall."""
import base64
import json
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

STUDIO = ["target/debug/arena-studio", "target/rae/target/debug/rae-host"]


def trial(*args, fail=False):
    proc = subprocess.run(STUDIO + list(args), capture_output=True, text=True, timeout=60)
    assert (proc.returncode != 0) == fail, (proc.stderr[-600:], proc.stdout[:300])
    if not fail:
        return json.loads(proc.stdout)


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    page = root / "quest.html"
    flags = ["--quest", "37", "--memory", root / "memory"]
    result = trial(*flags, "--export", page)
    cold, route = result["runs"]
    assert cold["entered"] and cold["stages"] == 1 and cold["falls"] == cold["returns"] > 0
    assert cold["finish"] > 11 and len(cold["actions"]) == 256
    assert route["finish"] == 11 and route["actions"] == [8]+[32]*5+[4]*5
    assert route["falls"] == 0 and route["stages"] == 1
    assert result["ignored"] == [33, 53] and not result["recalled"]
    data = json.loads(re.search(r'id="quest">(.+?)</script>', page.read_text()).group(1))
    assert all(base64.b64decode(s).startswith(b"\x89PNG") for s in data["images"])
    assert data["runs"][1]["frames"][-1]["phase"] == "clear"
    assert len(data["runs"][0]["frames"]) == 256
    assert cold["finish"] == 135 and cold["falls"] == 16
    print("QUEST 37 passed: 16 recoveries, first finish 135, cold route 11")
    subprocess.run(["python3", "tests/browser_smoke.py", str(page), "quest"], check=True, timeout=40)
    again = trial(*flags)
    assert again["recalled"] and again["runs"][0]["actions"] == route["actions"]
    assert not trial("--quest","38","--memory",root/"memory","--frames","16")["recalled"]
    trial(*flags, "--export", page, fail=True)
    trial("--quest", "37", "--frames", "3601", fail=True)
    stored = next((root / "memory").rglob("*.rae"))
    modified = bytearray(stored.read_bytes())
    modified[2060] = 0
    stored.write_bytes(modified)
    trial(*flags,fail=True)
    print("Route storage passed: recall, isolation, frame limits and replay mismatch")
