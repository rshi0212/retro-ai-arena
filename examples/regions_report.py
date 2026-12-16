"""Render a portable offline comparison with reviewed NES frames and per-case costs."""
from hashlib import sha256
import json
from pathlib import Path
import sys

from regions import GAMES, MODES, STYLES


def render(out):
    data = json.loads((out / "Regions.json").read_text(encoding="utf-8"))
    template = (out / "Beacon-goal.json").read_bytes()
    assert data["format"] == "beacon-regions/1"
    assert sha256(template).hexdigest() == data["template_sha256"]
    demo = json.loads((out / "Regions-demo.json").read_text(encoding="utf-8"))
    for game in GAMES:
        assert list(demo[game]) == STYLES
        for v in demo[game].values():
            assert v["image"].startswith("iVBOR")
    assert len(demo["miss"]) == 3
    # Keep the page small enough to inspect locally on a phone. Full event
    # records for both arms remain in the adjacent JSON.
    cases = data.pop("cases")
    rows = []
    for r in cases:
        def brief(a):
            return [a["probes"], a["frames"] + a["visual_frames"], a["correct"],
                    max(c[2] for c in a["checks"])]
        results = [[brief(r["styles"][s][m]) for m in MODES] for s in STYLES]
        rows.append([r["game"], r["id"], results])
    decoys = [r["decoy"] for r in cases if r["decoy"]]
    data.update(rows=rows, demo=demo, styles=STYLES, games=GAMES, losses=len(decoys),
                fooled=[sum(d[i] == data["points"] for d in decoys) for i in range(2)])
    page = Path(__file__).with_name("regions.html").read_text(encoding="utf-8")
    payload = json.dumps(data, separators=(",", ":")).replace("<", r"\u003c")
    (out / "Regions.html").write_text(page.replace("__DATA__", payload),
                                       encoding="utf-8", newline="\n")


if __name__ == "__main__":
    render(Path(sys.argv[1]))
