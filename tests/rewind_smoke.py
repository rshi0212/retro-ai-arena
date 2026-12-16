"""Timing can vary. All non-timing evidence must match the archived CPU run."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import shutil
import statistics
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "examples"))
from rewind import write_summary
from rewind_report import render

root = Path("target/rewind")
ref = Path("tests/fixtures/rewind.json")
old = json.loads(ref.read_text())
new = json.loads((root / "Rewind.json").read_text())
assert old["format"] == new["format"] == "rewind/1"
assert len(old["cases"]) == len(new["cases"]) == 7
assert sha256(ref.read_bytes()).hexdigest() == "c547f3ff2a9a1750f31c9230b41474c97f3aee8cc99df06ce823947699d921d5"
for recorded, current in zip(old["cases"], new["cases"]):
    for engine, row in current["engines"].items():
        assert len(row["us"]) == 3 and min(row["us"]) > 0
        assert row["median_us"] == statistics.median(row["us"])
        for name in ("us", "median_us"):
            row[name] = recorded["engines"][engine][name]
    assert current == recorded
with (root / "Rewind.csv").open(encoding="utf-8-sig") as f:
    assert len(list(csv.DictReader(f))) == 21
out = Path("target/recorded-rewind")
out.mkdir()
write_summary(old, out)
shutil.copyfile(root / "Weave.json", out / "Weave.json")
assert sha256((out / "Weave.json").read_bytes()).hexdigest() == "4da94a4682fe0b29be2ef31f8ca7f4b85a6d7cde84b0e46f0ca06aa4d7a50d52"
render(out)
print("Rewind: archived and current non-clock evidence matches, 63 measured runs")
