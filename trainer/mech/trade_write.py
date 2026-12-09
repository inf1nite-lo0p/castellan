"""Writes atlas/mechanics/trade.json from the measured numbers (see trade.md for the experiments)."""
import sys, os
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import save

prices = [[2, "wood", 20, 5], [3, "hops", 75, 40], [4, "stone", 70, 35], [6, "iron", 225, 115], [7, "pitch", 100, 50],
          [9, "wheat", 115, 40], [10, "bread", 40, 20], [11, "cheese", 40, 20], [12, "meat", 40, 20], [13, "apples", 40, 20],
          [14, "ale", 100, 50], [16, "flour", 160, 50], [17, "bows", 155, 75], [18, "crossbows", 290, 150],
          [19, "spears", 100, 50], [20, "pikes", 180, 90], [21, "maces", 290, 150], [22, "swords", 290, 150],
          [23, "leather_armor", 125, 60], [24, "metal_armor", 290, 150]]
store = {g: ("granary" if gid in (10, 11, 12, 13) else "armory" if gid >= 17 else "stockpile") for gid, g, *_ in prices}
P = {g: {"good_id": gid, "buy_per_5": b, "sell_per_5": s, "buy_per_unit": b / 5, "sell_per_unit": s / 5, "store": store[g]}
     for gid, g, b, s in prices}

W = {  # measured at the short distance (workshop at 216,322; wood pile ~207,330; armory 212,316), seed 1181, 1 run each
    "bows":        {"workshop": "fletcher", "type": 50, "kind": 12, "worker_kind": 4, "cmd33_good": 17, "default": True,
                    "input": "wood", "inputs_per_cycle": 2, "trips_per_cycle": 2, "cycle_ticks": 2210, "items_per_1000": 0.708},
    "crossbows":   {"workshop": "fletcher", "type": 50, "kind": 12, "worker_kind": 4, "cmd33_good": 18, "default": False,
                    "input": "wood", "inputs_per_cycle": 3, "trips_per_cycle": 3, "cycle_ticks": 2790, "items_per_1000": 0.522},
    "spears":      {"workshop": "poleturner", "type": 82, "kind": 14, "cmd33_good": 19, "default": True,
                    "input": "wood", "inputs_per_cycle": 1, "trips_per_cycle": 1, "cycle_ticks": 1215, "items_per_1000": 1.23},
    "pikes":       {"workshop": "poleturner", "type": 82, "kind": 14, "cmd33_good": 20, "default": False,
                    "input": "wood", "inputs_per_cycle": 2, "trips_per_cycle": 2, "cycle_ticks": 2170, "items_per_1000": 0.727},
    "maces":       {"workshop": "blacksmith", "type": 83, "kind": 13, "worker_kind": 19, "cmd33_good": 21, "default": False,
                    "input": "iron", "inputs_per_cycle": 1, "trips_per_cycle": 1, "cycle_ticks": 1712, "items_per_1000": 0.921},
    "swords":      {"workshop": "blacksmith", "type": 83, "kind": 13, "worker_kind": 19, "cmd33_good": 22, "default": True,
                    "input": "iron", "inputs_per_cycle": 1, "trips_per_cycle": 1, "cycle_ticks": 1893, "items_per_1000": 0.789},
    "metal_armor": {"workshop": "armorer", "type": 84, "kind": 15, "cmd33_good": 24, "default": True,
                    "input": "iron", "inputs_per_cycle": 1, "trips_per_cycle": 1, "cycle_ticks": 1420, "items_per_1000": 1.12},
}
for item, w in W.items():
    w["items_per_cycle"] = 1.5
    ipi = w["inputs_per_cycle"] / 1.5
    w["inputs_per_item"] = round(ipi, 3)
    inp = P[w["input"]]
    w["sell_per_item"] = P[item]["sell_per_unit"]
    w["input_buy_cost_per_item"] = round(ipi * inp["buy_per_unit"], 2)
    w["input_sell_value_per_item"] = round(ipi * inp["sell_per_unit"], 2)
    w["profit_per_item_inputs_bought"] = round(w["sell_per_item"] - w["input_buy_cost_per_item"], 2)
    w["profit_per_item_inputs_own"] = round(w["sell_per_item"] - w["input_sell_value_per_item"], 2)
    w["profit_per_1000_inputs_bought"] = round(w["profit_per_item_inputs_bought"] * w["items_per_1000"], 2)
    w["profit_per_1000_inputs_own"] = round(w["profit_per_item_inputs_own"] * w["items_per_1000"], 2)
    w["gross_sales_per_1000"] = round(w["sell_per_item"] * w["items_per_1000"], 2)

data = {
    "area": "trade",
    "units": "ticks (800 = 1 game month); gold; goods in units",
    "market": {
        "building": {"type": 77, "kind": 26, "cost": {"wood": 5}, "worker": None,
                     "usable_from": "2 ticks after the build tick (build at T: trade at T+1 fails, T+2 works)",
                     "reachability": "not needed: a marketplace 70+ tiles away (250,250) traded the same; trades are instant",
                     "after_delete": "trading still works 1 tick after `delete`, fails from T+2"},
        "prices": P,
        "prices_change": False,
        "prices_note": "identical before and after hundreds of trades and at ticks 400..3100; the price per unit is exactly price_per_5/5 (sold 2 wood -> 2 gold, 5 iron -> 115, 6 spears -> 60)",
        "buy_lot": 5,
        "sell_lot_rule": [{"held_at_least": 200, "lot": 50}, {"held_at_least": 100, "lot": 20}, {"held_at_least": 50, "lot": 10},
                          {"held_at_least": 5, "lot": 5}, {"held_at_least": 1, "lot": "all held"}],
        "sell_lot_note": "lot decided per batch by the amount held at that moment; gold = lot x sell_per_unit; selling with 0 held does nothing",
        "batches_per_command": "1..50 (`market sell|buy GOOD N`); each batch is a separate trade, all in the same tick",
        "limits": "none found: 40 trades in 40 consecutive ticks and 12 batches in one tick all executed",
        "bought_goods": "straight into the store on the next tick (not via pending); the starting-goods pending queue is bypassed",
        "buy_fails_silently_when": ["gold < price of 5 (no partial lots; earlier lots of the same command go through)",
                                    "no room in the store for that good (no gold is taken)",
                                    "no granary (food) / no armory (weapons)"],
        "store_capacity_measured": {"armory_per_building": 50, "granary_per_building": 250,
                                    "stockpile": "start stockpile (4 piles) held 150 wood and refused a 3rd good; +8 piles took 576 wood total. Pile rules belong to the storage area."},
        "food_and_weapons": "same price/lot rules as stockpile goods; food in the granary, weapons in the armory",
    },
    "workshops": W,
    "workshop_rules": {
        "items_per_cycle": "alternately 1 and 2 items delivered to the armory per input cycle (1,2,1,2...): 1.5 items per cycle on average (all 7 products, 1 run each, 5-11 cycles; verified real by selling 6 spears for 60 gold)",
        "cycle": "worker fetches the inputs one unit per trip from the stockpile, works in the workshop (fletcher/bows: 640 +-10 ticks per cycle, 4 cycles), carries the item(s) to the armory, returns",
        "production_switch": "command 33 [building record id, GOOD_ID, stamp]: GOOD_ID is the market good id of the product: fletcher 17 bows / 18 crossbows; poleturner 19 spears / 20 pikes; blacksmith 21 maces / 22 swords; armorer 24 (only product). Other values: the workshop takes inputs but made nothing in 3900 ticks.",
        "switch_needs_live_stamp": "the stamp is NOT reproducible between games (same plan gave 299835 and 299355): read it from `buildings` in the same game; a wrong stamp is silently ignored (ok reply, no effect)",
        "first_item": "worker leaves the campfire ~230-250 ticks after the build; first item reaches the armory 2,300-3,200 ticks after the build at the short distance",
        "walk_speed": "about 23-24 ticks per tile step (fletcher worker, 11 steps in ~260 ticks)",
        "distance_rule_spears": {"formula": "cycle_ticks ~= 943 + 21.8 * (D_stock + D_armory)",
                                 "D": "Chebyshev tiles from the workshop record (x,y) to the wood pile (207,330) plus to the armory record (212,316)~(214,320)",
                                 "points": [[[216, 322], 11, 1210], [[230, 300], 50, 1880], [[250, 280], 90, 2833], [[200, 360], 70, 2667]],
                                 "fit_residuals": [27, -153, -72, 198], "holdout": "fit on 3 points predicts 2379 for (200,360), measured 2667 (-11%)",
                                 "quality": "approximate (+-12%): the real path and which pile the worker uses are not modelled"},
    },
    "tanner": {"type": 85, "kind": 16, "cost": {"wood": 10, "gold": 100},
               "status": "not measured: needs cows from a dairy farm; dairy farm (and other farm types 70/71) refused near the keep: 'Farms must be placed on an oasis'. Leather armor sells 12/unit."},
    "delete": {"refund": "floor(cost/2) of each of wood/stone/iron/gold, credited on the next tick (instant)",
               "measured": {"fletcher(12)": {"wood": 10, "gold": 50}, "poleturner(14)": {"wood": 5, "gold": 50},
                            "blacksmith(13)": {"wood": 10, "gold": 100}, "armorer(15)": {"wood": 10, "gold": 50},
                            "marketplace(26)": {"wood": 2}, "granary(19)": {"wood": 2}, "armory(11)": {"wood": 2}},
               "goods_inside": "lost: deleting the only granary removed its 197 bread from the stock (no refund). Armory with weapons: not tested (expected the same).",
               "worker": "fletcher and blacksmith workers turned into peasants (kind 1) within 3 ticks; poleturner/armorer workers (walking) were not converted within 3 ticks (not followed further)",
               "building_cost_table": "`costs` command (gold costs: fletcher 100, poleturner 100, blacksmith 200, armorer 100, tanner 100)"},
    "sleep": {"command": "sleep KIND on|off (building kind, e.g. 12 for fletchers)",
              "effect": "production stops: no input taken, no items; the worker leaves the workshop and disappears from its worker kind within 250 ticks (people count unchanged, 10)",
              "wake": "worker back on the map near the campfire (202,332) 250 ticks after `off`, first input fetched 950 ticks after wake, then the normal cycle; the half-done cycle continued (2 items delivered after wake)",
              "measured_on": "fletcher only, 1 run, 250-tick unit snapshots; inn/ale effect not measured"},
    "other_gold_sources_seen": ["selling starting goods (3k deathmatch: 200 bread pending into a granary = 800 gold at 4/unit; 150-ish starting wood = 1/unit)",
                                "delete refunds half the gold cost of a building",
                                "taxes (not measured here; population area)"],
    "experiments": "mech/trade_common.py, trade_setup.py, trade_trace.py, trade_workshops.py, trade_switch.py, trade_misc.py",
}
print(save("trade", data))
