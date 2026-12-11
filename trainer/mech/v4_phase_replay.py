"""v4_phase_replay: replay recorded econ8 games (their timed plans) and record the processing workers live.

    python3 -m mech.v4_phase_replay PID FROM_END COUNT T_SLOW UNTIL SECONDS [SPEED]
Games are taken from the tail of $SHC_DATA/runs/train/econ8/games.jsonl (FROM_END = 1 is the last game).
Each recording is saved as SCR/v4_e8_<id>.pkl.gz.
"""
import json
import os
import sys
from shctrain import genome as G
from mech.v4_phase_rec import record, SCR

GAMES = os.path.join(SCR, "e8tail.jsonl")


def games():
    return [json.loads(l) for l in open(GAMES) if l.strip().startswith("{")]


def steps_of(g):
    out = [(1, "tax 3")]
    for t, s in g["genome"]["timed"]:
        if s[0] == "wait":
            continue
        out.append((max(2, int(t)), G.command(s)))
    return out


if __name__ == "__main__":
    pid, frm, cnt, t_slow, until, secs = map(int, sys.argv[1:7])
    speed = int(sys.argv[7]) if len(sys.argv) > 7 else 90
    L = games()
    for g in L[len(L) - frm - cnt + 1:len(L) - frm + 1][::-1]:
        rec = record(pid, steps_of(g), t_slow, until, speed=speed, seconds=secs, seed=g["seed"], name=f"e8_{g['id']}", cap=5)
        c = rec["meta"]["clock"]
        kinds = {}
        for b, (k, *_r) in rec["meta"]["blds"].items():
            kinds[k] = kinds.get(k, 0) + 1
        print(g["id"], "seed", g["seed"], "ticks", c[0][1], "->", c[-1][1], "polls", len(c),
              "max gap", max(b[1] - a[1] for a, b in zip(c, c[1:])), "workers", len(rec["unit"]),
              "proc", {k: kinds[k] for k in kinds if k in (34, 17, 18, 12, 14, 13, 15, 16)}, flush=True)
