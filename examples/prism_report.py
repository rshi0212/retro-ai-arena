"""Compact the study and join five recorded pairs to their diagnostic traces."""
from hashlib import sha256
import json
from pathlib import Path
import sys

from prism import DEMO, STYLES, NEW, encode


def render(out):
    study = json.loads((out / "Prism.json").read_bytes())
    demo = json.loads((out / "Prism-demo.json").read_bytes())
    assert study["format"] == "prism-study/1" and study["styles"] == STYLES
    assert len(study["cases"]) == 224 and demo["demos"].keys() == DEMO.keys()
    for k, name in [("template_sha256", "Beacon-goal.json"), ("model_sha256", "Context-model.json")]:
        assert sha256((out / name).read_bytes()).hexdigest() == study[k]
    assert all(s.startswith("iVBOR") for s in demo["images"])
    rows = {}
    for style in STYLES:
        rows[style] = []
        for entry in study["cases"]:
            r = entry[style]
            p = r["prism"]
            split = p["split"] or {}
            winner, = [node for node, (_, _, won) in zip(p["nodes"], r["hits"], strict=True) if won]
            rows[style].append(dict(id=entry["id"], before=p["start"], after=r["trials"],
                                    old=r["pivot_selected"], selected=p["selected"], winner=winner, reason=p["reason"],
                                    fork=r["fork"], trigger=split.get("trigger"), diag=len(p["diagnostics"]),
                                    replay=len(p["replay"]), frames=r["logical"], prior=r["pivot_logical"]))
            if entry["id"] == DEMO.get(style):
                d = demo["demos"][style]
                assert d["seed"] == entry["id"] and d["alternate"] == p["diagnostics"][0][0]
                assert d["canonical"] == p["diagnostics"][1][0][:-2]
                assert d["tail"] == (p["diagnostics"][-1][0][r["fork"]:] if split["added"] is None
                                     else [0, split["witness"]])
                assert len(d["videos"]) == 2
                for clip in d["videos"]:
                    assert len(clip) == r["fork"] + len(d["tail"]) + 2
                    assert all(0 <= i < len(demo["images"]) for i in clip)
                d.update(split=split, failure=r["failure"], last=(p["replay"] or p["diagnostics"])[-1])
    payload = encode(dict(rows=rows, new=NEW, **demo)).decode().replace("<", r"\u003c")
    page = Path(__file__).with_name("prism.html").read_text(encoding="utf-8")
    (out / "Prism.html").write_text(page.replace("__DATA__", payload), encoding="utf-8", newline="\n")


if __name__ == "__main__":
    render(Path(sys.argv[1]))
