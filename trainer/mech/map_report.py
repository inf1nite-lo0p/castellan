"""Write atlas/mechanics/map.json: placement rules, walking rules and the per-type table, from the
experiment outputs in mech/data/ (map_scan, map_build, map_cost, map_rules, map_units,
map_enclosed2, map_detour, map_walk) and the ground atlas (map_atlas -> map_awlub.json).

    python3 -m mech.map_report
"""
import json
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import Lab, save  # noqa: E402
from mech.map_table import table  # noqa: E402

DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "data")
J = lambda n: json.load(open(os.path.join(DATA, n)))  # noqa: E731


def main():
    costs = {c[0]: {"name": c[1], "wood": c[2], "stone": c[3], "iron": c[4], "pitch": c[5], "gold": c[6]}
             for c in Lab(28012).a("costs")["costs"]}
    tab = table()
    for t, e in tab.items():
        if not e.get("cost") and e.get("kinds"):
            k = e["kinds"][0]
            if k in costs:
                c = dict(costs[k])
                c.pop("name")
                e["cost"] = c
                e["cost_source"] = "the game's cost table (`costs`) for the main kind; not measured"
        elif e.get("cost"):
            e["cost_source"] = "measured: goods owned (store + pending) before minus after the build, vs a control game"
    atlas = json.load(open(os.path.join(DATA, "..", "..", "atlas", "mechanics", "map_awlub.json")))
    touch = J("rules_touch.json")
    gran = J("rules_granary.json")
    det = J("detour.json")
    out = {
        "area": "map",
        "game": "Stronghold Crusader 1.1, Aw-Lub (aw lub watchers) 400x400, benchmark preset, seed 1181",
        "ground_atlas": "atlas/mechanics/map_awlub.json (masks as run-length rows, anchor lists, resources, distances) "
                        "and map_awlub.png",
        "coordinates": {
            "anchor": "build/check X Y is the footprint's minimum corner: a square building of size S covers "
                      "x X..X+S-1, y Y..Y+S-1 (exact: the building-id tiles read from memory after every build)",
            "map_shape": "the playable map is the diamond of valid tiles inside the 400x400 grid (78,804 tiles); "
                         "player 1 (keep 197..203 x 323..329) sits near its south corner (200,399)",
        },
        "placement_rules": {
            "generic": {
                "rule": "a building can be placed iff every tile of its footprint is individually placeable "
                        "(a size-1 check passes there) and the type's ground/adjacency rule holds",
                "verified": "hovel (4x4): 34,819/34,819 accepted and 37,377/37,377 refused anchors predicted from "
                            "the size-1 scan over x 20..380, y 200..399; woodcutter (3x3): 35,823 + 35,073 predicted, "
                            "186 misses all in the near-enemy zone",
                "blocking_ground": "not placeable: outside the diamond, any building tile, a tree trunk (flag 0x1000), "
                                   "the long wall/cliff lines (flag 0x100000), rock (flag 0x80), the keep/stockpile "
                                   "reserved tiles; the memory rule agrees with the game's check on "
                                   f"{atlas['method']['memory_rule_vs_check']['agree']} tiles, disagrees on "
                                   f"{atlas['method']['memory_rule_vs_check']['disagree']}",
                "units": "a unit standing on a tile blocks placement there (reason 0, no message): a walking "
                         "woodcutter's tile refused a size-1 building and a hovel covering it, on ground free "
                         "without the unit (map_units.py)",
                "spacing": "none needed: hovels may touch edge to edge and corner to corner (every anchor whose "
                           "footprint does not overlap is accepted, map_rules.py touch); buildings do not block "
                           "tiles beyond their footprint except the multi-part ones below",
                "territory": "no distance limit from the keep on Aw-Lub: hovels/woodcutters are accepted on "
                             "every free tile of the map (whole-map scan); reasons 15/18 'too far from your castle' "
                             "never appeared. Only reason 17 'Too close to enemy to build' near the Sultan "
                             "(x 365..380, y 200..219 in the scanned half, beside his keep; not a simple distance from his keep or buildings)",
                "messages": {"0": "no message: ground taken/unusable (buildings, trees, walls, rock, units)",
                             "3": "Needs to be placed adjacent to the stockpile.",
                             "4": "Needs to be placed adjacent to the armory.",
                             "5": "Iron mine must be built on Iron ore.", "6": "Pitch rig must be built on Oil in the marsh.",
                             "7": "Needs to be placed adjacent to the granary.",
                             "17": "Too close to enemy to build", "22": "Farms must be placed on an oasis.",
                             "group": "text group 77 (`text 77 N`); the bridge returns the number as `reason`"},
            },
            "adjacency": {
                "stockpile_52": "a new stockpile (5x5) must share at least one edge tile with an existing "
                                "stockpile footprint; corner contact is refused (reason 3). Accepted next to the "
                                "starting pile (204..208 x 325..329): (204..208, 320), (204..208, 330), (209, 321..329)",
                "granary_80": "the first granary goes anywhere free; every later one must share an edge with a "
                              "granary (reason 7): around a granary at (194,346) the 28 accepted anchors are "
                              f"{gran['80']['ok']}",
                "armory_81": "same rule as the granary (reason 4)",
            },
            "ground": {
                "farms_70_71_72_73": "the whole check footprint must be oasis. Aw-Lub's oasis is a grid of 11x11 "
                                     "plots with 1-tile lanes; player 1 has 12 complete plots (anchors "
                                     f"{atlas['anchors']['apple_orchard_72']}). Orchard (check size 11) fits only at a "
                                     "plot's corner; wheat/hops (9) at 3x3 = 9 anchors per plot, dairy (10) at 4; always "
                                     "one farm per plot",
                "quarry_56": "the 6x6 footprint must contain a whole stone core (2x4 tiles with flag 0x20000); "
                             "player 1 has 2 deposits (cores x 173..174, y 332..335 and 340..343): 15 anchors each "
                             "(x 169..173, y 330..332 / 338..340), so 2 quarries at most",
                "iron_mine_90": "the 4x4 footprint must contain a whole iron core (2x2, flag 0x80000); player 1 has "
                                "2 cores ((173..174,324..325), (179..180,324..325)): 9 anchors each, 2 mines at most",
                "pitch_rig_91": "no anchor anywhere in x 20..380, y 200..399 (37,450 refused with reason 6) nor on a "
                                "4-step grid of the whole map: Aw-Lub has no oil for player 1",
                "woodcutter_51": "no ground rule: any free 3x3 (trees are not needed nearby to place it)",
            },
        },
        "walking": {
            "obstacles": "buildings are obstacles: in a replay of the human's game (ticks 16,000..17,000, every "
                         "4 ticks, all units) no unit ever stood on a building-id tile of hovels, woodcutters, "
                         "stockpile piles, granaries, quarries, iron mines, inns, workshops, market, orchard huts "
                         "(0 of 3,000+ tiles); exceptions: the campground (kind 55) and the keep (kind 41) floors",
            "walkable_parts": "stockpile cross lanes (the 1-tile cross between its four 2x2 piles) are walked on "
                              "heavily (45 of 63 lane tiles, 4,446 unit-snapshots: workers deliver there); orchard "
                              "fields are walked on by apple farmers (kind 13) and wanderers (kind 62), no other "
                              "workers seen on them",
            "steps": "8 directions; a diagonal step takes as long as a straight one (24 ticks per tile for a "
                     "woodcutter walking empty: 62 diagonal steps in 1,488 ticks, 8 straight in 192); corner "
                     "cutting around a building corner happens",
            "detour_rule": "path length = BFS steps over free tiles, 8-neighbour, uniform cost. Woodcutter from "
                           "the campfire to (121,267): 76 walked vs 76 predicted on open ground; with a 48x4 row "
                           "of 12 touching hovels across the path: 95 walked vs 94 predicted (+19 steps, +456 ticks)",
            "detour_measured": {"control_arrival_tick": 2208, "row_arrival_tick": 2664,
                                "row": det["row"]},
            "door": "a worker goes to the free tile in front of its building (woodcutter: offset (1,3), the middle "
                    "of the +y side); when that tile is built over it uses another free tile next to the building",
            "enclosed": "a woodcutter's hut with buildings on all 8 sides got no worker, even when built before "
                        "its 8 neighbours (all 8 peasants went to the 8 outer huts, each reached from a free "
                        "outside tile): keep at least one free tile next to every building (map_enclosed2.py)",
        },
        "types": tab,
        "type_notes": {
            "size_in_types_is_not_the_footprint": "orchard: check size 11, built 10x10; quarry: 6 -> 6x6 + a "
                                                  "2x2 stone pile at offset (7,2) (bbox 9x6, 40 tiles); mercenary "
                                                  "post: 5 -> 10x10 with 3 parade grounds; engineer's/tunneler's "
                                                  "guild: 5 -> 5x10; keeps 7/11 -> 11x11/15x15",
            "farm_fields": "a farm is one building record (the hut) plus field tiles with no building id that "
                           "still block placement (extra_blocked_tiles): wheat/hops 9x9, dairy 10x10, orchard "
                           "10x10 (hut 3x3 at the anchor)",
            "kind_0": "types 44, 45, 58, 106, 107, 120..123, 129, 148 make a record of kind 0 (cost 0): not "
                      "economy buildings; what they are was not identified",
            "not_built": "87, 99, 102, 110..114, 180 (military/stone) were refused as unaffordable even with goods "
                         "given; 66 found no accepted anchor near the keep; 101 and 140..147 the agent cannot build",
        },
        "distances": atlas["distances"],
        "experiments": {
            "map_scan.py": "the game's check at every anchor (types 58, 54, 51, 72, 56, 90, 91 over x 20..380, "
                           "y 200..399; 70, 71, 73, 52, 80 in smaller boxes)",
            "map_mem.py": "reads the per-tile arrays from memory (ground, flags, building ids)",
            "map_build.py": "builds every type once: kind, footprint tiles, tiles it blocks",
            "map_cost.py": "cost of each economy type, measured",
            "map_rules.py": "touch, granary/armory adjacency, enemy zone, enclosed hut (first form)",
            "map_units.py": "units block placement", "map_enclosed2.py": "enclosed hut built first",
            "map_detour.py": "a row of hovels across a woodcutter's path", "map_walk.py": "which tiles units stand on",
            "map_atlas.py": "ground atlas + distances + picture", "map_table.py": "the type table",
        },
    }
    print(save("map", out))


if __name__ == "__main__":
    main()
