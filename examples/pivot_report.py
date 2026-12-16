"""Build an offline controller for actual substitutions and per-variant results."""
from hashlib import sha256
import json
from pathlib import Path
import sys

from pivot import STYLES, MODES, encode


def render(out):
    study = json.loads((out / "Pivot.json").read_bytes())
    demo = json.loads((out / "Pivot-demo.json").read_bytes())
    assert study["format"] == "pivot-study/1" and study["styles"] == STYLES
    assert study["modes"] == MODES and len(study["cases"]) == 224
    for k, name in [("template_sha256", "Beacon-goal.json"), ("model_sha256", "Context-model.json")]:
        assert sha256((out / name).read_bytes()).hexdigest() == study[k]
    assert all(s.startswith("iVBOR") for s in demo["images"])
    rows, examples = {}, {}
    for style in STYLES:
        rows[style] = []
        for row in study["cases"]:
            run = row[style]
            p = run["pivot"]
            if row["id"] == 1 and p["tests"]:
                clips = demo["clips"][style]
                assert len(clips) == len(p["tests"])
                assert all(len(c) == 8 and all(0 <= v < len(demo["images"]) for v in c) for c in clips)
                examples[style] = dict(tests=p["tests"], nodes=p["nodes"])
            def choice(key):
                return 0 if p[key] is None else p["nodes"].index(p[key]) + 1
            rows[style].append(dict(id=row["id"], trials=run["trials"], extra=len(p["tests"]),
                                    results=run["results"], reason=p["reason"], fork=p["fork"],
                                    choices=[1, choice("counts"), choice("proposal"), choice("selected")]
                                    if len(p["nodes"]) == 2 else [1]*4,
                                    profiles=p["profiles"], hits=run["hits"]))
    assert examples.keys() == demo["clips"].keys()
    payload = encode(dict(rows=rows, examples=examples, **demo)).decode().replace("<", r"\u003c")
    page = Path(__file__).with_name("pivot.html").read_text(encoding="utf-8")
    (out / "Pivot.html").write_text(page.replace("__DATA__", payload), encoding="utf-8", newline="\n")


if __name__ == "__main__":
    render(Path(sys.argv[1]))
