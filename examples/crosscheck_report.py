"""Render a self-contained budget explorer and aligned route viewer."""
from hashlib import sha256
import json
from pathlib import Path
import sys

from crosscheck import STYLES, MODES, encode


def render(out):
    study = json.loads((out / "Crosscheck.json").read_bytes())
    clips = json.loads((out / "Crosscheck-demo.json").read_bytes())
    assert study["format"] == "crosscheck-study/1" and study["styles"] == STYLES
    assert study["modes"] == MODES and len(study["cases"]) == 224
    for key, name in [("template_sha256", "Beacon-goal.json"), ("model_sha256", "Context-model.json")]:
        assert sha256((out / name).read_bytes()).hexdigest() == study[key]
    sample, = [c for c in study["cases"] if c["id"] == 1]
    demo = {}
    for depth, style in enumerate(STYLES[3:], 1):
        hits = sample[style][depth]["hits"]
        assert len(hits) == 2 and hits[0][2] != hits[1][2]
        assert len(clips[style]) == 8 and all(x.startswith("iVBOR") for x in clips[style])
        demo[style] = dict(frames=clips[style], hits=hits)
    rows = {}
    for style in STYLES:
        rows[style] = [[r["id"], *[[arm["trials"], arm["logical"], arm["status"]] for arm in r[style]]]
                       for r in study["cases"]]
    payload = encode(dict(rows=rows, demo=demo)).decode().replace("<", r"\u003c")
    page = Path(__file__).with_name("crosscheck.html").read_text(encoding="utf-8")
    (out / "Crosscheck.html").write_text(page.replace("__DATA__", payload), encoding="utf-8", newline="\n")


if __name__ == "__main__":
    render(Path(sys.argv[1]))
