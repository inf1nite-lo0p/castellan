"""The per-type table: type -> kind(s) -> name -> size -> footprint -> cost, from map_build / map_cost.

    python3 -m mech.map_table          # prints the table; map_report.py puts it in atlas/mechanics/map.json

Footprint = tiles carrying the new building ids (map + 0x2029B0) plus tiles a size-1 check refuses
after the build that were free on empty ground (scan_58) and are not explained by anything else in
the probe box: e.g. a farm's field, the stockpile's cross lane. Offsets are from the anchor (X, Y).
"""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.map_scan import load  # noqa: E402

DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "data")
TEXT77 = {  # text group 77, entry 24 + kind: "This was a ..." (read with `text 77 N`)
    1: "Hovel", 2: "House", 3: "Woodcutter's Hut", 4: "Ox Tether", 5: "Iron Mine", 6: "Pitch rig",
    7: "Hunter's Post", 8: "Mercenary post", 9: "Stone Barracks", 10: "Stock Pile", 11: "Armory",
    12: "Fletcher's Workshop", 13: "Blacksmith's Workshop", 14: "Poleturner's Workshop",
    15: "Armorer's Workshop", 16: "Tanner's Workshop", 17: "Bakery", 18: "Brewery", 19: "Granary",
    20: "Quarry", 21: "Quarry (stone pile)", 22: "Inn", 23: "Apothecary", 24: "Engineer's Guild",
    25: "Tunneler's Guild", 26: "Marketplace", 27: "Well", 28: "Oil Smelter", 29: "Siege Tent",
    30: "Wheat Farm", 31: "Hops Farm", 32: "Apple Orchard", 33: "Dairy Farm", 34: "Mill", 35: "Stable",
    36: "Chapel", 37: "Church", 38: "Cathedral", 40: "Manor House", 41: "Wooden Keep", 42: "Stone Keep",
    43: "Fortress", 44: "Stronghold", 45: "Main Gate", 46: "Inner Gate", 47: "Wooden Gate",
    48: "Postern Gate", 49: "Drawbridge", 50: "Tunnel Entrance", 51: "Parade Ground", 52: "Signpost",
    53: "Parade Ground", 54: "Killing Pit", 55: "Campground", 56: "Parade Ground", 57: "Parade Ground",
    58: "Parade Ground", 60: "Gatehouse", 61: "Tower", 62: "Gallows", 63: "Stocks", 64: "Witch Hoist",
    65: "Maypole", 66: "Garden", 67: "Killing Pit", 68: "Pitch Ditch", 71: "Keep Door left",
    72: "Keep Door right", 73: "Keep Door", 74: "Look out Tower", 75: "Perimeter Turret",
    76: "Defense Turret", 77: "Square Tower", 78: "Round Tower", 90: "Wall", 91: "Cesspit",
    92: "Burning stake", 93: "Gibbet", 94: "Dungeon", 95: "Stretching rack", 96: "Flogging rack",
    97: "Chopping block", 98: "Dunking stool", 99: "Dog cage", 100: "Statue"}


def entry(d, one):
    ax, ay = d.get("anchor") or (None, None)
    ids = {}
    for k, v in d.get("tiles_by_id", {}).items():
        for p in v:
            ids[tuple(p)] = int(k)
    extra = sorted({(dx, dy) for dx, dy, r in d.get("probe_refused", [])
                    if (dx, dy) not in ids and ax is not None and one.get((ax + dx, ay + dy)) == 255})
    tiles = sorted(set(ids) | set(extra))
    rec = {"type": d["type"], "size_in_types": d.get("size_types")}
    if d.get("new_records"):
        rec["kinds"] = [b[2] for b in d["new_records"]]
        rec["names"] = [TEXT77.get(k, f"kind {k} (no name in the game's text)") if k else
                        "kind 0 (no kind: see map.md)" for k in rec["kinds"]]
        rec["parts"] = [{"kind": b[2], "offset": [b[3] - ax, b[4] - ay],
                         "tiles": len(d["tiles_by_id"].get(str(b[0]), []))} for b in d["new_records"]]
    if tiles:
        xs, ys = [t[0] for t in tiles], [t[1] for t in tiles]
        rec["bbox"] = [min(xs), min(ys), max(xs), max(ys)]
        rec["w_h"] = [max(xs) - min(xs) + 1, max(ys) - min(ys) + 1]
        rec["area_tiles"] = len(tiles)
        rec["building_tiles"] = len(ids)
        rec["extra_blocked_tiles"] = [list(t) for t in extra]
        full = rec["w_h"][0] * rec["w_h"][1] == len(tiles) and min(xs) == 0 and min(ys) == 0
        rec["footprint"] = (f"{rec['w_h'][0]}x{rec['w_h'][1]} from the anchor" if full
                            else [list(t) for t in tiles])
    if d.get("cost"):
        rec["cost"] = d["cost"]
    if d.get("error"):
        rec["error"] = d["error"]
    rec["anchor_used"] = d.get("anchor")
    return rec


def table():
    _, one = load(os.path.join(DATA, "scan_58_20-380_200-399_s1.json"))
    out = {}
    for f in sorted(os.listdir(DATA)):
        if f.startswith("build_") and f.endswith(".json"):
            d = json.load(open(os.path.join(DATA, f)))
            c = os.path.join(DATA, f.replace("build_", "cost_"))
            dc = json.load(open(c)) if os.path.exists(c) else {}
            e = entry(d, one)
            if dc.get("new_records"):           # the second pass built it (goods given): prefer it
                e2 = entry(dc, one)
                if "kinds" not in e or e.get("error"):
                    e = e2
                e["cost"] = dc.get("cost")
                if e2.get("area_tiles") != e.get("area_tiles"):
                    e["note_second_pass_area"] = e2.get("area_tiles")
            elif dc.get("error"):
                e.setdefault("error", dc["error"])
            out[d["type"]] = e
    return dict(sorted(out.items()))


if __name__ == "__main__":
    for t, e in table().items():
        print(t, e.get("kinds"), e.get("names"), e.get("size_in_types"), e.get("w_h"), e.get("area_tiles"),
              e.get("cost"), (e.get("error") or "")[:80])
