"""Render the Stride measurements as a self-contained offline explorer."""
from hashlib import sha256
import json
from pathlib import Path
import sys


def render(folder):
    data = json.loads((folder / "Stride.json").read_text(encoding="utf-8"))
    assert data["format"] == "stride-study/1"
    assert len(data["train"]) == 32 and len(data["cases"]) == 224
    assert sha256((folder / "Stride-model.json").read_bytes()).hexdigest() == data["model_sha256"]
    page = Path(__file__).with_name("stride.html").read_text(encoding="utf-8")
    payload = json.dumps(data, separators=(",", ":")).replace("<", r"\u003c")
    (folder / "Stride.html").write_text(page.replace("__STUDY__", payload),
                                        encoding="utf-8", newline="\n")


if __name__ == "__main__":
    render(Path(sys.argv[1]))
