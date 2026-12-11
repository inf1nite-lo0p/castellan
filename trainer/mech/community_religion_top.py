"""Religion's top step: 95 % or 100 %. Town of 4 hovels and a granary (mech/population_religion.town),
three chapels near the campfire; every 200 ticks (just after the popularity step) the real
popularity (block+0xCE4), coverage (+0x2B70), unblessed (+0x2B6C), people; the agent's factor lines
from the snapshot of the tick before. Game total per step = dP / 25."""
import sys, json

sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.population_lib import Lab, block, TICK
from mech.population_religion import town
pid = int(sys.argv[1]); U = int(sys.argv[2]); tax = int(sys.argv[3]) if len(sys.argv) > 3 else 3
B = block(1)
peek = f"peek i32 {TICK} {B + 0xCE4} {B + 0x2B70} {B + 0x2B6C} {B + 0x9A8}"
steps = town(4, 0) + [(400, "build 95 217 347 near 8"), (410, "build 95 205 352 near 8"), (420, "build 95 228 352 near 8"), (8000, f"tax {tax}")]
steps += [(t, "snapshot economy") for t in range(200, U + 1, 200)]
lab = Lab(pid)
run = lab.game(steps, until=U, every=200)
eco = {r["tick"]: r["reply"]["economy"] for r in run.results if r["cmd"] == "snapshot economy" and r["ok"]}
snaps = {s["tick"]: s for s in run.snaps}
rows = []
for t in sorted(eco):
    if t - 200 in eco and t - 200 in snaps:
        p = snaps[t - 200]["popularity"]
        P1, P0 = eco[t]["popularity"]["exact"], eco[t - 200]["popularity"]["exact"]
        rows.append({"tick": t, "P": P1, "dP25": (P1 - P0) / 25, "agent_total": p["total"], "religion": p["religion"],
                     "people": snaps[t - 200]["state"]["people"], "lines": {k: p[k] for k in ("food", "tax", "crowding", "fear", "ale")}})
end = lab.a(f"peek i32 {TICK} {B + 0x2B70} {B + 0x2B6C}")["values"]
json.dump({"rows": rows, "failed": [f["error"] for f in run.failed]}, open(f"/tmp/religion_top_{U}_{tax}.json", "w"))
print("end peek tick,cov,unblessed", end)
print("failed", [f["cmd"] + ": " + f["error"] for f in run.failed][:5])
for r in rows:
    print(r["tick"], "P", r["P"], "dP/25", r["dP25"], "agent", r["agent_total"], "rel", r["religion"], "people", r["people"], r["lines"])
