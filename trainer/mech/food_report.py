"""food_report: write atlas/mechanics/food.json from the experiment files (via food_analyse.main())
plus the facts read directly off the runs (kinds, workers, capacities, popularity factors).
Usage: python3 mech/food_report.py
"""
import sys, os, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from mech.lab import save
from mech.food_analyse import main as analyse

A = analyse()
ticks_per_month = 800

doc = {
 "area": "food",
 "units": {"time": "game ticks (800 = 1 month)", "distance": "tiles, Chebyshev max(|dx|,|dy|) (diagonal steps cost the same as straight ones)",
           "rates": "goods per 1,000 ticks unless stated"},
 "how_measured": "offline 3k deathmatch on Aw-Lub, player 1, lab.game via mech/food_common.play; starting goods other than wood/gold zeroed "
                 "(clean_start) so stores show only what the tested buildings make; one building under test per game; snapshots every 10 ticks. "
                 "Seeds 1181, 7 and 99 gave identical results for every case tried (dairy, orchard, wheat, hops): the farm/food mechanics showed no randomness.",
 "walking": {"ticks_per_tile": 16, "metric": "Chebyshev (diagonal step = 16 ticks too)", "certainty": "measured on a farmer's tile-by-tile track (food_track.py): 14 tiles in 220 ticks, 18 diagonal tiles in 290 ticks",
             "note": "a cycle with a round trip of D tiles costs about 2*16*D = 32*D ticks; dairy, brewery and orchard first deliveries match 32 and 16 per tile exactly"},
 "buildings": {
  "wheat_farm": {"type": 70, "kind": 30, "size": 9, "cost": {"wood": 15}, "workers": 1, "worker_unit_kind": 11, "store": "stockpile", "good": "wheat"},
  "hops_farm": {"type": 71, "kind": 31, "size": 9, "cost": {"wood": 15}, "workers": 1, "worker_unit_kind": 12, "store": "stockpile", "good": "hops"},
  "apple_orchard": {"type": 72, "kind": 32, "size": 11, "cost": {"wood": 5}, "workers": 1, "worker_unit_kind": 13, "store": "granary", "good": "apples"},
  "dairy_farm": {"type": 73, "kind": 33, "size": 10, "cost": {"wood": 10}, "workers": 1, "worker_unit_kind": 14, "store": "granary", "good": "cheese"},
  "hunters_post": {"type": 78, "kind": 7, "size": 3, "cost": {"wood": 5}, "workers": 1, "worker_unit_kind": 6, "store": "granary", "good": "meat"},
  "mill": {"type": 74, "kind": 34, "size": 3, "cost": {"wood": 20}, "workers": 3, "worker_unit_kind": 15, "in": "wheat (stockpile)", "out": "flour (stockpile)"},
  "bakery": {"type": 75, "kind": 17, "size": 4, "cost": {"wood": 10}, "workers": 1, "worker_unit_kind": 16, "in": "flour (stockpile)", "out": "bread (granary)"},
  "brewery": {"type": 76, "kind": 18, "size": 4, "cost": {"wood": 10}, "workers": 1, "worker_unit_kind": 17, "in": "hops (stockpile)", "out": "ale (stockpile)"},
  "inn": {"type": 92, "kind": 22, "size": 5, "cost": {"wood": 20, "gold": 100}, "workers": "unit kind 36 always (1 per inn); a kind-35 unit (1 per inn) appears only once the inn has ale", "in": "ale (stockpile)"},
  "granary": {"type": 80, "kind": 19, "size": 4, "cost": {"wood": 5}},
  "note_type_57": "type 57 (size 3) builds kind 50, not a food building"
 },
 "farm_placement": {
  "rule": "types 70-73 need oasis (check reason 22 'Farms must be placed on an oasis'). Near player 1 the oasis is 12 separate 11x11 patches, one tile apart, "
          "each holding exactly one farm of any type. A build anchor is the patch's top-left tile plus 0..(11-size) in x and y: orchard (11) only the corner, "
          "dairy (10) 2x2 anchors, wheat/hops (9) 3x3 anchors. The building record's x,y is the anchor.",
  "patch_corners": [[163, 351], [175, 351], [187, 351], [199, 351], [211, 351], [223, 351], [175, 363], [187, 363], [199, 363], [211, 363], [187, 375], [199, 375]],
  "other_oasis": "a whole-map scan with step 8 found no other placeable farm tile; finer scans were only done for x 150-260, y 335-390",
  "script": "food_sites.py (writes mech/food_sites.json)", "certainty": "exact (game's own check)"
 },
 "farms": {
  "dairy_farm": {
   "per_trip": "cheese 4 and 5 alternately (mean 4.5)",
   "cycle_ticks": "1382 + 32*D", "D": "Chebyshev from (farm anchor + 5, +5) to (granary anchor + 1, +1)",
   "first_delivery_after_placing": "4690 + 16*D",
   "rate_per_1000": "4500 / (1382 + 32*D)",
   "holdout_cycle": A["dairy_cycle"], "holdout_first": A["dairy_first"],
   "certainty": "exact (fit on D=9,29,49; 7 held-out distances 8..69 predicted within 1 tick; first delivery within 4 ticks)",
   "path_note": "a granary whose path bends round the stockpile (granary at (212,316) from farm (199,351)) gives a longer cycle than the Chebyshev D predicts (2663 vs 2630): D is the walked path length when there are obstacles"
  },
  "apple_orchard": {
   "per_trip": "apples 4 and 5 alternately (mean 4.5)",
   "first_delivery_after_placing": "1460 + 16*D", "holdout_first": A["orchard_first"],
   "D": "Chebyshev from (orchard anchor + 5, +5) to (granary anchor + 1, +1)",
   "behaviour": "the farmer waits at the hut (anchor + (1,3)) until trees carry fruit, then picks 4 trees (about 90 ticks each), walks to the granary and back. "
                "Fruit comes on a clock, so output is a step function of distance, not linear.",
   "table_D_goods_trips_meaninterval_first": A["orchard_table"],
   "rate_per_1000_by_D": {"D 9..14": 4.4, "D 17": "transition (2.5)", "D 19..59": 2.15, "D 69..79": 1.5},
   "anomaly": "granary at (166,347) (D=8, touching the patch's north edge) gave no apples at all in 15,000 ticks: probably blocks the hut's door",
   "certainty": "measured (deterministic); the ripening clock itself is not modelled; steps at D~16 and D~60-69"
  },
  "wheat_farm": {
   "per_trip": 2, "cycle_ticks": "403 + 27.8*D (all 8 sites); fit on row-351 sites only: 375 + 28.8*D",
   "D": "Chebyshev from (farm anchor + 4, +4) to the stockpile tile the farmer used, (209,327)",
   "first_delivery_after_placing": "about 6000 at D=28; 6544 at D=42; 6814 at D=52 (table)",
   "rate_per_1000": "2000 / (403 + 27.8*D)",
   "behaviour": "plants for ~5,000 ticks after placing, then each trip harvests 1-4 field tiles (~70 ticks each, varies trip to trip) and carries 2 wheat: single trips vary +-130 ticks around the mean",
   "holdout": A["wheat_cycle"], "table_label_D_meancycle_first_pertrip": A["wheat_table"],
   "certainty": "measured within ~3% (held-out row-375 sites)"
  },
  "hops_farm": {
   "per_trip": 3, "cycle_ticks": "930 + 29.6*D (all sites); fit on row 351 only: 1055 + 25.4*D",
   "D": "as wheat", "first_delivery_after_placing": "about 7224 at D=28; 7634 at D=42; 8424 at D=52",
   "rate_per_1000": "3000 / (930 + 29.6*D)",
   "holdout": A["hops_cycle"], "table_label_D_meancycle_first_pertrip": A["hops_table"],
   "note": "successive intervals grow slowly within a run (1690, 1740, 1810 at D=28): the worked part of the field moves",
   "certainty": "measured within ~5% (held-out row-375 sites under-predicted by 111 ticks)"
  },
  "hunters_post": {"result": "no meat in 14,000 ticks at (215,340); the worker (unit kind 6) stands idle. The unit list shows no animals at all, so nothing to hunt near player 1",
                   "certainty": "observed once; not measurable here"},
  "seasons": "none seen: dairy, wheat and hops cycles are constant over 15,000 ticks (18 months); the orchard has a fruit clock, not a season",
  "stores_full": "wheat and hops farmers stop (and nothing is pending) while the stockpile has no room; an orchard farmer delivering to a full granary (250) delivered nothing in 12,000 ticks"
 },
 "processing": {
  "mill": {
   "per_cycle": "each of 3 millers carries 1 wheat in and 1 flour out (1 wheat -> 1 flour)",
   "mill_limit": "at most 1 flour per ~311 ticks (3.2 per 1000): reached when the stockpile is ~5 tiles away",
   "miller_cycle": "about 558 + 35.3*D ticks (D = Chebyshev from mill anchor to the nearest stockpile tile; fit D=17,41)",
   "rate_per_1000": "3000 / max(933, 558 + 35.3*D)",
   "table_D_millercycle_firstflour": A["mill_table"], "holdout": A["mill_cycle"],
   "first_flour_after_placing": "1124 at D=5, 2034 at D=17, 2604 at D=29, 3334 at D=41",
   "certainty": "measured; walk-limited rule within 3% (held-out D=29)"
  },
  "bakery": {
   "per_cycle": "1 flour -> 8 bread (unloaded as 2,2,2,2 or 1,2,2,2,1 within 40 ticks)",
   "cycle_ticks": "2418 + 47.9*D with the granary next to the bakery (D = bakery anchor to the stockpile, as mill)",
   "rate_per_1000": "8000 / (2418 + 47.9*D)",
   "first_bread_after_placing": "about 3430 at D=5 (flour taken at +1194, bread 2240 ticks later)",
   "granary_distance": "bakery at D=5 from the stockpile: granary touching -> cycle 2657; granary 13 tiles south -> 2945; granary at (242,340) -> 3640",
   "table_D_cycle": A["bakery_table"], "holdout": A["bakery_cycle"],
   "certainty": "exact for stockpile distance (2 held-out distances within 4 ticks); granary distance only 3 points"
  },
  "brewery": {
   "per_cycle": "1 hops -> ale 1 and 2 alternately (mean 1.5)",
   "cycle_ticks": "2980 + 32*D (D = brewery anchor to the stockpile)",
   "rate_per_1000_ale": "1500 / (2980 + 32*D)",
   "table_D_cycle": A["brewery_table"], "holdout": A["brewery_cycle"],
   "certainty": "cycle exact (held-out D=17 within 7 ticks); the 1.5 mean is from 4 cycles (1,2,1,2)"
  },
  "inn": {
   "ale_use": "about 1 ale per 2,700 ticks per inn (0.3 per inn per month) with 25-27 people, plus 1-2 ale taken when the inn opens; did not change with 1, 2 or 3 inns per inn",
   "popularity": "factor 'ale' = +8 with ale_coverage 100 for 1, 2 and 3 inns serving 25-27 people; 0 without ale or without an inn",
   "coverage_vs_people": "not measured: these games never got above 26-27 people even with housing 146 (the population cap is not housing here)",
   "certainty": "measured over 11,000 ticks (3-13 ale used): +-20%"
  },
  "chain_ratios": {
   "bakeries_per_mill": "a mill near the stockpile makes 3.2 flour/1000; a bakery near it uses 1 flour per 2657 ticks (0.376/1000): one mill feeds about 8.5 bakeries",
   "wheat_farms_per_mill": "a wheat farm at D=28 makes 1.69 wheat/1000; one mill can grind 3.2: about 1.9 wheat farms per mill",
   "bread_per_wheat": 8,
   "people_fed": "one wheat farm (D=28) -> 13.5 bread/1000 -> about 68 people at normal rations, needing 4.5 bakeries",
   "held_out_chain": "wheat farm (211,351) + mill (218,322) + bakery (222,322) + granary (222,327) in one game: wheat at 6610 and 7820 (as alone), "
                     "bakery took its first flour at 8600 and bread arrived 10820-10860 (rule: +2240 -> 10840). The game stalled at 11770 so later cycles were not seen."
  }
 },
 "granary": {
  "capacity": 250, "rule": "250 food units per granary, all food types together (1 granary with bread+apples+cheese held 84+83+83); each extra granary adds 250 (2 -> 500, 3 -> 750)",
  "placement": "every granary after the first must touch an existing granary (check reason 7 'Needs to be placed adjacent to the granary'); one placed 1 tick after the first was refused, 100 ticks later accepted",
  "when_full": "goods on their way stay pending; a farmer bringing food to a full granary does not deliver (orchard: 0 apples in 12,000 ticks)",
  "starting_bread": "the start's 200 bread arrive at 1 per 4 ticks into each granary that exists",
  "script": "food_granary.py", "certainty": "exact"
 },
 "consumption": {
  "rule": "one food unit is taken from the granaries every 5000 / (f * P) ticks, f = 0, 0.5, 1, 1.5, 2 for rations 0..4, P = people",
  "per_person_per_month": {"none": 0, "half": 0.08, "normal": 0.16, "extra": 0.24, "double": 0.32},
  "timing": "continuous through the month (one unit at a time at that interval), not at month boundaries",
  "order": "round robin over the food types in store: cheese, meat, apples, bread, cheese, ... (types in store run down equally)",
  "measured_ticks_per_food": A["eat"],
  "accuracy": "P * ticks-per-food = 5011-5020 (normal), 10007-10011 (half), 3336-3341 (extra), 2510-2520 (double): the rule's 5000 is 0.2-0.4% low",
  "rations_0": "nothing is eaten; with factor total -7 (no food) the 24 people stayed until tick 8370, then left at shrinking gaps (670, 550, 450, 400, 330, ... ticks); with half rations (total -3) nobody left by 12,000. Same with rations 2 and an empty granary. (The hidden popularity value drifts with the factor total; see the population area.)",
  "script": "food_eat.py", "certainty": "exact to 0.4%"
 },
 "popularity_food": {
  "rule": "popularity factor 'food' = R + (types - 1), R = -8 none / -4 half / 0 normal / +4 extra / +8 double; types = food types in the granary. Empty granary: -8 whatever the rations.",
  "observed": {"normal,1 type": 0, "normal,2": 1, "normal,3": 2, "normal,4": 3, "double,4": 11, "half,1": -4, "extra,1": 4, "double,1": 8, "none": -8},
  "other": "'tax' factor read +1 throughout (the start's tax level 0); 'total' = sum of factors",
  "script": "food_eat.py", "certainty": "exact (read from the game's popularity factors)"
 },
 "stockpile_note": "Not this area, but it decides whether wheat/hops/flour/ale flow: the start's 4 stockpile tiles are full once the starting goods arrive (stone, iron, pitch, hops, wheat stay pending and wheat/hops farmers stop). "
                   "Each `build 52` next to the stockpile adds 4 tiles (e.g. at (209,325), (204,330)). With those 12 tiles and ~100 wood, a single good stopped arriving at 128.",
 "lab_issues": "This window's game stalled (ticks stop advancing; the agent still answers, the process uses CPU) in many games between ticks 9,000 and 24,000, "
               "independent of snapshots, seed, norush, families and speed. mech/food_common.play detects it and keeps the partial run. Games were kept to <=15,000 ticks.",
 "scripts": ["food_sites.py", "food_farms.py", "food_track.py", "food_eat.py", "food_granary.py", "food_process.py", "food_analyse.py", "food_report.py", "food_common.py"]
}

if __name__ == "__main__":
    print(save("food", doc))
