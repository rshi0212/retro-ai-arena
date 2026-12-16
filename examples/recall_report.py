"""Build an offline Recall viewer from measured counts and independent PNGs."""
from hashlib import sha256
import json
from pathlib import Path
import sys


def render(folder):
    data = json.loads((folder / "Recall.json").read_text(encoding="utf-8"))
    graph = (folder / "Weave.json").read_bytes()
    assert sha256(graph).hexdigest() == "4da94a4682fe0b29be2ef31f8ca7f4b85a6d7cde84b0e46f0ca06aa4d7a50d52"
    assert data["format"] == "recall-study/1" and len(data["cases"]) == 7
    for r, g in zip(data["cases"], json.loads(graph)["sets"], strict=True):
        assert all(r[k] == g[k] for k in ("profile", "label", "first", "finish", "sha256", "sinks"))
        assert r["phases"][-1]["trials"] == g["trials"]
        for record, review in zip(r["routes"], g["reviews"], strict=True):
            assert all(record[k] == review[k] for k in ("node", "route", "finish"))
            record["images"] = review["images"]
    template = Path(__file__).with_name("recall.html").read_text(encoding="utf-8")
    payload = json.dumps(data, separators=(",", ":")).replace("<", r"\u003c")
    html = template.replace("__STUDY__", payload)
    (folder / "Recall.html").write_text(html, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    render(Path(sys.argv[1]))
