"""Do units standing on the ground block placement? A walking woodcutter on open ground.

    python3 -m mech.map_units

A woodcutter's hut at (120,264) built at tick 10; its worker walks across open ground from the
campfire. At tick 1000 (it is then near (171,316)) the game runs on at the slowest speed; 20 times
we list units and at once `check` a size-1 type (58) on the woodcutter's tile and a hovel whose
footprint covers it, plus the same checks on a free tile two steps away. Writes
mech/data/rules_units_open.json.
"""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab  # noqa: E402

lab = Lab(28012)
lab.game([(10, "build 51 120 264")], until=1000)
lab.a("speed 20")
out = []
for _ in range(20):
    us = [u for u in lab.a("units 1")["units"] if u["kind"] == 3]
    if not us:
        continue
    x, y = us[0]["x"], us[0]["y"]
    r = lab.many([f"check 58 {x} {y}", f"check 54 {x - 1} {y - 1}", "units 1",
                  f"check 58 {x + 3} {y + 3}"])
    after = [u for u in r[2]["units"] if u["kind"] == 3][0]
    out.append({"at": [x, y], "after": [after["x"], after["y"]], "size1": r[0], "hovel": r[1], "control_tile": r[3]})
json.dump(out, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "data", "rules_units_open.json"), "w"))
for o in out:
    print(o["at"], o["after"], o["size1"].get("can_build"), o["size1"].get("reason"), o["hovel"].get("can_build"), o["control_tile"].get("can_build"))
