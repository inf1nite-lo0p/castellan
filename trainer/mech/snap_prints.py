"""Where a snapshot-start game first departs from a lobby-start game of the same plan.
python3 mech/snap_prints.py PID K... : for each soak plan K, lobby twice and snapshot twice in
window PID; prints the first differing fingerprint (tick, column) between each pair."""
import json, sys
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.snap_lib import LobbyWindow, SnapWindow0
from mech.snap_soak import plans
pid = int(sys.argv[1]); ks = [int(k) for k in sys.argv[2:]]; pool = plans()
COLS = ["tick", "goods", "buildings", "units", "raw"]
def first(a, b):
    for ra, rb in zip(a.prints, b.prints):
        if ra != rb:
            return [ra[0]] + [COLS[i] for i in range(1, len(ra)) if ra[i] != rb[i]]
    return None if len(a.prints) == len(b.prints) and a.prints else "no prints / length"
L = LobbyWindow(pid); S = SnapWindow0(pid)
for k in ks:
    l1 = L.play(pool[k]); l2 = L.play(pool[k])
    s1 = S.play(pool[k]); s2 = S.play(pool[k])
    print(json.dumps({"k": k, "lobby": [l1.gold, l1.people, l2.gold, l2.people], "snap": [s1.gold, s1.people, s2.gold, s2.people],
                      "lobby_lobby": first(l1, l2), "snap_snap": first(s1, s2), "lobby_snap": first(l1, s1)}), flush=True)
