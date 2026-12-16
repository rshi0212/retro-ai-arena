"""Controls for ambiguous sprites, reversal and frozen action plans."""
import json
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/"examples"))
from tracker import measure


def scene(*positions):
    buffer = bytearray(b"A"*61440)
    for x in positions:
        for y in range(8):
            start = (110+y)*256+x
            buffer[start:start+8] = b"BBCCCDDD"
    return buffer.decode()


def synthetic():
    def run(kind):
        def render(seq):
            keys = [(key, span) for key, span in seq if key]
            x = 120
            for key, span in keys:
                distance = 16*(1+int(span >= 16)) if kind == "grid" else span*2
                x += (-1 if key == 64 else 1)*distance
            if kind == "stuck" and len(keys) == 2:
                x += 10
            if kind == "duplicate" and keys:
                return scene(x, x+32)
            if kind == "flash" and keys:
                return "C"*61440
            if kind == "static":
                return scene(120)
            return scene(x)
        return measure("horizontal", render)
    for kind in ("linear", "grid"):
        result = run(kind)
        assert result["reason"] == "verified" and result["kind"] == kind
        assert all(t["hit"] for t in result["shots"] if t["policy"] == "scaled")
    assert run("duplicate")["reason"] == "translation"
    assert run("static")["reason"] == run("flash")["reason"] == "region"
    assert run("stuck")["reason"] == "reverse"


def audit(out):
    data = json.loads((out/"Tracker.json").read_bytes())
    source = (out/"Tracker.html").read_text()
    view = json.loads(re.search(r'id="tracker" type="application/json">([^<]+)</script>', source)[1])
    images = view.pop("images")
    assert len(view.pop("colors")) == 64 and view == data
    assert all(len(img) == 61440 for img in images)
    assert len({g["sha256"] for g in data["games"]}) == 21
    totals = [0, 0, 0]
    for g in data["games"]:
        trials = {(t["start"], str(t["seq"])) for t in g["trials"]}
        assert len(trials) == len(g["trials"])
        for a in g["attempts"]:
            if a["reason"] != "verified":
                assert "shots" not in a
                continue
            assert len(a["shots"]) == 12 and all(abs(x) <= 2 for x in a["returns"])
            assert len({s["target"] for s in a["shots"]}) == 6
            for fixed, scaled in zip(a["shots"][::2], a["shots"][1::2]):
                assert fixed["reference"] == scaled["reference"]
                assert fixed["target"] == scaled["target"] and fixed["key"] == scaled["key"]
                assert fixed["hold"] == 6 and fixed["taps"] == 1
                totals[2] += 1
                for i, shot in enumerate((fixed, scaled)):
                    seq = shot["seq"]
                    assert seq[0] == [0, 3] and sum(d for _, d in seq) == 30
                    assert (a["start"], str(seq)) in trials
                    assert sum(d for k, d in seq if k == shot["key"]) == shot["hold"]
                    assert sum(k != 0 for k, _ in seq) == shot["taps"]
                    delta = shot["displacement"]
                    assert shot["hit"] == (delta is not None and abs(delta-shot["target"]) <= 2)
                    totals[i] += int(shot["hit"])
    assert totals[1] > totals[0] and totals[2] > 0
    print("Tracker fixed / scaled / total", *totals)


if __name__ == "__main__":
    synthetic()
    audit(Path(sys.argv[1]))
