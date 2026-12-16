"""Audit calibration evidence, paired trials and palette invariance."""
import csv
from hashlib import sha256
from itertools import product
import json
from pathlib import Path
import re
import sys

from rally import GAMES, HERE, INTERVALS, verify, verify_pictures


def encode(data):
    return json.dumps(data, ensure_ascii=False, separators=(",", ":"))


def export(folder, log, out):
    out.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((folder/"manifest.json").read_bytes())
    records = iter(map(json.loads, log.read_text().splitlines()))
    groups, pictures, rows = [], [], []
    for game, offset in product(GAMES, [0, 7]):
        assert sha256((folder/(game+".nes")).read_bytes()).hexdigest() == manifest[game]["tested"]
        group = next(records)
        assert (group["game"], group["offset"]) == (game, offset)
        frames = group.pop("pictures")
        verify_pictures(frames, 25)
        pictures.append(frames)
        model = group["model"]
        assert (model["cost"], model["samples"], model["resets"]) == (960, 625, 11)
        assert len(model["track"]) == 4
        turns = [y for t, y in model["turns"] if 0 < t <= 600]
        assert [min(turns), max(turns)] == model["rails"]
        if offset:
            expected = groups[-1]["model"].copy()
            for key in ("paddles", "ball"):
                expected[key] = sorted((c+offset) % 64 for c in expected[key])
            assert model == expected
            alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
            table = str.maketrans(alphabet, alphabet[offset:] + alphabet[:offset])
            assert frames == [[[i, s.translate(table)] for i, s in diff] for diff in pictures[-2]]
        runs = group["runs"] = []
        for interval, mode in product(INTERVALS, ["auto", "left", "right"]):
            obj = next(records)
            r = obj["run"]
            assert (obj["game"], obj["offset"], obj["mode"], r["interval"]) == (game, offset, mode, interval)
            assert r["policy"] == ["Predict"] * 2
            verify(game, r)
            if offset and mode == "auto":
                assert groups[-1]["runs"][len(runs)] == dict(mode=mode, **r)
            runs.append(dict(mode=mode, **r))
            rows.append([game, offset, interval, mode, *r["score"], *r["returns"], r["longest"]])
        groups.append(group)
    assert next(records, None) is None
    with (out/"Scout.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["game", "offset", "interval", "scout_side", "score1", "score2", "returns1", "returns2", "longest"])
        writer.writerows(rows)
    data = dict(format="scout/1", sources=manifest, groups=groups)
    (out/"Scout.json").write_text(encode(data)+"\n")
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    data["colors"] = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(data["colors"]) == 64
    for group, frames in zip(groups, pictures, strict=True):
        group["pictures"] = frames
        for run in group["runs"]:
            for key in ("inputs", "decisions", "events"):
                del run[key]
    html = (HERE/"scout.html").read_text().replace("__DATA__", encode(data).replace("<", r"\u003c"))
    (out/"Scout.html").write_text(html)
    print("Scout verified", len(rows), "cold replays and 8 identical self-play pairs")


if __name__ == "__main__":
    export(*map(Path, sys.argv[1:]))
