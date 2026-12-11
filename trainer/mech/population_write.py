"""Writes atlas/mechanics/population.json (the facts measured by mech/population_*.py)."""
import sys, math
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parents[1]))
from mech.lab import save  # noqa
from mech.population_model import RATE  # noqa

bands = []
for b, r in enumerate(RATE):
    lo, hi = 5 * b, min(100, 5 * b + 4.99)
    bands.append({"band": b, "popularity": [lo, hi], "counter_per_tick": r,
                  "ticks_per_arrival" if r > 0 else "ticks_per_departure": math.ceil(1000 / abs(r)),
                  "people_per_100_ticks": round(100 * r / 1000, 3)})

data = {
    "area": "population",
    "game": "Stronghold Crusader 1.1, Aw-Lub 3k deathmatch lab (mech/lab.py), player 1; ticks: 800 = 1 month",
    "popularity": {
        "where": {"value": "i32 at player block + 0x990, in 1/100 points (10000 = 100)",
                  "player_block": "0xD60000 + player * 0x39F4 (player 1: 0xD639F4, so popularity at 0xD64384)",
                  "lagged_copy": "block + 0xCE4 (0xD646D8) holds the value before the last step (200 ticks behind)",
                  "state.popularity": "block + 0xD74 is a display copy; it stays 0 in lab games (no panel drawn)"},
        "start": 100,
        "rule": "every tick t with t % 200 == 0, if people > 0: P = clamp(P + 25 * total, 0, 10000) [P in 1/100 points]; "
                "total = sum of the scribe's factors (points per month) as they are at tick t. So P moves total/4 points per 200 ticks = total points per month.",
        "limits": [0, 100],
        "update_ticks": "t % 200 == 0 (verified per tick at 2000)",
        "lag": "a factor change at tick t moves P at the next multiple of 200",
        "evidence": "population_schedule.py, population_clamp.py, population_arrivals3.py (pop_track); every per-tick reconstruction used below matched",
        "certainty": "exact",
    },
    "factors": {
        "food_rations": {"0_none": -8, "1_half": -4, "2_normal": 0, "3_extra": 4, "4_double": 8,
                         "no_granary_or_empty": -8,
                         "variety_bonus": {"kinds_in_granary": {"1": 0, "2": 1, "3": 2, "4": 3}, "applies": "only at rations >= normal (half: still -4)"},
                         "evidence": "population_rations.py", "certainty": "exact"},
        "tax": {"by_level": {"0": 1, "1": 5, "2": 3, "3": 1, "4": -2, "5": -4, "6": -6, "7": -8, "8": -12, "9": -16, "10": -20, "11": -24},
                "note_level_0": "in lab games `tax 0` (and the untouched start, which also reads tax 0) gives +1 and costs nothing; the game's own table "
                                "(scribe code) has +7 and 1.0 gold/person for a generous bribe 'when there is gold' - probably it tests the shown gold "
                                "(block+0xD78), which is 0 in lab games. Use levels 1-2 for bribes here.",
                "evidence": "population_tax_sweep.py", "certainty": "exact (level 0: measured +1, cause uncertain)"},
        "crowding": {"rule": "pct = 100 * people / housing; pct <= 100: 0; else -2 * min(5, ceil((pct - 100) / 20))",
                     "measured": {"110": -2, "120": -2, "130": -4, "140": -4, "150": -6, "160": -6, "170": -8, "180": -8, "190": -10, "200": -10, "240": -10},
                     "note": "people only exceed housing when hovels are deleted; nobody leaves because of crowding itself",
                     "evidence": "population_crowding.py", "certainty": "exact at the measured points; boundaries between them (e.g. 121%) inferred"},
        "religion": {"coverage_thresholds": {"25": 2, "50": 4, "75": 6, "95": 8}, "church_bonus": 1, "cathedral_bonus": 2,
                     "measured": "chapel: 29%->+2, 45%->+2, 50%->+4, 66%->+4; church: +1 at once, 33%->+3; cathedral: +2 at once",
                     "coverage_field": "block + 0x2B70 (percent), block + 0x2B6C = people not blessed; coverage = blessed / 24 with 24 peasants + 1 priest (the priest is not counted)",
                     "evidence": "population_religion.py, population_religion_curve.py", "certainty": "thresholds 25/50 measured; 75/95 from the game's scribe code (bridge notes), not reached"},
        "ale": {"rule": "coverage = min(100, inns_serving * 3000 / people) %; 25/50/75/100 -> +2/+4/+6/+8",
                "measured": "1 inn, 25 people: 100% -> +8; 1 inn, 31 people: 96% -> +6",
                "evidence": "population_inn.py", "certainty": "two points measured; thresholds from the scribe code"},
        "fear": "(good things - bad things) / (people/16 + 1), clamped -5..5 (bridge notes; not measured here)",
    },
    "arrivals_departures": {
        "rule": "a per-player counter C changes every tick by RATE[band], band = floor(P / 5) with P in points (0..20). "
                "C >= 1000: if there is room, one peasant arrives (spawns that tick at the keep door (200,331), counted in people the next tick) and C = 0; "
                "if no room, C stays at 1000 (the next peasant comes as soon as there is room). "
                "C <= -1000: if people > 4, the oldest peasant leaves (removed instantly, people drops 33 ticks after C reached -1000) and C = 0; "
                "else C stays at -1000. Room = people < min(housing, jobs + 24).",
        "rate_per_band": bands,
        "no_arrivals_below": 50,
        "departures_from": "P < 50 (bands 0-9); slowest 0.05 people/100 ticks at 40-49, fastest 0.4/100 ticks at 0-4",
        "min_people": 4,
        "idle_cap": "24 idle peasants (kind 1) at the campfire; people stop at jobs + 24 (measured: 0 jobs -> 24, 4 -> 28, 10 -> 34)",
        "new_peasant": "spawns at the keep door (200,331), stands there ~200 ticks, reaches the campfire (198..203, 333..337) ~225 ticks after spawning",
        "job_assignment": "idle peasants are sent to empty jobs at ticks t % 200 == 130 (seen 330, 530, 730); a building placed 50 ticks before is served, one placed 10 ticks before waits for the next one; a peasant still walking in from the keep is not taken",
        "validation": "population_model.py: 5 games (2 held out, 1 with a slow fall through bands 8-9), AI on and off: 121 of 121 people changes predicted within 1 tick; population_cashin.py: 43 of 43",
        "evidence": "population_arrivals3.py (bands 10-20, held popularity), population_departures.py / population_departures2.py (bands 0-9), population_model.py",
        "certainty": "exact (bands 6 and 7 and 8/9 rates each confirmed by steady-state intervals or by the held-out fall)",
    },
    "housing": {"keep": 10, "hovel_type_54": 8, "hovel_effect": "housing rises at placement (no build time)",
                "other": "no other housing type found among placeable types (kind 2 'House' exists in costs but no type built it)",
                "evidence": "population_arrivals.py / population_crowding.py", "certainty": "exact"},
    "taxes": {
        "gold_per_person_per_month": {"0": "0 in lab (see factors.tax.note_level_0)", "1": -0.8, "2": -0.6, "3": 0, "4": 0.6, "5": 0.8, "6": 1.0,
                                      "7": 1.2, "8": 1.4, "9": 1.6, "10": 1.8, "11": 2.0},
        "when": "at ticks t % 800 == 0 (month start); the 1600 payment lands on tick 1600",
        "rule": "r10 = tenths of gold per person (6,8,10,..,20; bribes 8,6 cost). At each of the month's 4 ticks t % 200 == 0 "
                "(t = m-600, m-400, m-200, m; m = the pay tick) add floor(people(t) * r10 / 4) tenths; pay floor(sum / 10) gold (bribes: the same amount is taken). "
                "The fraction is dropped, not carried. The level used is the level at each sample.",
        "depends_on": "people at the 4 quarter ticks of the month (not the count at payment, not a per-tick average)",
        "validation": "population_tax_check.py + population_tax_accrual.py: 116 of 116 payments exact (levels 1,2,4-11, 10-24 people)",
        "evidence": "population_tax_sweep.py, population_tax_people.py, population_tax_accrual.py, population_tax_check.py",
        "certainty": "exact; the per-quarter level when the tax changes mid-month is assumed, not tested",
    },
    "religion": {
        "types": {"chapel": {"type": 95, "kind": 36, "size": 6, "gold": 250}, "church": {"type": 96, "kind": 37, "size": 9, "gold": 500},
                  "cathedral": {"type": 97, "kind": 38, "size": 13, "gold": 1000}},
        "priests": "1 priest (unit kind 33) per building, taken from the idle peasants (people +1 job)",
        "coverage_growth": "chapel at (217,347), 24 peasants: 8% @2000, 16% @2500, 29% @4000, 33% @5000, 45% @6000, 50% @7000, 58% @8000, 66% from ~9000 on and still 66% at 17500 (16 of 24 blessed): about 2.5 blessings per 1000 ticks, then a ceiling for one priest",
        "church_growth": "same site: 0 @2000, 16% @4000, 33% @6000-8000, 45% @10000",
        "cathedral": "+2 flat at once; its priest walks to the keep and back but coverage stayed 0 for 10,000 ticks at two sites (unexplained)",
        "certainty": "coverage curves measured once per building (one site, deterministic seed); how coverage scales with more people not measured",
    },
    "inn": {"type": 92, "kind": 22, "gold": 100, "wood": 20,
            "measured": "built at 400 with 20 ale bought at a marketplace: +8 from tick 1400 (25 people), +6 at 31 people; ale in the stockpile fell ~3 in 3,500 ticks",
            "note": "`pending 1 ale N` did not deliver ale here: the start's stockpile is full (stone 150 also stays pending); buy ale at a marketplace instead",
            "evidence": "population_inn.py", "certainty": "factor measured; ale use rate rough"},
    "families": {"measured": "with families on (plan `families on` at tick 1; `lab.game(families=True)` alone does not undo an earlier `families off` in the same window): 4 hovels gave 4 women (kind 63, 1 per hovel) and 8 children (kind 64, 2 per hovel) by tick 2000",
                 "effects": "none on people count, housing, bread used, food factor or tax paid (identical to the families-off game for 6000 ticks)",
                 "evidence": "population_families.py", "certainty": "exact for this town"},
    "cash_in": {"rule": "use the arrivals/departures rule: from P = 100 with a full town (C at 1000), tax 11 + rations 0 (total -32/month, P -8 per 200 ticks) "
                        "gives the first departure ~2,580 ticks later, then 1 person per 250 ticks (0.4 per 100 ticks) once P = 0; people stop at 4",
                "measured": {"switch_tick": 2401, "people_24_until": 4983, "then_one_per_ticks": 250,
                             "monthly": [{"tick": t, "people": n, "tax_paid": g} for t, n, g, _ in
                                         [(3200, 24, 48, -32), (4000, 24, 48, -32), (4800, 24, 48, -32), (5600, 21, 44, -32), (6400, 18, 38, -32),
                                          (7200, 15, 31, -32), (8000, 11, 25, -32), (8800, 8, 19, -32), (9600, 5, 12, -32)]]},
                "departures_per_100_ticks_by_popularity": {f"{5*b}-{5*b+4}": abs(RATE[b]) / 10 for b in range(10)},
                "evidence": "population_cashin.py (43/43 people changes predicted)", "certainty": "exact"},
    "other_build_types": {
        "57": {"kind": 50, "name": "Tunnel Entrance", "popularity": "none"},
        "59": {"kind": 52, "name": "Signpost", "popularity": "none"},
        "190": {"kind": 80, "name": "unnamed ('80')", "gold": 150, "popularity": "none"},
        "191": {"kind": 81, "name": "unnamed ('81')", "gold": 150, "popularity": "none"},
        "192": {"kind": 82, "name": "unnamed ('82')", "gold": 150, "popularity": "none"},
        "193": {"kind": 83, "name": "unnamed ('83')", "gold": 150, "popularity": "none"},
        "194": {"kind": 84, "name": "unnamed ('84')", "gold": 5, "popularity": "none"},
        "210": {"kind": 86, "name": "unnamed ('86')", "gold": 50, "popularity": "none"},
        "211": {"kind": 87, "name": "unnamed ('87')", "gold": 50, "popularity": "none"},
        "note": "names from text group 78 ('This was a ...'); gold from `costs`; none changed any factor (good/bad things stayed 0) 1,200 ticks after placement",
        "evidence": "population_types.py",
    },
    "lab_notes": ["lab games with the Sultan's AI off end by themselves between ~2,000 and ~17,000 ticks (stats screen); lab.py now defaults to ai=True; "
                  "population_lib.rgame restarts a frozen game",
                  "snapshots cannot carry raw memory; popularity is reconstructed per tick from the factor snapshots (exact)"],
}
print(save("population", data))
