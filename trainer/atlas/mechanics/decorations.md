# Good things and bad things: cost, footprint, delete, and whether one kind is as good as another

Stronghold Crusader 1.1, Aw-Lub 3k deathmatch lab (`mech/lab.py`), player 1, seed 1181, measured
2026-12-10 on agent 5a5e148. Scripts are in `mech/` of the shc folder: `deco_costs.py`,
`deco_same.py`, `deco_work.py` and `deco_big.py`. Raw results are in `mech/data/deco_*.json`. This note
adds to fear.md (the counters, the level formula, the effects) and corrects two points in it, marked
**correction**.

**Short answer: interchangeable, yes.**

- Every good thing adds exactly +1 to one counter, and every bad thing +1 to the other, whatever
  the kind, size or price.
- The level, the popularity line and the work-speed field depend only on (good − bad) and the
  people. Good and bad cancel one for one.
- The cheapest good thing that can be deleted is the dancing bear (20 gold, 5x5). The cheapest
  small one is the maypole (25 gold, 3x3).
- The cheapest bad thing is 40 gold: the cesspit, dungeon and dunking stool, all 5x5. The cheapest
  2x2 bad things are the gallows and gibbet (50).
- Ponds are not good things: they count nothing, are free, and cannot be deleted.

## 1. Cost, footprint, delete, refund (exact; `deco_costs.py`)

**Method.**
- Gold 20,000, wood 500 and stone 200 were sent at ticks 2-4. One build every 40 ticks from tick
  6000, once all goods had arrived.
- **Cost** = the fall in stock + goods on their way, from 1 tick before to 2 ticks after the build.
- **Tiles** = map tiles carrying the record's id (the `map` command's building layer).
- **Deletable** = `deletecheck ID`.
- **Refund**: the same game again, then `deleteof TYPE newest` for each thing, newest first, and the
  rise in stock + goods on their way.
- No other goods moved in any of these windows.

| item | build types | kind | gold | other | tiles | delete tool | refund | counts as |
|---|---|---|---|---|---|---|---|---|
| garden, small | 160-165 | 66 | 30 | – | 2x2 | yes | 15 | good +1 |
| garden, middle | 166-168 | 66 | 30 | – | 3x3 | yes | 15 | good +1 |
| garden, large | 169-171 | 66 | 30 | – | 4x4 | yes | 15 | good +1 |
| maypole | 175 | 65 | 25 | – | 3x3 | yes | 12 | good +1 |
| statue | 313-317 | 100 | 30 | – | 2x2 | yes | 15 | good +1 |
| shrine | 318-321 | 101 | 30 | – | 2x2 | yes | 15 | good +1 |
| shrine | 322 | 101 | 30 | – | 1 tile (see below) | yes | 15 | good +1 |
| dancing bear | 324 | 103 | 20 | – | 5x5 | yes | 10 | good +1 |
| gallows | 176 | 62 | 50 | – | 2x2 | yes | 25 | bad +1 |
| stocks | 177 | 63 | 45 | – | 3x3 | yes | 22 | bad +1 |
| cesspit | 301-304 | 91 | 40 | – | 5x5 | yes | 20 | bad +1 |
| burning stake | 305 | 92 | 45 | – | 3x3 | yes | 22 | bad +1 |
| gibbet | 306 | 93 | 50 | – | 2x2 | yes | 25 | bad +1 |
| dungeon | 307 | 94 | 40 | – | 5x5 | yes | 20 | bad +1 |
| stretching rack | 308 | 95 | 45 | – | 3x3 | yes | 22 | bad +1 |
| chopping block | 310 | 97 | 45 | – | 3x3 | yes | 22 | bad +1 |
| dunking stool | 311 | 98 | 40 | – | 5x5 | yes | 20 | bad +1 |
| pond | 325, 326 | 104 | **0** | – | 5x5 | **no** (refused on every tile) | – | nothing |
| pond | 327, 328 | 104 | **0** | – | 6x6 | **no** | – | nothing |
| dog cage | 312 | 99 | 100 | 10 wood | 3x3 | yes | 50 gold, 0 wood | nothing |
| well | 330 | 27 | 30 | – | 3x3 | yes | 15 | nothing |

**Notes on the table**
- **Not placeable anywhere:** types 309 (the flogging rack's slot, kind 96, 50 gold in the table),
  323 and 329. `check` refused every spot tried. Type 180 found no spot either (fear.md: refused as
  "cannot afford").
- **Refund** is half the gold, rounded down (25 → 12, 45 → 22). The dog cage's 10 wood did not come
  back. Deleting a thing takes its +1 off its counter on the same tick.
- **Shrine 322** covered one map tile, where 318-321 cover 2x2. This was seen once, at (278,270);
  whether 322 is a one-tile shrine was not checked further.
- **Ponds:**
  - The delete tool refuses them. `deletecheck` hovering every tile of an 8x8 box round two ponds
    found 0 of 64 deletable (dropped-picks work, 5a5e148), so it is the kind, not the tile.
  - The game's cost table has 0 for kind 104 and the build took nothing. **"Pond cost 0" is true,
    not a gap.**
- **Correction to fear.md §1 (garden cost):** the earlier `fear_types2` gold of 20 / 29 / 24 / 49
  was low because the 20,000 starting gold was still arriving (19,600 at tick 1000). Measured with
  all gold in, every cost equals the game's table.
- **A real gap in our `costs` command:** it lists kinds 0-100 only (`building_kinds = 101` in
  addresses.rs). The game's table (`0x1BD62AC`, 20 bytes a kind) goes on:

  | kind | name | cost |
  |---|---|---|
  | 101 | shrine | 30 gold |
  | 102 | beehive | 30 gold |
  | 103 | dancing bear | 20 gold |
  | 104 | pond | 0 |
  | 105 | bear cave | 30 gold |

  Kinds 106+ are menu texts. The policy's per-kind costs (why.rs) read the table directly with no
  bound, so the policy's costs are right; only the `costs` reply leaves these kinds out. Beehive and
  bear cave have no placeable type.

## 2. Effect per item: the same for every kind (exact)

### Fear level and popularity (`deco_same.py`)

**Method.** The fear_map town: granary, 6 hovels, 34 woodcutter huts, tax 1, 30,000 gold, people
growing 4 → 58. Each game placed 3 things of **one** type at tick 300, north of the town. Snapshots
every 25 ticks to 8000 (320 each).

**Results.**
- **The 7 good types** (garden 2x2 / 3x3 / 4x4, maypole, statue, shrine, dancing bear) gave
  identical series in every snapshot:
  - people,
  - fear level (+3 at 3-15 people, +1 at 16-48, 0 from 49),
  - work speed,
  - the shown popularity,
  - the popularity report's total line.
- **The 9 bad types** gave identical series in the same way, with −3 / −1 / 0.
- **3 ponds** gave a series identical to the game with nothing.

### Workers' output (`deco_work.py`, poleturner town P of fear.md)

3 things of one type far west, 10 people, so level ±3. Up to tick 12,000:

- **Bad, all 9 types:** the same spear deliveries at the same ticks: 14 spears in 10 deliveries,
  against 12 in 9 with nothing. The bonus per delivery depends on the level only.
- **Good, all 7 types:** the same spears, 6 in 4-5 deliveries.
  - The delivery ticks differ by up to about 220 ticks between types, because a break is a walk to
    the good things (fear.md §4), and a bigger thing at the same origin tile is reached sooner.
  - Ranked by tiles: dancing bear 5x5 first, then the large garden 4x4, then the maypole and
    middle garden 3x3. The four 2x2 types (small garden, statue, shrine) were identical to each
    other.
  - So the level is the same; only the walk depends on where the thing stands and its size.

## 3. Count against people, and good against bad (exact)

**Rule (unchanged from fear.md, now tested to 106 people):**

`fear = clamp(trunc((good − bad) / (people // 16 + 1)), −5, +5)`

- **People** are the count at the last multiple of 200 ticks.
- **Work speed** = 100 − 10·fear.

**Big town test (`deco_big.py`).** 12 hovels, and 100 woodcutter huts placed one every 60 ticks as
the wood arrives. People grew to 106 (divisor 7). Three games: 20 statues; 20 gibbets; 14 statues +
3 gibbets.

- **All 1,179 snapshots** from tick 400 on matched both the level and the work speed. For example,
  20 statues gave +5 up to 63 people (capped), +4 at 64-79, +3 at 80-95 and +2 at 96-111.
- **Our reported divisor runs ahead:** the agent's `things_per_fear_level` uses the people *now*,
  not at the last multiple of 200. So for up to 200 ticks after people cross a multiple of 16 it is
  one ahead of the divisor the game used. The level itself is the game's own field.

**Cancelling (`deco_same.py`).**
- 3 small gardens + 3 gibbets and 3 maypoles + 3 stocks gave series identical to the game with
  nothing in every snapshot: level 0, the same people, the same popularity.
- 3 dancing bears + 3 cesspits gave the same level, work speed and popularity lines throughout. One
  peasant arrived about 250 ticks later (4875-5125), most likely because the six 5x5 things changed
  a walking path. That is a placement effect, not a counting one.
- 3 statues + 1 gallows behaved as +2; 1 shrine + 3 dungeons as −2.
- **Good and bad cancel one for one.** Only the net count matters, whatever the kinds.

## Not measured

- Whether workers also walk to a *bad* thing placed on their path. Only far ones were tested, and
  workers ignored them.
- Whether a pond draws breaks. It does not change the level.
- Why shrine type 322 covered one tile.
