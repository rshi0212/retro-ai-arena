"""Real process interruption, cross-engine recovery and negative tests."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "examples"))
from recall import comparable
from weave import invoke


def reject(cmd, *args, needle):
    p = subprocess.run([*cmd, *args], stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                       text=True, timeout=30)
    assert p.returncode and not p.stdout and needle in p.stderr, (args, p.stderr[-500:])


def exercise(root, studio, host):
    a, b = root / "a.nes", root / "b.nes"
    for path, seed in [(a, 37), (b, 202)]:
        subprocess.run([host, "--make-rom", "weave", str(seed), path], check=True)
    cmd = [studio, host, "--weave-rom", a]
    cache = root / "memory"
    store = cache / "recall-v1"
    start = [*cmd, "--memory", cache]
    plain = invoke(cmd, "--engine", "snapshot")
    # Interrupt a slower, ordinary cold run, after an actual linked checkpoint.
    with subprocess.Popen(start, stdout=subprocess.DEVNULL) as p:
        end = time.monotonic() + 30
        while not (store / "0000.rae").exists() and p.poll() is None and time.monotonic() < end:
            time.sleep(.002)
        p.kill()
        assert p.wait(timeout=5) != 0
    count = len(list(store.glob("*.rae"))) * 32
    assert 32 <= count < plain["trials"]
    (store / "unused.part").write_bytes(b"incomplete temporary write")
    restored = invoke(start, "--engine", "snapshot")
    assert restored["memory"]["restored"] == count
    assert restored["memory"]["fresh"] == plain["trials"] - count
    assert comparable(plain) == comparable(restored)
    assert restored["execution"]["probe_sha256"] == plain["execution"]["probe_sha256"]
    print("Interrupted a real Studio process, resumed", count, "probes; graph and PNGs identical")

    def inventory():
        return {p.name: sha256(p.read_bytes()).hexdigest() for p in store.iterdir()}

    original = inventory()
    prior = root / "prior.json"
    prior.write_text(json.dumps(plain["phrases"]))
    mismatch = "different experiment or host"
    reject([studio, host, "--weave-rom", b], "--memory", cache, needle=mismatch)
    reject([studio, studio, "--weave-rom", a], "--memory", cache, needle=mismatch)
    reject(start, "--prior", prior, needle=mismatch)
    reject(start, "--singles", needle=mismatch)
    reject(start, "--probes", "64", needle="below saved progress")
    reject(start, "--memory", cache, needle="--weave-rom")
    reject(cmd, "--verify-memory", needle="--weave-rom")
    reject(start, "--verify-memory", "--verify-memory", needle="--weave-rom")
    assert original == inventory()
    last = sorted(store.glob("*.rae"))[-1]
    real = last.read_bytes()
    last.write_bytes(real[:-1])
    reject(start, needle="checksum mismatch")
    last.write_bytes(real + bytes(68000))
    reject(start, needle="invalid memory batch")
    # Exercise independent checks, even for a validly checksummed last batch.
    for offset, needle in [(69 + 1, "route mismatch"), (69 + 1 + real[69], "RAM mismatch")]:
        body = bytearray(real[:-32])
        body[offset] = 1 if body[offset] != 1 else 2
        last.write_bytes(body + sha256(body).digest())
        reject(start, "--verify-memory", "--engine", "snapshot", needle=needle)
    last.write_bytes(real)
    assert original == inventory()
    trap = [studio, host, "--weave-rom", b, "--engine", "snapshot", "--memory", root / "trap"]
    assert len(invoke(trap)["sinks"]) == 2
    refused = root / "refused.json"
    reject(trap, "--save-prior", refused, needle="no unambiguous phrases")
    assert not refused.exists()
    print("Recall checks passed: mismatches, budget, flags, damage, route, RAM, trap")


with TemporaryDirectory() as temp:
    exercise(Path(temp), *sys.argv[1:])
