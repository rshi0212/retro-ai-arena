"""Inspect the actual study, including ambiguity, replay and transfer controls."""
import csv
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

root = Path("target/tempo")
sets = json.loads((root / "Tempo.json").read_text())["sets"]
with (root / "Tempo.csv").open(encoding="utf-8-sig") as f:
    assert len(list(csv.DictReader(f))) == len(sets) == 28
assert len([s for s in sets if s["model"]]) == 12
for s in sets:
    assert s["stop"] == "no-evidence"
    assert len(s["route"]) == s["result"]["finish"] == 18
    assert len(s["beats"]) == 3 and s["result"]["png"].startswith("iVBOR")
    n = 0
    route = []
    for b in s["beats"]:
        assert b["hold"] in (2, 3, 4) and b["gap"] in (1, 2, 3)
        assert b["traces"][b["hold"] - 1] == list(range(1, b["hold"] + b["gap"] + 1)) + [0] * (4 - b["gap"])
        assert b["menu"] == sorted(set((1, 2, 4, 8, 16, 32, 64, 128)) - {b["key"]}, reverse=s["reverse"])
        order = b["menu"].copy()
        order.insert(0, order.pop(b["choice"]))
        assert order[:len(b["attempts"])] == b["attempts"] and b["attempts"][-1] == b["tap"]
        if s["label"] in ("Rust", "Second"):
            assert b["choice"] == int(s["second"])
        n += 14 + len(b["attempts"])
        route += [b["key"]] * b["hold"] + [0] * b["gap"] + [b["tap"]]
        assert n == b["probe"] and b["frame"] == len(route)
    assert n + 9 == s["trials"] and route == s["route"]
    if s["screen"]:
        assert s["screened_at"] == (1 if s["profile"] == "Tempo 47" else None)
        assert s["trials"] == (63 if s["profile"] == "Tempo 47" else 54)
    if s["label"] == "Transfer":
        assert s["trials"] == (64 if s["profile"] == "Tempo 47" else 54)

host = "target/rae/target/release/rae-host"
studio = "target/debug/arena-studio"
with TemporaryDirectory() as folder:
    cart = Path(folder) / "unregistered.nes"
    prior = Path(folder) / "pairs.json"
    command = [studio, host, "--timing-rom", cart]
    subprocess.run([host, "--make-rom", "tempo", "38", cart], check=True)
    unknown = json.loads(subprocess.check_output(command))
    assert unknown["profile"] is None and unknown["result"]["finish"] is None
    assert len(unknown["route"]) == 18 and unknown["result"]["replays"] == 2
    cart = Path(folder) / "registered.nes"
    command = [studio, host, "--timing-rom", cart]
    subprocess.run([host, "--make-rom", "tempo", "37", cart], check=True)
    short = json.loads(subprocess.check_output(command + ["--rounds", "1", "--save-prior", prior]))
    assert short["result"]["finish"] is None and short["stop"] == "limit"
    assert json.loads(prior.read_text()) == short["pairs"]
    for flags in [["--rounds", "0"], ["--rounds", "6"], ["--vision"], ["--balanced"], ["--screen-prior"],
                  ["--save-prior", prior], ["--prior", prior, "--second"],
                  ["--local", "one", "--node", "1234", "two"]]:
        assert subprocess.run(command + flags, capture_output=True).returncode != 0
    for malformed in ("[[0,2]]", "[[4,8],[4,16]]", "[[2,2]]", "[[1,255]]", " " * 1025 + "[]"):
        prior.write_text(malformed)
        assert subprocess.run(command + ["--prior", prior], capture_output=True).returncode != 0
print("Tempo: 28 studies, two controls, unknown ROM, limited rounds and invalid priors passed")
