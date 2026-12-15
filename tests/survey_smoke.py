"""Black-box exploration of files produced by a separate process."""
import base64
import hashlib
import json
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

HOST = "target/rae/target/release/rae-host"
STUDIO = "target/debug/arena-studio"


def survey(rom, *opts, fail=False):
    p = subprocess.run([STUDIO, HOST, "--survey-rom", rom, *opts], text=True,
                       capture_output=True, timeout=90)
    assert (p.returncode != 0) == fail, (p.stderr[-450:], p.stdout[:160])
    if not fail:
        report = json.loads(p.stdout)
        assert report["sha256"] == hashlib.sha256(rom.read_bytes()).hexdigest()
        assert report["finish"] is None
        print(rom.name, report["sense"], report["states"], report["probes"],
              report["restored"], report["candidate"], flush=True)
        return report


def check_goal(rom, keys):
    # Only the post-run test knows the completion icon of these two games.
    commands = "".join(f"STEP {i} {i} {b} 1 1\nVIDEO\n" for i, b in enumerate(keys))
    out = subprocess.check_output([HOST, "--rom", rom], text=True, input=commands+"SEAL\n", timeout=10)
    images = [line.split()[-1] for line in out.splitlines() if line.startswith("VIDEO ")]
    assert len(images) == len(keys)
    assert out.endswith(f"VERIFIED {len(keys)}\n")
    # Palette entry 48 is 'w' in the host's 6-bit alphabet.
    assert [img[29*256+200] == "w" for img in images] == [False]*(len(keys)-1)+[True]


def read_page(page, report):
    data = json.loads(re.search(r'id="survey">(.+?)</script>', page.read_text())[1])
    assert {k:v for k,v in data.items() if k != "images"} == report
    assert len(data["images"]) == data["states"]
    assert all(base64.b64decode(s).startswith(b"\x89PNG") for s in data["images"])
    return data


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    a, b = root / "a.nes", root / "b.nes"
    for game, file in [("dock", a), ("pulse", b)]:
        cmd = [HOST, "--make-rom", game, "37", file]
        subprocess.run(cmd, check=True)
        assert subprocess.run(cmd, capture_output=True).returncode != 0
    cache = root / "memory"
    opts = ["--memory", cache]
    page = root / "one.html"
    partial = survey(a, *opts, "--rounds", "12")
    assert partial["probes"] == 12 and not partial["complete"] and not partial["candidate"]
    full = survey(a, *opts, "--export", page)
    assert full["complete"] and full["restored"] == 12 and full["replay_verified"]
    assert full["idle_ram"] == 1 and full["idle_pixels"] > 0
    assert full["candidate"] == [0, 64, 64, 64, 128, 32, 32, 64]
    assert full["direct"] == full["candidate"][1:]
    assert full["deltas"][full["path"][2]][0] == 0 and full["deltas"][full["path"][4]][0] == 1
    check_goal(a, full["candidate"])
    check_goal(a, full["direct"])
    first = read_page(page, full)
    video = survey(a, "--sense", "video", *opts)
    ram = survey(a, "--sense", "ram", *opts)
    assert not ram["candidate"] and not video["candidate"]
    assert not ram["restored"] and not video["restored"]
    assert full["states"] > video["states"] > ram["states"] == 1
    second_page = root / "two.html"
    pulse = survey(b, *opts, "--export", second_page)
    assert pulse["states"] == 8 and pulse["probes"] == 72 and pulse["restored"] == 0
    assert pulse["candidate"] == [0,32,64,128] and pulse["replay_verified"]
    assert pulse["direct"] == pulse["candidate"][1:]
    check_goal(b, pulse["candidate"])
    check_goal(b, pulse["direct"])
    print("Direct paths passed: 7 and 3 frames, marker appears only at the end")
    second = read_page(second_page, pulse)
    first["comparison"] = [ram, video]
    joined = json.dumps({"sets": [first,second]},separators=(",", ":"))
    html = re.sub(r'(?<=id="survey">).+?(?=</script>)',lambda _:joined,page.read_text())
    dual = root / "both.html"
    dual.write_text(html)
    subprocess.run(["python3","tests/browser_smoke.py",dual,"survey"],check=True,timeout=40)
    print("Survey passed: cold prefixes, independent markers, RAM vs video vs fusion")
    survey(a, "--export", page, fail=True)
    survey(a, "--rounds", "513", fail=True)
    survey(a, "--hold", "0", fail=True)
    clone = root / "other.nes"
    clone.write_bytes(b.read_bytes())
    recalled = survey(clone, *opts)
    assert recalled["restored"] == 72 and recalled["new_frames"] == 0
    isolated = survey(clone, *opts, "--hold", "2", "--rounds", "1")
    assert isolated["restored"] == 0
    for f in cache.rglob("*.rae"):
        raw = bytearray(f.read_bytes())
        raw[35] ^= 1
        f.write_bytes(raw)
    survey(a, *opts, fail=True)
    print("Journal passed: renamed image, independent timing and altered replay")
    # Independent 6502 loop with an endless A-driven counter and no completion state.
    local = bytearray(16 + 16384)
    local[:5] = b"NES\x1a\x01"
    code = bytes.fromhex("ad 02 20 10 fb a9 01 8d 16 40 a9 00 8d 16 40 ad 16 40 29 01 f0 02 e6 71 4c 00 80")
    local[16:16+len(code)] = code
    local[-3] = 128
    path = root / "counter.nes"
    path.write_bytes(local)
    small = root / "counter.html"
    counter = survey(path,"--rounds","20","--export",small)
    assert not counter["complete"] and not counter["candidate"] and not counter["direct"]
    assert path.read_bytes() == local
    subprocess.run(["python3","tests/browser_smoke.py",small,"survey"],check=True,timeout=40)
    print("Counter passed: budget stopped the search without a false finish")
    # Input is ignored on the first frame. Dropping the wait must be rejected
    # even though the remaining action reaches a deterministic observation.
    delayed = root / "delayed.nes"
    code = bytes.fromhex("ad 02 20 10 fb a9 01 8d 16 40 a9 00 8d 16 40 e6 02 a5 02 c9 01 f0 0b "
                         "ad 16 40 29 01 f0 04 a9 01 85 71 4c 00 80")
    local[16:16+len(code)] = code
    delayed.write_bytes(local)
    wait = survey(delayed)
    assert wait["candidate"] == [0,1] and wait["direct"] is None
    print("Delayed start passed: required first wait preserved")
