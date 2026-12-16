"""Build a standalone, no-network dashboard from a matched Rewind run."""
import json
from pathlib import Path
import sys
from rewind import ordered_trials


def render(folder):
    report = json.loads((folder / "Rewind.json").read_text(encoding="utf-8"))
    source = json.loads((folder / "Weave.json").read_text(encoding="utf-8"))
    assert len(source["sets"]) == len(report["cases"]) == 7
    for row, s in zip(report["cases"], source["sets"]):
        assert all(row[k] == s[k] for k in ("profile", "sha256", "label", "trials", "frames",
                                            "first", "finish", "sinks"))
        assert row["states"] == len(s["nodes"])
        q = ordered_trials(s)
        cost = row["engines"]["snapshot"]["cost"]
        assert sum(t[3] for t in q) == cost["reused"]
        assert sum(t[3] > 0 for t in q) == cost["prefix_hits"]
        row["probes"] = q
        row["paths"] = [n["route"] for n in s["nodes"]]
        row["reviews"] = [{"node": r["node"], "win": bool(r["finish"]), "image": r["images"][-1]}
                          for r in s["reviews"]]
    page = Path(__file__).with_name("rewind.html").read_text(encoding="utf-8")
    assert page.count("__REPORT__") == 1
    text = json.dumps(report, separators=(",", ":")).replace("<", "\\u003c")
    with (folder / "Rewind.html").open("w", encoding="utf-8", newline="\n") as f:
        f.write(page.replace("__REPORT__", text))


if __name__ == "__main__":
    render(Path(sys.argv[1]))
