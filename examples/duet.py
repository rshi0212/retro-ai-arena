"""Reproducible public experiments. No model, credentials or network required."""
import argparse
import csv
import json
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

TEMPLATE = Path(__file__).resolve().parents[1] / "apps/studio/src/chords.html"


def experiment(args, root):
    roms = {}
    for number in (37, 47, 101, 202):
        cart = root / f"anon-{len(roms)}.nes"
        subprocess.run([args.host, "--make-rom", "duet", str(number), cart], check=True)
        roms[number] = cart
    runs = []
    prior = root / "pairs.json"

    def play(number, label, *flags):
        page = root / f"run{len(runs)}.html"
        proc = subprocess.run([args.studio, args.host, "--chords-rom", roms[number],
                               *flags, "--export", page], text=True, capture_output=True, timeout=180)
        if proc.returncode:
            raise RuntimeError(proc.stderr[-500:])
        data = json.loads(re.search(r'id="chords">(.+?)</script>', page.read_text())[1])
        result = data["result"]
        assert json.loads(proc.stdout)["result"]["finish"] == result["finish"]
        assert data["profile"] == f"Duet {number}"
        data["label"] = label
        runs.append(data)
        print("Duet passed:", number, label, "trials", data["trials"], "probe", result["probe"],
              "frames", result["measured"], result["finish"], "sinks", data["sinks"],
              "guess", data["guess"], "pairs", data["pairs"], flush=True)
        return data

    play(37, "source", "--save-prior", prior)
    play(37, "singles", "--singles")
    play(37, "short", "--horizon", "1")
    for number in (101, 47):
        play(number, "cold")
        play(number, "transfer", "--prior", prior)
    play(202, "ambiguous")
    play(202, "short", "--horizon", "1")
    images = {}
    for s in runs:
        for node in s["nodes"]:
            node["png"] = images.setdefault(node["png"], len(images))
        result = s["result"]
        if "film" in result:
            result["film"] = [images.setdefault(x, len(images)) for x in result["film"]]
    return {"sets": runs, "images": list(images)}


def save(data, out):
    out.mkdir(parents=True, exist_ok=False)
    raw = json.dumps(data, separators=(",", ":"), allow_nan=False)
    (out / "Duet.json").write_text(raw + "\n")
    body = TEMPLATE.read_text().replace("__CHORDS__", raw.replace("<", "\\u003c"), 1)
    (out / "Duet.html").write_text(body)
    with (out / "Duet.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow("样本 组别 观察后续帧数 试验次数 复核次数 状态数 无响应状态数 推测终点 裁判终点 首通试验 初次路线帧数 验证路线帧数 实际逐帧按键掩码".split())
        for s in data["sets"]:
            v = s["result"]
            writer.writerow([s["profile"], s["label"], s["horizon"], s["trials"], s["replays"],
                             len(s["nodes"]), len(s["sinks"]), s["guess"], v["node"], v["probe"],
                             v["measured"], v["finish"], " ".join(map(str, v["route"] or []))])


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("studio", type=Path, nargs="?")
    p.add_argument("host", type=Path, nargs="?")
    p.add_argument("output", type=Path)
    p.add_argument("--recorded", action="store_true")
    args = p.parse_args()
    if args.recorded:
        if args.studio or args.host:
            p.error("use --recorded with an output directory only")
        fixture = Path(__file__).resolve().parents[1] / "tests/fixtures/duet.json"
        save(json.loads(fixture.read_bytes()), args.output)
    else:
        if not args.studio or not args.host:
            p.error("live experiment requires STUDIO HOST OUTPUT")
        with TemporaryDirectory() as temp:
            save(experiment(args, Path(temp)), args.output)
