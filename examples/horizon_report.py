"""Embed observed search stages, the paired costs and six real replays for Relay #1."""
from hashlib import sha256
import json
from pathlib import Path
import sys

from horizon import STYLES, MODES, encode


def render(out):
    study = json.loads((out / "Horizon.json").read_bytes())
    demo = json.loads((out / "Horizon-demo.json").read_bytes())
    assert study["format"] == "horizon-study/1" and study["styles"] == STYLES
    assert study["modes"] == MODES and len(study["cases"]) == 224
    for k, name in [("template_sha256", "Beacon-goal.json"), ("model_sha256", "Context-model.json")]:
        assert sha256((out / name).read_bytes()).hexdigest() == study[k]
    rows = {}
    for style in STYLES:
        rows[style] = []
        for row in study["cases"]:
            arms = row[style]
            _, _, _, auto, _, cut = arms
            if row["id"] == 1 and style in STYLES[3:]:
                assert len(demo[style]) == 8 and all(png.startswith("iVBOR") for png in demo[style])
                assert len(auto["hits"]) == 2
            steps = [[s["depth"], s["at"], s["open"], s["min_extra"]] for s in auto["stages"]]
            costs = [[a["trials"], a["logical"], a["status"]] for a in arms]
            rows[style].append(dict(id=row["id"], costs=costs, hits=auto["hits"], steps=steps,
                                    open=[auto["open"], cut["open"]], floor=cut.get("min_extra")))
    payload = encode(dict(rows=rows, demo=demo)).decode().replace("<", r"\u003c")
    page = Path(__file__).with_name("horizon.html").read_text(encoding="utf-8")
    (out / "Horizon.html").write_text(page.replace("__DATA__", payload), encoding="utf-8", newline="\n")


if __name__ == "__main__":
    render(Path(sys.argv[1]))
