"""Render the offline Beacon report from the matrix, learned template and live PNGs."""
from hashlib import sha256
import json
from pathlib import Path
import sys


def boxes(points):
    """Bounding boxes for connected groups of learned pixels, not fixed HUD coordinates."""
    left = {(i % 256, i // 256) for i, _ in points}
    result = []
    while left:
        component = [left.pop()]
        for x, y in component:
            for p in ((x-1, y), (x+1, y), (x, y-1), (x, y+1)):
                if p in left:
                    left.remove(p)
                    component.append(p)
        xs, ys = zip(*component)
        result.append([min(xs), min(ys), max(xs)-min(xs)+1, max(ys)-min(ys)+1])
    return sorted(result)


def render(folder):
    data = json.loads((folder / "Beacon.json").read_text(encoding="utf-8"))
    goal = (folder / "Beacon-goal.json").read_bytes()
    assert data["format"] == "beacon-study/1" and sha256(goal).hexdigest() == data["template_sha256"]
    demo = json.loads((folder / "Beacon-demo.json").read_text(encoding="utf-8"))
    sample = next(r for r in data["cases"] if r["id"] == demo["id"])
    assert [r[3] for r in sample["visual"]["checks"]] == [False, True]
    for name, check in zip(("trap", "goal"), sample["visual"]["checks"], strict=True):
        assert len(demo[name]["route"]) == check[0] and demo[name]["image"].startswith("iVBOR")
    data.update(demo=demo, regions=boxes(json.loads(goal)[2]))
    page = Path(__file__).with_name("beacon.html").read_text(encoding="utf-8")
    payload = json.dumps(data, separators=(",", ":")).replace("<", r"\u003c")
    (folder / "Beacon.html").write_text(page.replace("__DATA__", payload),
                                        encoding="utf-8", newline="\n")


if __name__ == "__main__":
    render(Path(sys.argv[1]))
