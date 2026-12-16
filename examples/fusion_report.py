"""Build the offline comparison from measured costs and separate Studio replays."""
from hashlib import sha256
import json
from pathlib import Path
import sys

from regions import GAMES


def costs(rows, mode):
    runs = [r[mode] for r in rows]
    totals = {k: sum(r.get(k, 0) for r in runs)
              for k in ("probes", "frames", "visual_frames", "control_frames", "controls", "logical")}
    assert totals["logical"] == totals["frames"] + totals["visual_frames"] + totals["control_frames"]
    return dict(totals, passed=sum(r["correct"] is True for r in runs),
                failed=sum(r["correct"] is False for r in runs))


def render(out):
    study = json.loads((out / "Fusion.json").read_text(encoding="utf-8"))
    demo = json.loads((out / "Fusion-demo.json").read_text(encoding="utf-8"))
    template = (out / "Beacon-goal.json").read_bytes()
    assert study["format"] == "fusion-study/1"
    assert sha256(template).hexdigest() == study["template_sha256"]
    assert set(demo) == {"win", "short", "late", "relay", "pulse", "damaged"}
    for d in demo.values():
        assert d["template_sha256"] == study["template_sha256"]
        assert len(d.get("comparisons", [])) == d["control_processes"]
        for frames in [d["images"], *d.get("comparisons", [])]:
            assert len(frames) == len(d["route"]) + 2 and all(f.startswith("iVBOR") for f in frames)

    rows = study["cases"]
    groups = {}
    for name in ["all", *GAMES]:
        subset = [r for r in rows if name in ("all", r["game"])]
        groups[name] = dict(n=len(subset), regions=costs(subset, "regions"), fusion=costs(subset, "mixed"))
    losses = []
    for name in ["short", "late", "relay"]:
        checks = ([c for _, c in study["relay"]] if name == "relay"
                  else [r[name] for r in rows if name in r])
        losses.append([len(checks), sum(c["strict"] == study["points"] for c in checks),
                       sum(c["matched"] for c in checks)])
    damaged = costs(rows, "damaged")
    assert damaged["passed"] == damaged["failed"] == damaged["controls"] == 0
    data = dict(demo=demo, groups=groups, losses=losses, points=study["points"])
    page = Path(__file__).with_name("fusion.html").read_text(encoding="utf-8")
    payload = json.dumps(data, separators=(",", ":")).replace("<", r"\u003c")
    (out / "Fusion.html").write_text(page.replace("__DATA__", payload),
                                     encoding="utf-8", newline="\n")


if __name__ == "__main__":
    render(Path(sys.argv[1]))
