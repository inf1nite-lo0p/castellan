"""Step 3 taxes: replay recorded econ8 games (genome.timed, same seed) and check the payment rule
month by month against the game's own tax day (snapshot economy: tax_last).
Rule: on every tick q with q % 200 == 0, with L the committed tax level (+0x950; 3 before any
command) and P the people counted:
  L >= 4:          acc_tax   (+0x2A88) += P * R10[L] // 4            R10 = 6,8,...,20
  L <= 2, gold>0:  acc_bribe (+0x2A74) += P * (10, 8, 6)[L] // 4
On q % 800 == 0 (after the sample): gold += acc_tax // 10 - acc_bribe // 10; both set to 0.
    python3 -m mech.v3_tax_replay PID N_GAMES"""
import sys, json, subprocess
from mech.lab import Lab
from shctrain.genome import command

R10 = {4: 6, 5: 8, 6: 10, 7: 12, 8: 14, 9: 16, 10: 18, 11: 20}
B10 = {0: 10, 1: 8, 2: 6}
GAMES = "/home/inf1nite-lo0p/inf1nite-lo0p/shc/runs/train/econ8/games.jsonl"


def games(n):
    out = []
    lines = subprocess.run(["tail", "-n", "400", GAMES], capture_output=True, text=True).stdout.splitlines()
    for l in reversed(lines):
        g = json.loads(l)
        timed = g["genome"]["timed"]
        taxes = [t for t, s in timed if s[0] == "tax"]
        if any(t % 800 not in (0,) for t in taxes) and len(taxes) >= 3:
            out.append(g)
        if len(out) >= n:
            break
    return out


def predict(run, end=24000):
    S = {s["tick"]: s for s in run.snaps}
    acc_t = acc_b = 0
    started = False
    res = {}
    for q in range(200, end + 1, 200):
        before = S[q - 1]["state"]
        L = before["tax"]
        if L != 0 or started:
            started = True
        if not started:
            L = 3
        P = S[q]["state"]["people"]
        if L >= 4:
            acc_t += P * R10[L] // 4
        elif L <= 2 and before["gold"] > 0:
            acc_b += P * B10[L] // 4
        if q % 800 == 0:
            res[q] = acc_t // 10 - acc_b // 10
            acc_t = acc_b = 0
    return res


def main():
    pid, n = int(sys.argv[1]), int(sys.argv[2])
    lab = Lab(pid)
    tot = ok = 0
    games_ok = 0
    for g in games(n):
        steps = [(t, command(s)) for t, s in g["genome"]["timed"]]
        snaps = sorted(set([q for q in range(200, 24001, 200)] + [q - 1 for q in range(200, 24001, 200)]))
        econ = [(m + 1, "snapshot economy") for m in range(800, 24001, 800)]
        run = lab.game(steps + econ, until=24001, snapshots=[], every=None, seed=int(g["seed"]))
        # every=None: add state snapshots by hand
        if not run.snaps or not any(s["tick"] == 199 for s in run.snaps):
            run = lab.game(steps + econ + [(t, "snapshot") for t in snaps], until=24001, seed=int(g["seed"]))
        pred = predict(run)
        got = {s["tick"] - 1: s["economy"]["now"]["tax_last"] for s in run.snaps if "economy" in s}
        miss = [(m, pred[m], got.get(m)) for m in pred if got.get(m) != pred[m]]
        tot += len(pred); ok += len(pred) - len(miss)
        games_ok += not miss
        print(g["id"], g["seed"], "months", len(pred), "miss", miss[:6], "failed", len(run.failed), flush=True)
    print(f"months {ok}/{tot}; games exact {games_ok}")


if __name__ == "__main__":
    main()
