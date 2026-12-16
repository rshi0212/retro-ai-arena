"""Pinned, opt-in third-party NES input survey. Never export ROMs or save data."""
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
KEYS = ["松开", "A", "B", "Select", "Start", "上", "下", "左", "右"]
PREFIX = [(0, 60)] * 3 + [(8, 4)] + [(0, 60)] * 2


def download(item, cache):
    path = cache / (item["sha256"] + ".nes")
    if not path.exists():
        data = subprocess.check_output(["curl", "--proto", "=https", "--retry", "3", "--max-time", "45",
                                        "--max-filesize", "1048576", "-fsSL", item["url"]])
        if sha256(data).hexdigest() != item["sha256"]:
            raise ValueError("upstream digest mismatch for " + item["name"])
        path.write_bytes(data)
    raw = path.read_bytes()
    if sha256(raw).hexdigest() != item["sha256"]:
        raise ValueError("invalid cached ROM " + str(path))
    return raw


def compatibility(raw):
    # Only for the explicitly pinned fixtures. Keep PRG and CHR bytes intact.
    size = 16 + raw[4]*16384 + raw[5]*8192
    if len(raw) == size + 8192 and not any(raw[size:]):
        return raw[:size], "去除末尾 8 KiB 零填充"
    if len(raw) == size and raw[6:16] == bytes([1, 8]) + bytes(8):
        return raw[:7] + bytes(1) + raw[8:], "NROM 按 iNES 读取"
    if len(raw) == size and raw[6] in (66, 67) and raw[7:16] == bytes([0, 1]) + bytes(7):
        return raw[:6] + bytes([raw[6] & ~2, 0, 0]) + raw[9:], "MMC3 使用易失内存，不测存档"
    return None, ""


def replay(host, rom, steps):
    script, frame, receipts = [], 0, []
    for i, (key, duration) in enumerate(steps):
        script.append(f"STEP {i} {frame} {key} {duration} {duration}\nVIDEO\n")
        frame += duration
        receipts.append((f"OK {i} {frame}", f"VIDEO {frame} 256 240 "))
    proc = subprocess.run([host, "--rom", rom], input="".join(script), capture_output=True,
                          text=True, timeout=20)
    if proc.returncode:
        return None, proc.stderr.strip()[:140]
    lines = proc.stdout.splitlines()
    if len(lines) != 1 + 2*len(steps) or lines[0] != "RAE/1 STEP RAM 2048":
        return None, next((s[:100] for s in lines if s.startswith("ERR")), "protocol")
    video = []
    for i, (ok, prefix) in enumerate(receipts):
        response, pixels = lines[2*i+1:2*i+3]
        if response != ok or not pixels.startswith(prefix):
            return None, response[:100]
        data = pixels[len(prefix):]
        if not re.fullmatch("[A-Za-z0-9+/]{61440}", data):
            raise ValueError("bad video")
        video.append(data)
    return video, ""


def survey(host, rom, raw, item, images):
    rom.write_bytes(raw)
    result = dict(item, mode="原版", error="", trials=[])
    video, error = replay(host, rom, PREFIX)
    if error:
        result["original_error"] = error
        copy, description = compatibility(raw)
        if copy:
            rom.write_bytes(copy)
            result.update(mode=description, copy_sha256=sha256(copy).hexdigest())
            video, error = replay(host, rom, PREFIX)
    if error:
        result.update(error=error, mode="未运行")
        return result
    for i, label in enumerate(KEYS):
        key = 0 if not i else 1 << (i-1)
        steps = PREFIX + [(key, 18), (0, 12)]
        a, err = replay(host, rom, steps)
        if err:
            result.update(error=err, mode="未完成")
            return result
        if a[:-2] != video or replay(host, rom, steps) != (a, ""):
            raise ValueError("non-deterministic checkpoints: " + item["name"])
        if not key:
            idle = a[-2:]
        delta = [sum(u != v for u, v in zip(x, y)) for x, y in zip(a[-2:], idle)]
        result["trials"].append(dict(key=label, mask=key, delta=delta,
                                      pictures=[images.setdefault(x, len(images)) for x in a[-2:]],
                                      digest=sha256("".join(a).encode()).hexdigest()))
    return result


def run(host, cache, out):
    cache.mkdir(parents=True, exist_ok=True)
    out.mkdir(parents=True, exist_ok=True)
    rows, images = [], {}
    with TemporaryDirectory() as tmp:
        for item in json.loads((HERE / "homebrew.json").read_text()):
            result = survey(host, Path(tmp)/"test.nes", download(item, cache), item, images)
            rows.append(result)
            print(item["name"], result["mode"], result["error"],
                  [t["key"] for t in result["trials"] if any(t["delta"])], flush=True)
    data = dict(format="homebrew/1", prefix=PREFIX, hold=18, release=12, games=rows)
    (out/"Homebrew.json").write_text(json.dumps(data, ensure_ascii=False, indent=2)+"\n")
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    data["colors"] = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(data["colors"]) == 64
    data["images"] = list(images)
    page = (HERE/"homebrew.html").read_text()
    (out/"Homebrew.html").write_text(page.replace("__DATA__", json.dumps(data, ensure_ascii=False)
                                                  .replace("<", r"\u003c")))


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
