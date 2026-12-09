"""Misc trade experiments: verify workshop output by selling it, delete refunds, sleep, distance,
tanner/dairy types.  python3 mech/trade_misc.py [verify|delete|sleep|distance|tanner ...]"""
import sys, os, json, collections
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.trade_common import *
from mech.trade_setup import SETUP
from mech.trade_trace import trace, WATCH

R = {}


def verify():
    # poleturner makes spears (default); at 7000 sell all spears 1 batch at a time
    st = SETUP(1000) + [(1100, "build 82 216 322")] + [(7000 + i, "market sell spears 1") for i in range(3)]
    run = lab.game(st, until=7100, every=1 if False else 50, snapshots=[6999, 7001, 7002, 7003])
    a, b = run.at(6999)["state"], run.at(7003)["state"]
    R["verify"] = {"spears_before": a["stock"]["spears"], "spears_after": b["stock"]["spears"],
                   "gold_gain": b["gold"] - a["gold"], "spear_changes": run.changes("spears")}
    print("verify", R["verify"], flush=True)


def delete():
    st = SETUP(1000) + [(1100, "build 50 216 322"), (1101, "build 82 220 330"), (1102, "build 83 224 322"),
                        (1103, "build 84 228 322"), (1104, "build 52 204 315"), (1110, "pending 1 iron 50")]
    run = lab.game(st, until=1200, snapshots=[1150])
    bl = {b[2]: b[0] for b in blds(run.at(1150))}
    ids = {k: bl.get(k) for k in (12, 14, 13, 15, 26, 19, 11)}
    out = {}
    for kind, bid in ids.items():
        if bid is None:
            continue
        st2 = st + [(3000, f"delete {bid}")]
        r2 = lab.game(st2, until=3010, every=1, snapshots=[2999, 3003])
        a, b = r2.at(2999)["state"], r2.at(3003)["state"]
        ch = {g: b["stock"][g] - a["stock"][g] for g in GOODS if b["stock"][g] != a["stock"][g]}
        ua = collections.Counter(u[2] for u in r2.at(2999)["units"] if u[1] == 1)
        ub = collections.Counter(u[2] for u in r2.at(3003)["units"] if u[1] == 1)
        out[kind] = {"id": bid, "stock_change": ch, "gold_change": b["gold"] - a["gold"],
                     "units_before": dict(ua), "units_after": dict(ub),
                     "ok": [x["ok"] for x in acts(r2) if x["cmd"].startswith("delete")],
                     "first_tick": {g: [c for c in r2.changes(g) if c[0] >= 3000][:3] for g in ["wood", "gold"]}}
        print("delete kind", kind, out[kind], flush=True)
    R["delete"] = out


def sleep_():
    base = SETUP(1000) + [(1010, "pending 1 iron 100"), (1100, "build 50 216 322")]
    snaps = list(range(4000, 12001, 250))
    for name, extra in [("control", []), ("sleep", [(4000, "sleep 12 on"), (8000, "sleep 12 off")])]:
        run = lab.game(base + extra, until=12000, every=50, snapshots=snaps)
        w = [(t, [u[2:] for u in run.at(t)["units"] if u[1] == 1 and u[2] == 4]) for t in snaps]
        p1 = [(t, run.at(t)["state"]["people"]) for t in snaps[::4]]
        R["sleep_" + name] = {"acts": [(x["tick"], x["cmd"], x["ok"]) for x in acts(run)],
                              "wood": [c for c in run.changes("wood") if c[0] > 1102], "bows": run.changes("bows"),
                              "worker": w, "people": p1}
        print("sleep", name, json.dumps(R["sleep_" + name])[:3000], flush=True)


def distance():
    for pos in [(216, 322), (230, 300), (250, 280), (200, 360)]:
        run, bid, stamp, kind = trace(82, pos[0], pos[1], None, 14000, step=50, units=False)
        R[f"dist_{pos}"] = {"wood": [c[0] for c in run.changes("wood") if c[0] > 1102 and c[2] == -1],
                            "spears": run.changes("spears"), "failed": run.failed}
        print("distance", pos, R[f"dist_{pos}"], flush=True)


def tanner():
    run = lab.game(SETUP(1000) + [(1100, "build 85 216 322"), (1101, "build 70 230 300"), (1102, "build 71 240 300")],
                   until=1200, snapshots=[1150])
    print("tanner types", [x for x in acts(run)], [b for b in blds(run.at(1150)) if b[0] >= 30], flush=True)


if __name__ == "__main__":
    for n in sys.argv[1:] or ["verify", "delete", "sleep", "distance"]:
        {"verify": verify, "delete": delete, "sleep": sleep_, "distance": distance, "tanner": tanner}[n]()
        json.dump(R, open(f"{OUT}/misc_{'_'.join(sys.argv[1:]) or 'all'}.json", "w"), default=str)
