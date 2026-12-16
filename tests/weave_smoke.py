"""Bounded exploration, missed goals, invalid hints and write protection."""
import csv
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

studio = "target/debug/arena-studio"
host = "target/rae/target/release/rae-host"
folder = Path("target/weave")
sets = json.loads((folder / "Weave.json").read_text())["sets"]
with (folder / "Weave.csv").open(encoding="utf-8-sig") as f:
    table = list(csv.DictReader(f))
assert len(table) == len(sets) == 7
for row, s in zip(table, sets):
    assert row["profile"] == s["profile"] and int(row["trials"]) == s["trials"]
    assert row["sha256"] == s["sha256"] and int(row["states"]) == len(s["nodes"])
assert [s["first"] for s in sets] == [113, None, 127, 47, 102, 102, 105]
assert [s["finish"] for s in sets] == [9, None, 9, 9, 10, 10, 10]

with TemporaryDirectory() as tmp:
    file = Path(tmp) / "other.nes"
    subprocess.run([host, "--make-rom", "weave", "38", file], check=True)
    cmd = [studio, host, "--weave-rom", file]
    unknown = json.loads(subprocess.check_output(cmd))
    assert unknown["profile"] is None and len(unknown["sinks"]) == 1
    assert unknown["reviews"][0]["finish"] is None
    short = json.loads(subprocess.check_output(cmd + ["--probes", "37"]))
    assert short["stop"] == "budget" and short["trials"] == 37
    assert short["sinks"] == short["reviews"] == short["phrases"] == []
    assert all(n["rollback"] is None for n in short["nodes"])
    for mode in ["session", "snapshot"]:
        warm = json.loads(subprocess.check_output(cmd + ["--engine", mode]))
        receipt = warm.pop("execution")
        assert receipt["probe_processes"] == 1 and warm == unknown
        bounded = json.loads(subprocess.check_output(cmd + ["--probes", "37", "--engine", mode]))
        bounded.pop("execution")
        assert bounded == short
    hint = Path(tmp) / "hint"
    hint.write_text("[[1,2]]")
    for flags in [["--probes", "36"], ["--probes", "1123"], ["--probes", "40", "--probes", "45"],
                  ["--singles", "--prior", hint], ["--save-prior", hint], ["--vision"],
                  ["--engine", "unknown"], ["--engine", "cold", "--engine", "session"]]:
        assert subprocess.run(cmd + flags, capture_output=True).returncode != 0
    assert hint.read_text() == "[[1,2]]"
    for bad in ["[[48]]", "[[192]]", "[[3],[3]]", "[[0]]", "[[1],[0]]", " " * 1025 + "[]"]:
        hint.write_text(bad)
        assert subprocess.run(cmd + ["--prior", hint], capture_output=True).returncode != 0
    trap = Path(tmp) / "trap.nes"
    subprocess.run([host, "--make-rom", "weave", "202", trap], check=True)
    output = Path(tmp) / "no-save.json"
    result = subprocess.run([studio, host, "--weave-rom", trap, "--save-prior", output],
                            capture_output=True)
    assert result.returncode != 0 and not output.exists()
    assert b"no unambiguous phrases" in result.stderr
print("Weave: seven studies, budget, unknown ROM, invalid priors and ambiguous export passed")
