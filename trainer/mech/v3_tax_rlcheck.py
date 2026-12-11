"""Step 3 taxes: why shctrain/rl.py's taxed() rebuild can differ from the game. Replays econ8 games
and compares, per game, the total tax gold of (a) the game (sum of tax days, snapshot economy),
(b) rl.taxed's way (per setting: round(sum people * rate / 4) over its counts, one sum per
setting, bribes paid whatever the gold) and (c) the exact rule of v3_tax_replay.predict.
    python3 -m mech.v3_tax_rlcheck PID N"""
import sys
from mech.lab import Lab
from shctrain.genome import command
from mech.v3_tax_replay import games, predict

TAX_R10 = [-10, -8, -6, 0, 6, 8, 10, 12, 14, 16, 18, 20]


def rlway(run, end=24000):
    S = {s["tick"]: s for s in run.snaps}
    stretches, cur, started = {}, None, False
    for q in range(200, end + 1, 200):
        L = S[q - 1]["state"]["tax"]
        started = started or L != 0
        L = L if started else 3
        p = S[q]["state"]["people"]
        stretches.setdefault(len(stretches) if cur != L else len(stretches) - 1, [L, 0.0])
        if cur != L:
            cur = L
        stretches[max(stretches)][1] += p * TAX_R10[L] / 40.0
    return sum(int(round(g)) for _, g in stretches.values())


def main():
    pid, n = int(sys.argv[1]), int(sys.argv[2])
    lab = Lab(pid)
    for g in games(n):
        steps = [(t, command(s)) for t, s in g["genome"]["timed"]]
        snaps = sorted(set([q for q in range(200, 24001, 200)] + [q - 1 for q in range(200, 24001, 200)]))
        econ = [(m + 1, "snapshot economy") for m in range(800, 24001, 800)]
        run = lab.game(steps + econ + [(t, "snapshot") for t in snaps], until=24001, seed=int(g["seed"]))
        game = sum(s["economy"]["now"]["tax_last"] for s in run.snaps if "economy" in s)
        exact = sum(predict(run).values())
        rec = sum(r[2] for r in g["taxed"])
        print(g["id"], "game", game, "exact", exact, "rl_way(replay people)", rlway(run), "rl taxed in record", rec, flush=True)


if __name__ == "__main__":
    main()
