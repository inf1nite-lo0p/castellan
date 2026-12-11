# The inputs, by name

What the econ8 player is shown at every decision: 1004 numbers, listed here as the agent names them (group, how many, and their names or the keys they run over). What each means, its scale and where it is read from: the agent's own help (`shc agent PID help`, the `policy ...` lines) and the comments in `bridge/shc-agent/src/policy/core.rs`, `info.rs` and `detail.rs`. This page is generated from a run's `spec.json`.

A key after a colon is a building type's number, a good's name, a landmark, or a level.

| Group | Count | Names or keys |
|---|---|---|
| `tick` | 1 |  |
| `gold` | 1 |  |
| `people` | 1 |  |
| `housing` | 1 |  |
| `idle` | 1 |  |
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
| `asleep` | 26 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `staffed` | 26 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `walking` | 26 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `walk` | 42 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342, keep:stockpile, keep:granary, stockpile:stockpile, stockpile:granary, granary:stockpile, granary:granary, trees:stockpile, trees:granary, stone:stockpile, stone:granary, iron:stockpile, iron:granary, last:stockpile, last:granary, high:stockpile, high:granary |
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
| `lost` | 26 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `unstaffed` | 26 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `built_log` | 31 | 50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `own10` | 5 | high, trees2, trees3, stone2, iron2 |
| `gap` | 1 |  |
| `layout` | 3 | boxed, free, unreached |
| `wealth` | 1 |  |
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
| `taxpop` | 12 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11 |
| `taxgold` | 12 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11 |
| `ratpop` | 5 | 0, 1, 2, 3, 4 |
| `ratmonths` | 5 | 0, 1, 2, 3, 4 |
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
| `score` | 4 | people, wealth, wealth_log, now |
| `store_room` | 8 | wood, stone, iron, pitch, hops, wheat, flour, ale |
| `piles_empty` | 1 |  |
| `granary_room` | 1 |  |
| `armory_room` | 1 |  |
| `dropped` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `pending` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `at_sites` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `sell_lot` | 20 | wood, stone, iron, pitch, hops, wheat, flour, bread, cheese, meat, apples, ale, bows, crossbows, spears, pikes, maces, swords, leather_armor, metal_armor |
| `working` | 8 | 50, 74, 75, 76, 82, 83, 84, 85 |
| `starved` | 8 | 50, 74, 75, 76, 82, 83, 84, 85 |
| `rate` | 26 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `since_delivery` | 26 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `not_yet` | 26 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `youngest` | 26 | 50, 51, 55, 56, 70, 71, 72, 73, 74, 75, 76, 78, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `crop` | 2 | 70, 71 |
| `growing` | 2 | 70, 71 |
| `arrive_room` | 1 |  |
| `room_by_jobs` | 1 |  |
| `arrive_rate` | 1 |  |
| `pop_to_band` | 1 |  |
| `to_tax_day` | 1 |  |
| `to_pop_step` | 1 |  |
| `to_job_fill` | 1 |  |
| `time_left` | 1 |  |
| `phase` | 10 | 0, 1, 2, 3, 4, 5, 6, 7, 8, 9 |
| `religion_cover` | 1 |  |
| `religion_to_step` | 1 |  |
| `ale_cover` | 1 |  |
| `ale_to_step` | 1 |  |
| `inns_dry` | 1 |  |
| `inn_drink` | 1 |  |
| `fear_good` | 1 |  |
| `fear_bad` | 1 |  |
| `fear_div` | 1 |  |
| `animals` | 1 |  |
| `food_kinds` | 1 |  |
| `norush_left` | 1 |  |
| `pop_raw` | 1 |  |
| `gold_lin` | 1 |  |
| `food_left` | 1 |  |
| `jobs_asleep` | 1 |  |
| `headroom` | 1 |  |
| `idle_longest_log` | 1 |  |
| `own10_log` | 11 | keep, stockpile, granary, trees, stone, iron, last, trees2, trees3, stone2, iron2 |
| `can` | 31 | 50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `short` | 31 | 50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `canmove` | 11 | build, tax, rations, market buy, market sell, sleep, gap, delete, make, side, reach |
| `room` | 11 | keep, stockpile, granary, trees, stone, iron, last, trees2, trees3, stone2, iron2 |
| `fit` | 44 | keep:2, keep:5, keep:9, keep:13, stockpile:2, stockpile:5, stockpile:9, stockpile:13, granary:2, granary:5, granary:9, granary:13, trees:2, trees:5, trees:9, trees:13, stone:2, stone:5, stone:9, stone:13, iron:2, iron:5, iron:9, iron:13, last:2, last:5, last:9, last:13, trees2:2, trees2:5, trees2:9, trees2:13, trees3:2, trees3:5, trees3:9, trees3:13, stone2:2, stone2:5, stone2:9, stone2:13, iron2:2, iron2:5, iron2:9, iron2:13 |
| `makes` | 6 | 50:bows, 50:crossbows, 82:spears, 82:pikes, 83:swords, 83:maces |
| `side` | 5 | any, north, east, south, west |
| `reach` | 3 | near, mid, far |
| `under_stone` | 31 | 50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `under_iron` | 31 | 50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |
| `under_farm` | 31 | 50, 51, 52, 54, 55, 56, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 81, 82, 83, 84, 85, 90, 92, 93, 95, 96, 97, 301, 324, 330, 342 |

## Not in econ8 yet: `policy jobs` (52 inputs)

Per workplace type, `ahead:T` (the open jobs the game fills before a new one of its kind) and `unfilled:T` (how many of those the waiting peasants cannot fill). The order of kinds is measured: see `trainer/atlas/mechanics/raw_materials.md`, "Which empty job gets the next peasant".

## The moves

768 moves. Their kinds: build (374), market (200), delete (93), sleep (66), tax (12), make (6), rations (5), side (5), gap (3), reach (3), nothing (1).
