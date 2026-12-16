"""Rebuild the timing dashboard and per-run CSV using only the standard library."""
import csv
import json
from pathlib import Path
import sys


def write(root):
    data = json.loads((root / "Tempo.json").read_text())
    assert data["format"] == "tempo/1" and len(data["sets"]) == 28
    template = Path(__file__).with_name("tempo.html").read_text()
    payload = json.dumps(data, ensure_ascii=False, separators=(",", ":"), allow_nan=False)
    page = template.replace("__TEMPO__", payload.replace("<", "\\u003c"))
    (root / "Tempo.html").write_text(page, encoding="utf-8")
    with (root / "Tempo.csv").open("w", newline="", encoding="utf-8-sig") as f:
        rows = csv.writer(f)
        rows.writerow(["profile", "method", "reverse", "trials", "probe_replays",
                       "final_replays", "frames", "first_hits", "tap_attempts",
                       "prior_uses", "model_calls", "inference_us", "route"])
        for s in data["sets"]:
            beats = s["beats"]
            calls = s.get("cpu", {}).get("calls", [])
            rows.writerow([s["profile"], s["label"], s["reverse"], s["trials"], s["replays"],
                           s["result"]["replays"], s["result"]["finish"],
                           sum(len(b["attempts"]) == 1 for b in beats),
                           sum(len(b["attempts"]) for b in beats),
                           sum(b["source"] == "prior" for b in beats), len(calls),
                           sum(c["us"] for c in calls), " ".join(map(str, s["route"]))])


if __name__ == "__main__":
    write(Path(sys.argv[1]))
