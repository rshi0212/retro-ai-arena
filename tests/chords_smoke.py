"""Compare the runner against public evidence and corrupt or unregistered inputs."""
import csv
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import subprocess

HOST = "target/rae/target/release/rae-host"
STUDIO = "target/debug/arena-studio"
folder = Path("target/duet")
live = json.loads((folder / "Duet.json").read_bytes())
saved = json.loads(Path("tests/fixtures/duet.json").read_bytes())
assert live == saved
assert len(list(csv.reader((folder / "Duet.csv").open(encoding="utf-8-sig")))) == 10
items = live["sets"]
assert len(items) == 9
for s in items:
    assert s["replays"] == s["trials"] == len(s["nodes"]) * len(s["masks"])
    assert s["masks"][:9] == [0, 1, 2, 4, 8, 16, 32, 64, 128]
    assert len(set(s["masks"])) == len(s["masks"])
    if s["label"] != "singles":
        legal = {k for k in range(256) if bin(k).count("1") == 2 and k not in (48, 192)}
        assert set(s["masks"][9:]) == legal
    for e in s["effects"]:
        assert sum(e["parts"]) == e["mask"]
        assert e["probe"] == e["from"] * len(s["masks"]) + s["masks"].index(e["mask"]) + 1
        for change in e["changes"]:
            values = change["values"]
            assert len(values) == s["horizon"] + 1
            onset = len(values)
            for idle, a, b, both in reversed(values):
                if not idle == a == b or idle == both:
                    break
                onset -= 1
            assert onset == change["lag"] <= len(values) - 2
    if s["result"]["finish"]:
        assert s["result"]["finish"] == len(s["result"]["route"]) == len(s["result"]["film"]) == 12
        assert s["result"]["measured"] > 12

source, singles, short, familiar, warm, changed, negative, ambiguous, trap = items
assert not singles["effects"] and not short["effects"]
assert not singles["result"]["finish"] and not short["result"]["finish"]
assert [e["changes"][0]["lag"] for e in source["effects"]] == [3, 4, 2]
assert [e["changes"][0]["lag"] for e in warm["effects"]] == [2, 3, 4]
assert source["pairs"] == warm["prior"] == negative["prior"]
assert source["pairs"] == familiar["pairs"] and not set(source["pairs"]) & set(changed["pairs"])
assert warm["result"]["probe"] < familiar["result"]["probe"]
assert negative["result"]["probe"] > changed["result"]["probe"]
for a, b in [(familiar, warm), (changed, negative)]:
    assert a["result"]["route"] == b["result"]["route"] and a["trials"] == b["trials"]
assert len(ambiguous["sinks"]) == 2 and ambiguous["guess"] is None
assert ambiguous["result"]["finish"] and trap["guess"] and not trap["result"]["finish"]


def run(cart, *flags, fail=False):
    p = subprocess.run([STUDIO, HOST, "--chords-rom", cart, *flags],
                       text=True, capture_output=True, timeout=150)
    assert (p.returncode != 0) == fail, p.stderr[:300]
    if fail:
        assert not p.stdout
    else:
        return json.loads(p.stdout)


with TemporaryDirectory() as directory:
    root = Path(directory)
    rom = root / "local.nes"
    subprocess.run([HOST, "--make-rom", "duet", "37", rom], check=True)
    hint = root / "prior.json"
    for invalid in ("[192]", "[48]", "[7]", "[0]", "[3,3]", "[6,5]", '{"keys":[3]}', " " * 1025):
        hint.write_text(invalid)
        run(rom, "--prior", hint, fail=True)
    for flag in [("--rounds", "0"), ("--boot", "17"), ("--horizon", "9"),
                 ("--horizon", "1", "--horizon", "4"), ("--save-prior", hint),
                 ("--singles", "--prior", hint), ("--export", rom)]:
        run(rom, *flag, fail=True)
    partial = run(rom, "--rounds", "1")
    assert partial["sinks"] is None and partial["guess"] is None
    data = bytearray(rom.read_bytes())
    data[16+0x2fff] ^= 1
    rom.write_bytes(data)
    unknown = run(rom)
    assert unknown["profile"] is None and unknown["guess"] == source["guess"]
    assert unknown["result"]["finish"] is None and unknown["result"]["route"] is None
    assert unknown["effects"] == source["effects"]
    print("Chords passed: four-arm traces, disjoint transfer, abstention, false positive and SHA isolation")
