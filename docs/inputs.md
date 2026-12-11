# The inputs, by name

What the econ9 player is shown at every decision: 1,137 numbers, listed here as the agent names them (group, how many, and the keys they run over). What each means and how it was measured is in [econ9-plan.md](econ9-plan.md) and the mechanics notes under `trainer/atlas/mechanics/`; the code is `bridge/shc-agent/src/policy/` (`core.rs`, `info.rs`, `v9.rs`) and `bridge/shc-agent/src/stages.rs`. econ8 saw 1,004; its list is in this file's history. This page is generated from a run's `spec.json`.

A key after a colon is a building type's number, a good's name, a landmark, or a level.

| Group | Count | Keys |
|---|---|---|
| `tick` | 1 |  |
| `gold` | 1 |  |
| `people` | 1 |  |
| `housing` | 1 |  |
| `popularity` | 1 |  |
| `pop_food` | 1 |  |
| `pop_tax` | 1 |  |
| `pop_crowding` | 1 |  |
| `pop_fear` | 1 |  |
| `pop_religion` | 1 |  |
| `pop_ale` | 1 |  |
| `tax` | 1 |  |
| `rations` | 1 |  |
| `jobs` | 1 |  |
| `jobs_open` | 1 |  |
| `stock` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `asleep` | 24 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 330, 342 |
| `staffed` | 24 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 330, 342 |
| `walking` | 26 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `walk_gap` | 17 | 50, 51, 55, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92 |
| `anchor` | 12 | keep, stockpile, granary, trees, stone, iron, last, high, trees2, trees3, stone2, iron2 |
| `dist` | 12 | keep, stockpile, granary, trees, stone, iron, last, high, trees2, trees3, stone2, iron2 |
| `free10` | 12 | keep, stockpile, granary, trees, stone, iron, last, high, trees2, trees3, stone2, iron2 |
| `free40` | 12 | keep, stockpile, granary, trees, stone, iron, last, high, trees2, trees3, stone2, iron2 |
| `trees20` | 2 | stockpile, hut |
| `trees40` | 2 | stockpile, hut |
| `stone_home` | 1 |  |
| `iron_home` | 1 |  |
| `farm_home` | 1 |  |
| `workers` | 1 |  |
| `walking_now` | 1 |  |
| `on_break` | 1 |  |
| `arrived_win` | 1 |  |
| `left_win` | 1 |  |
| `lost_win` | 1 |  |
| `people_change_win` | 1 |  |
| `gold_change_win` | 1 |  |
| `lost` | 24 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 330, 342 |
| `unstaffed` | 24 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 330, 342 |
| `built_log` | 31 | 50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `own10` | 5 | high, trees2, trees3, stone2, iron2 |
| `gap` | 1 | now |
| `layout` | 3 | boxed, free, unreached |
| `walk` | 16 | keep:stockpile, keep:granary, stockpile:stockpile, stockpile:granary, granary:stockpile, granary:granary, trees:stockpile, trees:granary, stone:stockpile, st... |
| `wealth` | 1 | goods |
| `made` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `used` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `bought` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `sold` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `food_made_win` | 1 |  |
| `food_eaten_win` | 1 |  |
| `food_net_win` | 1 |  |
| `gold_tax_win` | 1 |  |
| `gold_bribe_win` | 1 |  |
| `gold_sold_win` | 1 |  |
| `gold_spent_buy_win` | 1 |  |
| `gold_spent_build_win` | 1 |  |
| `sites` | 6 | 56, 70, 71, 72, 73, 90 |
| `sites_used` | 6 | 56, 70, 71, 72, 73, 90 |
| `trees_reach` | 1 |  |
| `trees_change_win` | 1 |  |
| `taxgold` | 11 | 0, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11 |
| `ratpop` | 4 | 1, 2, 3, 4 |
| `ratmonths` | 4 | 1, 2, 3, 4 |
| `pop_target` | 1 |  |
| `pop_step` | 1 |  |
| `move1` | 12 | build, tax, rations, market buy, market sell, sleep, gap, ago, delete, make, side, reach |
| `move2` | 12 | build, tax, rations, market buy, market sell, sleep, gap, ago, delete, make, side, reach |
| `move3` | 12 | build, tax, rations, market buy, market sell, sleep, gap, ago, delete, make, side, reach |
| `move4` | 12 | build, tax, rations, market buy, market sell, sleep, gap, ago, delete, make, side, reach |
| `since_build` | 1 |  |
| `since_tax` | 1 |  |
| `since_rations` | 1 |  |
| `since_market` | 1 |  |
| `since_people_change` | 1 |  |
| `score` | 3 | wealth, wealth_log, now |
| `store_room` | 8 | wood, stone, iron, pitch, hops, wheat, flour, ale |
| `piles_empty` | 1 |  |
| `granary_room` | 1 |  |
| `armory_room` | 1 |  |
| `dropped` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `initial_pending` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `sell_lot` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `working` | 8 | 50, 74, 75, 76, 82, 83, 84, 85 |
| `rate` | 16 | 50, 51, 55, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90 |
| `since_delivery` | 16 | 50, 51, 55, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90 |
| `not_yet` | 16 | 50, 51, 55, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90 |
| `youngest` | 24 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 330, 342 |
| `crop` | 2 | 70, 71 |
| `growing` | 2 | 70, 71 |
| `arrive_room` | 1 |  |
| `room_by_jobs` | 1 |  |
| `arrive_rate` | 1 |  |
| `pop_to_band` | 1 |  |
| `to_tax_day` | 1 |  |
| `to_pop_step` | 1 |  |
| `horizon` | 10 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9 |
| `religion_cover` | 1 |  |
| `religion_to_step` | 1 |  |
| `inn_drink` | 1 |  |
| `fear_good` | 1 |  |
| `fear_bad` | 1 |  |
| `fear_div` | 1 |  |
| `animals` | 1 |  |
| `food_kinds` | 1 |  |
| `pop_raw` | 1 |  |
| `gold_lin` | 1 |  |
| `food_left` | 1 |  |
| `jobs_asleep` | 1 |  |
| `headroom` | 1 |  |
| `idle_longest_log` | 1 |  |
| `own10_log` | 11 | keep, stockpile, granary, trees, stone, iron, last, trees2, trees3, stone2, iron2 |
| `can` | 31 | 50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `short` | 30 | 50, 51, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `canmove` | 5 | build, market buy, market sell, sleep, delete |
| `room` | 11 | keep, stockpile, granary, trees, stone, iron, last, trees2, trees3, stone2, iron2 |
| `fit` | 44 | keep:2, keep:5, keep:9, keep:13, stockpile:2, stockpile:5, stockpile:9, stockpile:13, granary:2, granary:5, granary:9, granary:13, trees:2, trees:5, trees:9,... |
| `makes` | 6 | 50:bows, 50:crossbows, 82:spears, 82:pikes, 83:swords, 83:maces |
| `side` | 5 | any, north, east, south, west |
| `reach` | 19 | near, mid, far, keep:stockpile, keep:granary, stockpile:stockpile, stockpile:granary, granary:stockpile, granary:granary, trees:stockpile, trees:granary, sto... |
| `under_stone` | 31 | 50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `under_iron` | 31 | 50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `under_farm` | 31 | 50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `ale_cover` | 1 |  |
| `ale_to_step` | 1 |  |
| `inns_all` | 1 |  |
| `inns_serving` | 1 |  |
| `inns_dry` | 1 |  |
| `inn_drink_serving` | 1 |  |
| `inn_drink_least` | 1 |  |
| `walk_none` | 17 | 50, 51, 55, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92 |
| `peasants_ready` | 1 |  |
| `peasants_coming` | 1 |  |
| `peasants_taken` | 1 |  |
| `to_staffing` | 1 |  |
| `jobs_stuck` | 1 |  |
| `cut_off` | 24 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 330, 342 |
| `walk_gap_max` | 17 | 50, 51, 55, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92 |
| `oldest_delivery` | 16 | 50, 51, 55, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90 |
| `unstaffed_oldest` | 24 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 330, 342 |
| `arrival_counter` | 1 |  |
| `tax_accrued` | 1 |  |
| `bribe_accrued` | 1 |  |
| `tax_in_force` | 1 |  |
| `logs_at_huts` | 1 |  |
| `pieces_at_huts` | 1 |  |
| `blocks_at_quarries` | 1 |  |
| `blocks_to_tethers` | 1 |  |
| `blocks_at_tethers` | 1 |  |
| `iron_at_mines` | 1 |  |
| `in_hands` | 10 | wood, stone_loads, iron, wheat, hops, apples, cheese, bread, ale, weapons |
| `phase_fetch` | 8 | 74, 75, 76, 50, 82, 83, 84, 85 |
| `phase_work` | 8 | 74, 75, 76, 50, 82, 83, 84, 85 |
| `phase_hold` | 8 | 74, 75, 76, 50, 82, 83, 84, 85 |
| `phase_deliver` | 8 | 74, 75, 76, 50, 82, 83, 84, 85 |
| `phase_idle` | 8 | 74, 75, 76, 50, 82, 83, 84, 85 |
| `job_second` | 3 | 50, 82, 83 |
| `ordered_second` | 3 | 50, 82, 83 |
| `jobs_before` | 24 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 330, 342 |
| `jobs_same` | 24 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 330, 342 |
