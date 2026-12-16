"""Publish a self-contained replay from measured Weave and rotated Tempo runs."""
import json
from pathlib import Path
import sys


def controls(rotation):
    # One set of controls per cartridge, order and segment. All approaches
    # share the same 51 calibration/termination probes per complete game.
    baseline = [s for s in rotation if s["name"] == rotation[0]["name"]]
    assert len({(s["profile"], s["reverse"]) for s in baseline}) == 6
    table = []
    for choice, title in enumerate(("固定第一项", "固定第二项")):
        trials, hits = 51 * len(baseline), 0
        for row in baseline:
            for b in row["beats"]:
                order = b["menu"].copy()
                order.insert(0, order.pop(choice))
                trials += order.index(b["tap"]) + 1
                hits += order[0] == b["tap"]
        table.append({"label": title, "trials": trials, "hits": hits})
    return table


def main(folder):
    study = json.loads((folder / "Weave.json").read_text())
    votes = json.loads((folder / "votes.json").read_text())
    assert len(votes) == 12 and len(study["sets"]) == 7
    for v in votes:
        del v["sha256"]  # Model weights are identified in votes.json.
        assert v["trials"] == 51 + sum(len(b["attempts"]) for b in v["beats"])
    study.update(rotation=votes, controls=controls(votes))
    template = Path(__file__).with_name("weave.html").read_text(encoding="utf-8")
    data = json.dumps(study, ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    assert template.count("__DATA__") == 1
    (folder / "Weave.html").write_text(template.replace("__DATA__", data), encoding="utf-8")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
