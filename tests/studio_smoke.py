"""Paired LAB/1, persisted experience and trusted dashboard tests."""
import base64
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import zlib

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
    b = export(root / "second.html", *opts)
    assert [(p["memory"], p["finish"]) for p in [a["players"][0], b["players"][0]]] == [(0,11),(1,6)]
    c = export(root / "other.html", "--challenge", "255", *opts)
    assert c["players"][0]["memory"] == 0 and c["players"][0]["finish"] == 13
    assert c["players"][0]["bindings"] != a["players"][0]["bindings"]
    for file in directory.rglob("*.rae"):
        file.write_bytes(b"corrupt")
    bad = export(root / "rejected.html", *opts, fail=True)
    assert bad["status"] == "partial" and all(p["status"] == "failed" for p in bad["players"])
    print("Archive passed: verified cold 11, recalled 6, isolated variant 255, corrupted experience refused")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        data = check_cold(root / "studio.html")
        if os.getenv("LAB_SAMPLE") == "1":
            # Only the bundled original offline baselines are included.
            print("SAMPLE_START")
            sample = base64.b64encode(zlib.compress(json.dumps(data, sort_keys=True).encode(),9)).decode()
            for at in range(0,len(sample),100):
                print(sample[at:at+100])
            print("SAMPLE_STOP")
        memory_test(root)
