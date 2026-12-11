"""Write atlas/mechanics/fear.json from the measurements in mech/data/fear_*.json.
Run: python3 mech/fear_write.py"""
import sys, json, os
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.lab import save  # noqa
from mech.fear_work_analyse import bursts, load  # noqa

HERE = os.path.dirname(os.path.abspath(__file__))


def D(name):
    return json.load(open(os.path.join(HERE, "data", name)))


def work_table():
    rows = []
    for town, goods in (("WQ", ("wood", "stone")), ("P", ("spears",))):
        for F in range(-5, 6):
            r = load(town, F)
            if not r:
                continue
            for g in goods:
                b = bursts(r["changes"][g])
                iv = [y[0] - x[0] for x, y in zip(b, b[1:])]
                rows.append(dict(town=town, fear=F, good=g, deliveries=[[x[0], x[2]] for x in b], intervals=iv,
                                 total=sum(x[2] for x in b)))
    return rows


if __name__ == "__main__":
    types = D("fear_types2.json")
    holdout = D("fear_holdout.json")
    out = {
        "area": "fear",
        "units": {"time": "ticks (800 = 1 month)", "popularity": "points per month"},
        "things": {
            "rule": "every good thing counts +1 and every bad thing +1 in its counter, whatever its size or cost; "
                    "counters at player block +0x2A60 (good) and +0x2A5C (bad); they change the tick it is placed",
            "good": [
                {"name": "garden", "types": list(range(160, 172)), "kind": 66, "gold": 30, "sizes": "2 (160-165), 3 (166-168), 4 (169-171)"},
                {"name": "maypole", "types": [175], "kind": 65, "gold": 25},
                {"name": "statue", "types": [313, 314, 315, 316, 317], "kind": 100, "gold": 30},
                {"name": "shrine", "types": [318, 319, 320, 321, 322], "kind": 101, "gold": 30},
                {"name": "dancing bear", "types": [324], "kind": 103, "gold": 20},
            ],
            "bad": [
                {"name": "gallows", "types": [176], "kind": 62, "gold": 50},
                {"name": "stocks", "types": [177], "kind": 63, "gold": 45},
                {"name": "cesspit", "types": [301, 302, 303, 304], "kind": 91, "gold": 40},
                {"name": "burning stake", "types": [305], "kind": 92, "gold": 45},
                {"name": "gibbet", "types": [306], "kind": 93, "gold": 50},
                {"name": "dungeon", "types": [307], "kind": 94, "gold": 40},
                {"name": "stretching rack", "types": [308], "kind": 95, "gold": 45},
                {"name": "chopping block", "types": [310], "kind": 97, "gold": 45},
                {"name": "dunking stool", "types": [311], "kind": 98, "gold": 40},
            ],
            "count_nothing": [
                {"name": "pond", "types": [325, 326, 327, 328], "kind": 104, "gold": 0, "note": "0 in both counters after 1500+ ticks"},
                {"name": "dog cage", "types": [312], "kind": 99, "gold": 100},
                {"name": "well", "types": [330], "kind": 27, "gold": 30},
                {"name": "kind 70 (unnamed)", "types": [342], "kind": 70, "gold": 60},
                {"name": "kinds 80-84 (siege-engine tents by their costs 150/150/150/150/5)", "types": [190, 191, 192, 193, 194], "kind": "80-84"},
                {"name": "kinds 86/87 (50 gold each)", "types": [210, 211], "kind": "86/87"},
                {"name": "kind 39", "types": list(range(248, 261))},
                {"name": "kind 0 records", "types": list(range(270, 287)) + list(range(332, 339)) + list(range(350, 358)) + list(range(360, 371))},
            ],
            "not_placeable": {"309": "flogging rack (kind 96) by its name: 'cannot be placed'", "323": "-", "329": "-",
                              "180": "size 4, 'cannot afford' with 20000 gold and 150 wood: needs something else, unknown"},
        },
        "level": {
            "rule": "fear = clamp(trunc((good - bad) / (people // 16 + 1)), -5, +5); trunc rounds toward zero",
            "where": "player block +0x2A64 (player 1: 0xD66458; block = 0xD60000 + player*0x39F4), i32; "
                     "`popularity` command field `fear`; people = block +0x2AB0 (the scribe's count, = state.people)",
            "when": "recomputed on ticks t % 200 == 0 (with the people count of that tick) and at once when a good or "
                    "bad thing is placed (the counts and the level change the same tick)",
            "fit": "3660 snapshots in 12 games (fear_map.py), 0 misses",
            "held_out": {"games": 2, "snapshots": holdout["H1"]["snapshots"] + holdout["H2"]["snapshots"],
                         "misses": holdout["H1"]["misses"] + holdout["H2"]["misses"],
                         "what": "other types (gardens of 3 sizes, maypole, shrines, dancing bears, cesspits, dungeon, stocks, "
                                 "burning stake, racks, stools, gallows), nets +9 and -7, people 4..58, a delete"},
            "people_tested": "0..58 (divisor 1..4); divisor 5+ (64+ people) not reached",
        },
        "popularity": {
            "rule": "the fear level is added to the monthly popularity total at face value (-5..+5 points/month); "
                    "popularity moves 25*total (1/100 pts) on ticks t % 200 == 0",
            "check": "7 games F=-5..+5, real popularity (block+0x990) at tick 2050 equal to prediction in 7/7",
            "data": D("fear_popularity.json"),
        },
        "work": {
            "work_speed_field": "block +0x2A4C = 100 - 10*fear (percent), updated on ticks t % 200 == 0 only",
            "negative_fear": {
                "rule": "goods per delivery x (1 + |fear|/15) with the fraction carried: cumulative goods after k deliveries "
                        "= floor(k * base * (1 + |fear|/15)); work time, walking and cycle length unchanged",
                "base_per_delivery": {"woodcutter": 18, "ox from quarry": 12, "poleturner spears": 1.5},
                "at_-5": {"woodcutter": 24, "ox": 16, "poleturner": 2.0},
                "exactness": "exact: poleturner -1/-2/-3 cumulative sequences matched floor(k*1.5*m) at every delivery "
                             "(15 deliveries each); ox -1..-5 per-load means 12.75/13.5/14.4(est)/15.1/16 vs 12.8/13.6/14.4/15.2/16",
                "seed": "-5 on seed 7 = seed 1181 delivery for delivery",
                "held_out": "poleturner -4 and -2 predicted 28 and 25 spears in 15 cycles: measured 28 and 25",
                "bad_things_location": "workers never walked to the bad things (none visited in any negative run)",
            },
            "positive_fear": {
                "rule": "after a delivery the worker sometimes takes a break: he walks to the good things, stands at them "
                        "(about 300-420 ticks per stop, several stops; more stops at higher fear) and then walks back to work; "
                        "goods per delivery unchanged",
                "break_probability_per_cycle": {
                    "poleturner": {"1": "2/10", "3": "4/6", "5": "4/4"},
                    "ox": {"1": "2/6", "2": "3/5", "3": "4/4", "4": "4/4", "5": "4/4"},
                    "woodcutter": "took a break after its first delivery at every level 1..5 (1-2 cycles seen)",
                },
                "woodcutter_break_extra_ticks_vs_F0_statues_10_tiles_from_stockpile": {"1": 730, "2": 1510, "3": 1990, "4": 2570, "5": 3220},
                "mean_cycle_extension_with_break_far_statues": {"poleturner (~35 tiles)": 2385, "ox (~50 tiles)": {"1": 1100, "2": 1127, "3": 1135, "4": 1295, "5": 1470}},
                "location": "the break is a walk to the good things: statues by the woodcutter's trees cost far less than far "
                            "ones (fear_breaks.py hut3 vs far3); same for the ox",
                "type": "3 gardens = 3 statues exactly; 3 maypoles nearly (different footprint)",
                "seed": "+3 on seed 7 differs from seed 1181 by a few hundred ticks: breaks have a random part",
            },
            "data": work_table(),
        },
        "other_effects": {"tax": "bribe payments identical at fear -5, 0, +5 (8 gold/month for 10 people at tax 1)"},
        "tax_bribes": {
            "rule": "levels 0/1/2 give +7/+5/+3 and cost 1.0/0.8/0.6 gold per person per month while gold > 0; with 0 gold "
                    "any bribe acts as no taxes (+1, no cost)",
            "lab_artifact": "a fresh game has tax_committed (block+0x950) = 0 while the effective level (block+0x2AB8) is 3; "
                            "committing level 0 then is a no-op, so the effective level stays 3 (+1, free). Set any other level "
                            "first (e.g. `tax 1` then `tax 0`, or 4 then 0): then 0 gives +7 and costs 1.0/person/month.",
            "data": D("fear_tax0.json"),
        },
        "religion": {
            "cathedral": "does bless: with 8 woodcutters its priest walked to their trees and blessed 3 of 32 by tick 8000 "
                         "(9%, same as a chapel there). In the idle town (24 peasants at the campfire, cathedral at (229,333)) "
                         "its priest went to the keep door (200,330) and back and blessed nobody, while a chapel's priest "
                         "(at 217,347) blessed the campfire idlers. Cause not settled (site or building).",
            "scaling": "not measured",
        },
    }
    print(save("fear", out))
