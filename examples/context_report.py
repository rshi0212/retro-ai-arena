"""Build a self-contained viewer from the compared searches and live replays."""
from hashlib import sha256
import json
from pathlib import Path
import sys

from context import STYLES


def render(out):
    data = json.loads((out / "Context.json").read_bytes())
    assert data["format"] == "context-study/1"
    for field, name in [("template", "Beacon-goal"), ("model", "Context-model")]:
        assert data[field+"_sha256"] == sha256((out / (name+".json")).read_bytes()).hexdigest()
    demo = json.loads((out / "Context-demo.json").read_bytes())
    assert list(demo) == STYLES
    for v in demo.values():
        assert len(v["frames"]) == len(v["route"]) + 2 and all(x.startswith("iVBOR") for x in v["frames"])
    assert demo["clean"]["frames"] == demo["twin"]["frames"]
    rows = []
    for case in data["cases"]:
        def brief(arm):
            return [arm["status"], arm["trials"], arm["logical"]]
        rows.append([case["id"], *[[brief(run) for run in case[key]] for key in STYLES]])
    payload = json.dumps(dict(rows=rows, styles=STYLES, demo=demo),
                         separators=(",", ":")).replace("<", r"\u003c")
    page = Path(__file__).with_name("context.html").read_text(encoding="utf-8")
    (out / "Context.html").write_text(page.replace("__DATA__", payload), encoding="utf-8", newline="\n")


if __name__ == "__main__":
    render(Path(sys.argv[1]))
