# Trade: market, weapon workshops, delete, sleep

Measured in window 15136 with the lab (Aw-Lub, 3k deathmatch, seed 1181). Data: `trade.json`
(written by `mech/trade_write.py`). Scripts: `mech/trade_*.py`. All test towns use
`mech/trade_setup.py`: 8 more stockpile piles, a marketplace at (212,334), a granary at (200,316) and an armory at
(212,316), built at tick 1000. Starting stone, pitch, iron, wheat, hops and ale are zeroed so they do not fill the stockpile.

Note on games: most runs below used the old default `ai=False`. Those games end by themselves somewhere
between tick 2,000 and 17,000. Every run used here finished its plan, so its numbers are valid. Two
long runs that stalled were thrown away and run again.

**How sure:** *exact* means repeatable to the tick, or a whole-number rule with no exceptions. *Measured*
means one run, a deterministic game, read from 50-tick snapshots unless stated. Run counts are given for each fact.

## 1. Market (type 77, kind 26, 5 wood, no worker)

| good | id | buy 5 | sell 5 | buy/unit | sell/unit | store |
|---|---|---|---|---|---|---|
| wood | 2 | 20 | 5 | 4 | 1 | stockpile |
| hops | 3 | 75 | 40 | 15 | 8 | stockpile |
| stone | 4 | 70 | 35 | 14 | 7 | stockpile |
| iron | 6 | 225 | 115 | 45 | 23 | stockpile |
| pitch | 7 | 100 | 50 | 20 | 10 | stockpile |
| wheat | 9 | 115 | 40 | 23 | 8 | stockpile |
| flour | 16 | 160 | 50 | 32 | 10 | stockpile |
| ale | 14 | 100 | 50 | 20 | 10 | stockpile |
| bread / cheese / meat / apples | 10-13 | 40 | 20 | 8 | 4 | granary |
| bows | 17 | 155 | 75 | 31 | 15 | armory |
| crossbows | 18 | 290 | 150 | 58 | 30 | armory |
| spears | 19 | 100 | 50 | 20 | 10 | armory |
| pikes | 20 | 180 | 90 | 36 | 18 | armory |
| maces / swords | 21/22 | 290 | 150 | 58 | 30 | armory |
| leather armor | 23 | 125 | 60 | 25 | 12 | armory |
| metal armor | 24 | 290 | 150 | 58 | 30 | armory |

- **Prices never change (exact).** `prices` gave the same table before and after hundreds of trades, from tick 400 to 3,100.
  The gold paid or received per unit is exactly price/5. For example, 2 wood sold for 2 gold, 5 iron for 115, 6 spears for 60.
- **Buying:** 5 units a lot. `market buy GOOD N` buys N lots (1..50) in the same tick. The goods are **in the store on the next tick**.
  They skip the starting-goods pending queue.
- **Selling:** the lot size depends on how much you hold at that moment. With 200 or more held, a lot is 50; with 100 or more, 20;
  with 50 or more, 10; with 5 or more, 5; below 5, everything you hold. Selling with 0 held does nothing. This is exact, from two runs
  that sold wood from 576 down to 0 one lot per tick.
  Selling food from the granary and weapons from the armory follows the same rules (bread, bows and iron were tested).
- **Usable 2 ticks after it is built** (exact, 3 runs). If you build at T, a trade at T+1 fails with "no marketplace" and T+2 works.
  After `delete`, trading still works at T+1 and fails at T+2.
- **No worker, and the marketplace does not have to be reachable.** A marketplace at (250,250), about 70 tiles away, traded the same.
  No new unit appeared when a marketplace was built.
- **No limits found:** 40 trades in 40 consecutive ticks, 12 lots in one command and 2 commands in one tick all went through.
- **A buy fails silently and takes no gold** when:
  - your gold is below one lot's price (no partial lots; the lots of the same command before that point go through);
  - the store has no room for the good;
  - there is no granary (for food) or armory (for weapons).
- **Store capacity:** each armory holds 50 weapons in total (exact, 1 and 2 armories). Each granary holds 250 food in total (exact, 1 and 2 granaries).
  The starting stockpile (4 piles) filled at 150 wood and refused a third kind of good. With 8 more piles it held 576 wood.
  Pile rules belong to the storage area.

## 2. Weapon workshops

Short-distance layout: the workshop record at (216,322); the worker fetched wood from the pile at about (207,330)
and delivered to the armory door at about (214,320). Each product was run once, to tick 16,000 (5 to 11 cycles).

| product | workshop (type/kind) | cmd 33 good | inputs per cycle | cycle ticks | items per 1000 ticks | inputs per item |
|---|---|---|---|---|---|---|
| bows (default) | fletcher 50/12 | 17 | 2 wood (2 trips) | ~2210 (2100 rising to 2400) | 0.708 | 1.333 |
| crossbows | fletcher 50/12 | 18 | 3 wood (3 trips) | ~2790 (2550 rising to 3000) | 0.522 | 2.0 |
| spears (default) | poleturner 82/14 | 19 | 1 wood | 1215 ±50 | 1.23 | 0.667 |
| pikes | poleturner 82/14 | 20 | 2 wood | ~2170 (2000-2350) | 0.727 | 1.333 |
| maces | blacksmith 83/13 | 21 | 1 iron | 1712 ±50 | 0.921 | 0.667 |
| swords (default) | blacksmith 83/13 | 22 | 1 iron | 1893 ±50 | 0.789 | 0.667 |
| metal armor | armorer 84/15 | 24 | 1 iron | 1420 ±50 | 1.12 | 0.667 |

- **Items per cycle: 1, 2, 1, 2...** Every product alternates between delivering 1 and 2 items to the armory per input cycle,
  so 1.5 items per cycle on average. This held for all 7 products. The items are real: 6 spears sold for 60 gold.
  So the rule "inputs per item = inputs per cycle / 1.5" is exact over every cycle measured.
- **What a cycle is** (traced for the fletcher at 10-tick resolution):
  1. The worker fetches inputs one unit per trip from the stockpile.
  2. It works in the workshop: **640 ±10 ticks** for bows, the same in 4 of 4 cycles.
  3. It walks the item(s) to the armory, then back to the workshop.

  Walking is about **23-24 ticks per tile**.
- **Workers:** one per workshop, taken from the peasants at the campfire. The worker leaves the campfire 230-250 ticks after the build.
  The first item reaches the armory 2,300 to 3,200 ticks after the build.
  Worker unit kinds: fletcher 4, blacksmith 19. Poleturner and armorer are 18 or 20 (not told apart).
- **Distance (spears, 4 positions, 1 run each):** cycle ≈ **943 + 21.8 × (D_stock + D_armory)** ticks. D is the Chebyshev distance
  in tiles from the workshop record to the wood pile (207,330) plus to the armory (~214,320). The points were
  (216,322) 1210, (230,300) 1880, (250,280) 2833 and (200,360) 2667; the residuals are 27, -153, -72 and 198.
  A fit on 3 points predicts the 4th at 2379 against 2667 measured (-11%). This is **approximate (±12%)**: the real path, and
  which pile the worker picks, are not modelled. Cycles also grew slowly as the nearest wood pile emptied (bows: 2100 → 2400).
- **Switching production:** player command 33 with params `[record id, GOOD_ID, stamp]`. GOOD_ID is the product's market
  good id (table above). Other values (0, 1, 2, 3) are accepted, but the workshop then takes inputs and made nothing in 3,900 ticks.
  **The stamp is not reproducible between games:** the same plan gave 299835 in one game and 299355 in another.
  Read it from `buildings` in the same game. A wrong stamp returns ok and does nothing.
  `mech/trade_trace.switch_game` does this: it slows the game to speed 20 at the switch tick, reads the stamp, and plans the command.
  Switching in the middle of a cycle was not measured.
- **Tanner** = type 85, kind 16 (10 wood, 100 gold). Its production was **not measured**: it needs cows from a dairy farm, and
  farm types 70/71 were refused near the keep ("Farms must be placed on an oasis").

## 3. Profit per item (sell price minus inputs), short distance

"Inputs bought" uses wood at 4 and iron at 45 per unit from the market. "Own inputs" uses the price you would get by selling
the inputs instead (wood 1, iron 23).

| product | sell/item | profit/item, inputs bought | per 1000 ticks | profit/item, own inputs | per 1000 ticks | gross sales per 1000 |
|---|---|---|---|---|---|---|
| bows | 15 | 9.67 | 6.85 | 13.67 | 9.68 | 10.62 |
| crossbows | 30 | 22.0 | 11.48 | 28.0 | 14.62 | 15.66 |
| spears | 10 | 7.33 | 9.02 | 9.33 | 11.48 | 12.30 |
| pikes | 18 | 12.67 | 9.21 | 16.67 | 12.12 | 13.09 |
| maces | 30 | 0.0 | 0.0 | 14.67 | 13.51 | 27.63 |
| swords | 30 | 0.0 | 0.0 | 14.67 | 11.57 | 23.67 |
| metal armor | 30 | 0.0 | 0.0 | 14.67 | 16.43 | 33.60 |

With iron bought at the market, iron weapons break exactly even (2/3 × 45 = 30). Not counted in the table: the workshop's build
cost (100-200 gold plus wood), the worker (one peasant), and the 2,300-3,200 ticks before the first item.
A 10-minute game is 24,000 ticks.

## 4. Delete and sleep

- **Delete** (exact, 1 run per kind): you get back floor(cost/2) of each cost, credited on the next tick.

  | building | refund |
  |---|---|
  | fletcher | 10 wood, 50 gold |
  | poleturner | 5 wood, 50 gold |
  | blacksmith | 10 wood, 100 gold |
  | armorer | 10 wood, 50 gold |
  | marketplace, granary, armory | 2 wood each |

  **Goods inside are lost:** deleting the only granary removed its 197 bread. An armory holding weapons was not tested.
  The fletcher's and blacksmith's workers turned back into peasants (kind 1) within 3 ticks. The poleturner's and armorer's
  workers, who were walking at the time, had not changed after 3 ticks (not followed further).
- **Sleep** (`sleep 12 on` at 4000, `off` at 8000; fletcher; 1 run against a control):
  - While asleep, production stops: no wood is taken and no bows are made.
  - Within 250 ticks the worker is gone from worker kind 4. The population count stays at 10.
  - On wake, the worker is back near the campfire (202,332) within 250 ticks and takes its first wood 950 ticks after `off`.
    The interrupted cycle then finished normally (2 bows).
  - Not measured: the inn and its ale use while asleep; how fast the worker leaves at finer than 250-tick resolution.

## 5. Other gold seen in a peaceful game

- Selling starting goods. The 3k start brings 200 bread into the granary (4 gold each, so 800 gold, but people eat it) and about 150 wood (1 each).
- Delete refunds: half of a building's gold cost.
- Taxes: not my area.
- Nothing else that makes gold was found.

## Unknown or uncertain

- The workshop distance rule is only ±12%. It needs the real path length and the pile the worker chooses.
- The work time inside the workshop was measured only for bows (640 ticks). For the other products it is implied by the cycle time minus walking.
- Each product was measured from one seed. The 1,2,1,2 pattern held every time, so seed spread was not tried.
- Tanner, leather armor, and switching production in the middle of a cycle were not measured.
