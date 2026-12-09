# Economy data the agent exposes: rates, events, the campfire, good and bad things, plan detail

Stronghold Crusader 1.1, Aw-Lub 3k deathmatch (benchmark preset and seed), player 1. 800 ticks = 1
month. Agent branch `econ-data` of shc-bridge (modules `econ.rs`, `people.rs`, `events.rs`,
`why.rs`; small hooks in `schedule.rs`, `actions.rs`, `server.rs`, `ledger.rs`, `works.rs`).
Scripts: `mech/econ_*.py` (`econ_lib.py` loads a build and plays games). Everything here is a count,
a rate, a state or a reason: nothing ranks options.

## What is exposed

| snapshot option | contents |
|---|---|
| `economy` | `now` (people, rations, food, food_months_x10, eaten_month, ale_month, drink_month, ale_coverage, tax_level, tax_rate, tax_last, idle); `popularity` (`now`, `month_ago`, `three_months_ago`: the report's lines; `exact` 0..10000; `change_last_month`); `months`: one row per month start, columns `tick people popularity eaten ale_to_inns drink_used tax idle ale_coverage food tax_pts crowding fear religion ale_pts total`; `inns`: `[x, y, drink now, drink used, drink carried in]` |
| `prices` | `[good, name, buy price for 5, sell price for 5]`, read from the game's price table (0xD81B0C) |
| `taxes` | `levels`: `[level, popularity points a month, gold a month per 10 people]`; `broke`: points of a bribe level with no gold |
| `campfire` | `idle`, `longest` (ticks), `waited` {count, mean, max, total}, `histogram` [[upper edge, n]...] (edges 200..12800, then null), `left` (peasants gone from town), `jobs_filled` {count, mean, max, total}, `open` [[kind, x, y, open jobs, opened at]...] |
| `things` | `fear` {good_things, bad_things, people, things_per_fear_level, fear_level, popularity_points, work_speed}; `buildings` rows `kind x y looks going_good at_good going_bad at_bad breaks break_ticks`; `visits` `[work kind, x, y, thing kind, thing x, thing y, looks, breaks]`; `on_break` |
| `events` | `scripted` (events in the map's list), `pending`, `log` `[tick, event, action, trigger, month, year]`, `list` `[month, year, trigger, action, done]` |
| `timeline` | rows `type kind x y ordered placed stands assigned arrived delivered gone` for every building the plan placed (0 = not yet) |

Waits (`queue wait WHAT [below|up|down|still] N`, and rule conditions), all integers:

| wait | value |
|---|---|
| `food_months` | months of food left at the rations and people now, x10 (0..9999; 9999 = nobody eats, also before the first tick) |
| `eaten_month`, `eaten_last` | food eaten this month so far / last month |
| `ale_month`, `ale_last` | ale taken from the stockpile to the inns |
| `drink_month` | inn drink used this month (160 = one ale) |
| `tax_last` | gold the last tax day paid (negative: bribes paid out) |
| `tax_rate` | gold a month at the level and people now (rule below) |
| `popularity_exact` | the real popularity, 1/100 points (0..10000) |
| `popularity_change` | its change over the last month, 1/100 points |
| `events` | map events run so far |
| `idle_longest` | ticks the longest-waiting jobless peasant has stood at the campfire |
| `on_break` | workers walking to or standing at a good or bad thing at the last look |
| `jobs_filled`, `peasants_hired` | counts so far |

Result lines of the plan: a refusal has `"why": {"code": ...}` beside the unchanged `error`
(codes: cannot_afford, placement, missed, no_marketplace, no_building, not_yours, delete_refused,
delete_other, tax_kept, rations_kept, not_offline, that_is_you, other). `cannot_afford` adds `kind`,
`cost` {good: n} and `short` {good: n} (cost less the stores at the refusal); `placement` adds the
game's `reason` (0 = no message: ground taken or unsuitable) and `text`. A wait's reply and a rule's
firing line have `saw` plus `first` (the value when its turn came / when its cool-down ended),
`min` and `max` (while it held), from the looks it already makes.

## How each number is found, and how it was checked

**Market prices (1).** Read from the table the market uses. `mech/econ_town.py food`: the table at
tick 450 and at 800, after 8 trades (wood, iron, bread, both ways), was identical; trade.md had the
same over hundreds of trades. Prices are fixed.

**Eating (2).** Food eaten = the ledger's "used" of bread, cheese, meat and apples (falls of the
granary not caused by a trade). Measured in one town of 25 people, three months per level: 2, 4, 6,
8 a month at rations 1..4 and 0 at rations 0, i.e. 0.08 / 0.16 / 0.24 / 0.32 per person a month,
exactly food.md's rule. `food_months` uses that rule: food x 125 / (rations x people).

**Ale (3).** Ale to the inns = the ledger's "used" of ale; drink per inn = the inn's +0x2C4, every 8
ticks (falls = drunk, rises = carried in). One inn, 25 people, 20 ale bought: 22-23 drink a month
(1 per ~36 ticks, as work_states.md), one ale carried in every 1-3 months, coverage 100.

**Tax (4).** The month's payment = the ledger's gold made less gold used on the pay tick (t % 800 = 0)
against the tick before. `econ_town.py tax`, 24 people, one level a month: paid 13 (people rising
15..24), 19, 24, 28, 33, 38, 43, 48 for levels 4..11 and -24, -19, -14 for bribes 0, 1, 2:
population.md's rule (0.6..2.0 and 1.0/0.8/0.6 a person). The popularity points are read from the
game's own code (the scribe's report at 0x446880, in 1/25 points): 7, 5, 3, 1, -2, -4, -6, -8, -12,
-16, -20, -24, and +1 for a bribe with no gold; the report's tax line matched them every month. The
gold column is the measured rule (no table of it was found in memory; it is in code not located).

**Popularity (5).** At every month start the report's lines and the real popularity (block +0x990)
are kept; "a month ago" is the latest month start at least 800 ticks back. In the tax game the
popularity fell 200, 400... a month exactly as the lines' total.

**Events (6).** In 1.1 the scribe's events (plague, bandits, lions, wolves, rabbits, drought,
blights, fair, jester, wedding, invasion...) are the map's script: a list in the object at 0xD1B550
(length +0x5AC, records of 0xE4 from +0x5B0: month, year, trigger, done +0x5BC, action +0x5C4),
run by the event step 0x4AF330 that the tick step calls (0x454C14); its 31 actions are the jump
table at 0x4B26C8 and play Random_Events1..13.wav. **Aw-Lub's list is empty (`scripted` 0)**, so
with the trainer's map no scripted event can happen. The logger was tested by poking a one-event
list and its done flag: it logged it at the tick (then the poke was undone). Fire: no random fire
exists outside that list; a building's burning state was not located (nothing in the trainer's games
can light one: no troops during the no-rush). Wolves/lions as units would be map-placed; none
were seen on Aw-Lub.

**Campfire (7).** A look every 8 ticks at the player's units. Found (`mech/econ_re.py`, 4-tick
snapshots): when a job takes a peasant, the game first sets his workplace (+0x658) while he is still
kind 1 at the campfire; about 30 ticks later his kind becomes the trade, then he walks. The unit
record stays the same. So a peasant's wait = first look as a jobless peasant until the look that
finds a workplace. The building's worker count (+0x1AE) rises at the same moment (assignment, not
arrival). Job wait = from the building's first sighting (the plan's placing tick) or the loss of a
worker until the count rises. WQ town: 5 peasants hired, mean 300 ticks, max 392; jobs filled after
150 (woodcutter) to 354 ticks. In the benchmark start 24 idle peasants is the cap (population.md).

**Good and bad things (8).** units.md found no "on a break" field, and the target field (+0x5F6)
indeed keeps the store during a break. What marks it: **task step +0x580 = 121 while walking to a
good thing** (woodcutter and ox alike), and the tile it walks to (+0x388/+0x38A) is next to the
thing; standing there the step is 10 (woodcutter) or 7 (ox). The agent counts a look as `going`
when the worker walks with step 121 to a tile next to a good/bad thing (the map's building-id tiles,
0xFBB5E8 + 0x2029B0, i16), and `at` when it then stands next to one. `mech/econ_things.py`, WQ town
to 20,000 ticks:

| town | fear | woodcutter breaks / ticks | ox breaks / ticks | wood made | stone made |
|---|---|---|---|---|---|
| none | 0 | 0 | 0 | 54 | 96 |
| 3 statues 10 tiles from the stockpile | +3 | 2 / 3704 | 6 / 3624 | 36 | 72 |
| 3 gibbets there | -3 | 0 | 0 | 64 | 115 |
| 3 statues at (200..208,200) (central arena, ~130 tiles away) | +3 | 2 / 6160 (770 looks walking, 0 standing) | 2 / 4016 | 36 | 60 |

Bad things draw nobody (as fear.md). Far good things are still visited: fewer breaks but longer, and
the workers spent the break walking (the arena spot was reachable; no unreachable spot was found to
test, so whether an unreachable good thing still costs a walk is not known). The quarry's masons
(kind 7) never took a break.

**Plan detail (9).** `mech/econ_plan.py`: a granary placed twice gave `placement`, reason 7
"Needs to be placed adjacent to the granary."; a third cathedral refused after the queue's patience
gave `cannot_afford`, cost gold 1000, short gold 565; a delete of nothing `no_building`; waits
`tax_last 1` (first 0, min 0, max 10, saw 10), `idle_longest 2000`; the rule fired twice with its
values. Timeline: `stands` 2 ticks after `placed`; `assigned` as above; `arrived` = the first look
with the worker standing next to the building's tiles (woodcutter at (266,266): assigned 296,
arrived 2112, first wood 6296); `delivered` = works.rs's first delivery (0 for buildings that deliver
through another, e.g. the quarry: its ox has it).

## Same games, same speed

With none of the new waits a plan plays as before: the trainer's econ2 and ztest2 champions played 3-4
times each on both windows with the build before (b7596a8) and this one: same gold/people, same
traces, same checkpoints, and the goods/buildings/units fingerprints identical in every play; only
the `raw` column varied, within each build alike (the known unrelated issue). Time per 24,000-tick
game (econ2 champion, `evaluator.Window.play`, 7 plays per build over both windows): 6.85 s before,
6.90 s with this build: within the spread of either (6.3-7.7).

## Not known

- Fire and disease outside the map's event list; a building's burning state was not found.
- The tax gold table in memory (the rule is measured; the points are read from code).
- Whether an unreachable good thing changes breaks (no unreachable spot found to place one).
- Break step numbers for workers other than woodcutter and ox (the walk step 121 is assumed common).
- Peasant waits are to 8 ticks; `arrived` needs the worker standing next to the building's tiles.
