"""Replay the visual selection rules and export a portable two-game comparison."""
import csv
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

from axis import sources
from drift import pack
from homebrew import HERE, compatibility, download
from maze import encode, picture
from pace import ABC, BENDS, STEP, HORIZON, gauge, observe

FRESH = [195, 199, 207, 211, 215, 219, 227, 231, 235, 239, 247, 251, 255, 259, 263, 267,
         271, 275, 283, 291, 295, 299, 303, 311, 315, 319, 323, 327, 331, 343, 347, 351]
OLD_COLUMNS = {52, 54, 55, 56, 61, 63, 64, 66, 68, 74, 75, 81, 82, 84, 91, 97, 102, 104,
               109, 111, 115, 116, 117, 122, 129, 133, 135, 140, 147, 148, 150, 151, 152,
               155, 157, 161, 167, 168, 174, 175}
REGRESSION = [143, 183]
# One byte per gameplay frame, including the trailing observations in Pace.json.
PACE_INPUTS = {
    143: "0b665c798cd4898e17e73d2090a234091f982ef03338de6fa368edbd6a165bb0",
    183: "209fca25a6222ada4ff5f9cfddfec340f4e53b916cd0300cba391cbb8050bdff",
}
GAMES = {"race": (REGRESSION + FRESH, ["Pace", "Last", "Vigil"]),
         "galaxy": (range(-16, 16), ["Idle", "Last", "Vigil", "Nudge"])}
DIVES = [(0, 16), (12, 36), (24, 48)]
THRUST = [(0, 0), (16, 8), (32, 8), (16, 16), (32, 16), (16, 24), (32, 24)]
GALAXY = "b535718611012e19ce6199a85d716fae2d783072f4dfc0f481d288391ecbd8ba"


def prepare(cache, folder):
    for path in (cache, folder):
        path.mkdir(parents=True, exist_ok=True)
    for game in GAMES:
        rom = download(sources()[game], cache)
        if game == "galaxy":
            rom, _ = compatibility(rom)
            assert rom and sha256(rom).hexdigest() == GALAXY
        (folder/(game+".nes")).write_bytes(rom)


def route(race, boost, pick):
    if not race:
        key, hold = THRUST[pick]
        return [key]*hold + [0]*(STEP-hold)
    lo, hi = (BENDS + DIVES)[pick]
    change = 80 if pick < len(BENDS) else 96
    return [(change if lo <= i < hi else 144) + 2*boost for i in range(STEP)]


def signal(race, evidence, hp):
    mask, crop = evidence
    last = -1
    for y, bits in mask:
        assert y > last and 0 < bits < (256 if race else 65536)
        assert (24 <= y < 210 if race else 0 <= y < 240)
        last = y
    if race:
        return bool(mask), hp(crop)
    assert not crop
    return bool(mask), 1 if mask else None


def check_trial(probe, race, policy, goal, hp):
    expected, spent, crops, stop, final = probe
    checks = [48, 60, 72] if policy in ("Vigil", "Nudge") else [72]
    assert crops and (spent != HORIZON or len(crops) >= len(checks))
    challenge = policy == "Nudge" and spent == HORIZON and bool(crops[2][0])
    assert (len(crops) == 4) == challenge
    if challenge:
        response = crops[3]
        crops = crops[:3]
    assert 1 <= len(crops) <= len(checks) and spent == checks[len(crops)-1]
    estimate = 1
    for i, evidence in enumerate(crops):
        present, reading = signal(race, evidence, hp)
        if policy == "Pace":
            estimate = reading or 0
        elif not present:
            estimate = 0
        elif reading is not None and reading <= goal:
            estimate = reading
        if not present or (reading is not None and reading < goal):
            assert i == len(crops)-1
        elif i == len(crops)-1:
            assert spent == HORIZON
    if challenge:
        present, _ = signal(False, response, hp)
        y = crops[-1][0][0][0]
        if not present or (response[0][0][0]-y)*(1 if y < 120 else -1) <= 0:
            estimate = 0
    assert expected == estimate
    for state, life in (stop, final):
        if race:
            # Explosion may already have transitioned to the score entry screen.
            assert state in (1, 2, 5, 6, 7, 8) and 0 <= life <= 100
            assert state != 7 or life == 0
        else:
            assert (state, life) in ((1, 1), (2, 0), (64, 0))
    if spent == HORIZON:
        assert stop == final
    return estimate


def judge(r, race):
    changes, t = r["changes"], r["duration"]
    assert 0 < t <= len(r["inputs"])
    assert changes[0] == ([48, [1, 5, 12, 0, 0, 0]] if race else [1, [1, 1, 0, 0, 0, 0]])
    for (a, before), (b, after) in zip(changes, changes[1:]):
        assert a < b <= t and before[0] == 1 and before != after
        if race:
            assert 1 <= after[2] <= before[2] and before[3] <= after[3] <= 3
    when, (state, life, rank, laps, loops, score) = changes[-1]
    if race:
        assert t == when
        if state == 6:
            assert [rank, laps, loops] == [1, 3, 1] and life > 0
        elif state == 7:
            assert not life
        else:
            assert state == 8 and rank > 1 and laps == 3
    elif state == 1:
        assert t == len(r["inputs"]) == 2400 and life == 1
    else:
        assert state in (2, 64) and not life and when == t
    return state, life, rank, score


def verify(r, pictures, hp):
    race, policy = r["game"] == "race", r["policy"]
    legacy = policy == "Pace"
    assert len(pictures) == len(r["decisions"])+1
    marker, missed, life = 210, 0, 5 if race else 1
    limit = 6144 if race else 2400
    assert len(r["inputs"]) == (len(pictures)-1)*STEP <= limit
    inputs, all_probes = [], []
    for i, frame in enumerate(pictures):
        if race:
            y, value = observe(frame, hp)
            if y is not None:
                marker = y
            missed = 0 if y is not None else missed+1
            stop = i*STEP >= 384 and missed >= 2
            if legacy:
                life = value or 0
                active = bool(life and marker > 39)
            else:
                if value and value <= 5:
                    life = value
                active = y is not None and y > 39
            size = len(BENDS) + (0 if legacy else len(DIVES))
        else:
            y = next((y for y in range(240) if ABC[40] in frame[y*256+16:y*256+32]), None)
            if i == 0:
                assert y == 129+2*r["case"]
            stop, active, size = y is None, policy != "Idle", len(THRUST)
        assert (stop or i*STEP == limit) == (i == len(pictures)-1)
        if i == len(pictures)-1:
            break
        boost, goal, pick, probes = r["decisions"][i]
        assert boost == (race and not 135 < marker <= 190) and goal == life
        if active:
            estimates = [check_trial(p, race, policy, goal, hp) for p in probes]
            assert 1 <= len(probes) <= size and all(v < goal for v in estimates[:-1])
            assert len(probes) == size or estimates[-1] >= goal
            assert pick == estimates.index(max(estimates))
        else:
            assert not probes and pick == 0
        inputs.extend(route(race, boost, pick))
        all_probes.extend(probes)
    nudges = sum(len(p[2]) == 4 for p in all_probes)
    cost = sum(p[1] for p in all_probes)
    assert inputs == r["inputs"] and r["cost"] == cost+4*nudges
    if legacy and r["case"] in PACE_INPUTS:
        assert sha256(bytes(inputs)).hexdigest() == PACE_INPUTS[r["case"]]
    state, life, rank, score = judge(r, race)
    return dict(state=state, hp=life, rank=rank, score=score,
                success=int(state == (6 if race else 1)),
                turns=sum(d[2] != 0 for d in r["decisions"]),
                probes=len(all_probes), views=sum(len(p[2]) for p in all_probes),
                short=sum(p[1] < HORIZON for p in all_probes), nudges=nudges,
                audit_extension=len(all_probes)*HORIZON-cost)


def annotate(key, hp):
    mask, crop = json.loads(key)
    return [mask, crop, hp(crop) if crop else int(bool(mask))]


def export(folder, log, out):
    items = {k: sources()[k] for k in GAMES}
    for game, item in items.items():
        item["tested"] = sha256((folder/(game+".nes")).read_bytes()).hexdigest()
        assert item["tested"] == (GALAXY if game == "galaxy" else item["sha256"])
    hp = gauge((folder/"race.nes").read_bytes())
    tiles, images, columns, runs, screens = {}, {}, {}, [], []
    with log.open() as f:
        for game, (cases, policies) in GAMES.items():
            for case in cases:
                for policy in policies:
                    r = json.loads(next(f))
                    assert [r[k] for k in ("game", "case", "policy")] == [game, case, policy]
                    r["group"] = "regression" if game == "race" and case in REGRESSION else "test"
                    frames = r.pop("pictures")
                    r.update(verify(r, frames, hp))
                    if game == "race":
                        x = next(x for x in range(36, 202)
                                 if any(frames[1][y*256+x] == ABC[22] for y in range(1, 48)))
                        assert x == columns.setdefault(case, x)
                    for _, _, _, probes in r["decisions"]:
                        for probe in probes:
                            probe[2] = [images.setdefault(encode(v), len(images)) for v in probe[2]]
                    screens.append([pack(picture(v, tiles)) for v in frames])
                    runs.append(r)
        assert not f.read()
    fresh = {columns[k] for k in FRESH}
    assert len(fresh) == 32 and fresh.isdisjoint(OLD_COLUMNS)
    data = dict(format="vigil/1", sources=items, bends=BENDS, dives=DIVES, thrust=THRUST,
                columns=columns, images=[annotate(k, hp) for k in images], runs=runs)
    out.mkdir(parents=True, exist_ok=True)
    (out/"Vigil.json").write_text(encode(data)+"\n")
    fields = ("game group case policy success state duration hp rank score turns "
              "probes views short nudges cost audit_extension").split()
    with (out/"Vigil.csv").open("w", encoding="utf-8-sig", newline="") as f:
        writer = csv.DictWriter(f, fields, extrasaction="ignore")
        writer.writeheader()
        writer.writerows(runs)
    palette = (HERE.parent/"adapters/rust-emulator/src/display.rs").read_text().split("];")[0]
    colors = re.findall(r"0x([a-f0-9]{6})", palette)
    assert len(colors) == 64
    for r, screen in zip(runs, screens):
        r["pictures"] = screen
    packed = [re.sub(r"(.)\1{4,}", lambda m: "!%02x%s" % (len(m[0])-1, m[1]), tile) for tile in tiles]
    payload = encode(dict(data, colors=colors, tiles=packed)).replace("<", r"\u003c")
    (out/"Vigil.html").write_text((HERE/"vigil.html").read_text().replace("__DATA__", payload))
    print("Vigil verified", len(runs), "runs", sum(map(len, screens)), "screens",
          sum(r["probes"] for r in runs), "probes", sum(r["views"] for r in runs), "readouts")


if __name__ == "__main__":
    {"prepare": prepare, "export": export}[sys.argv[1]](*map(Path, sys.argv[2:]))
