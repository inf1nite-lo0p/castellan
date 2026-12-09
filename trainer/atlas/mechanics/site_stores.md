# What raw-material buildings hold: quarry, ox tether, iron mine, woodcutter's hut

Measured in windows 600, 28172 and 28068 with `mech/site_*.py`: Aw-Lub, 3k deathmatch, seed 1181,
player 1, starting goods other than wood (60 or 100) and bread removed. Method: the game is run flat
out to a tick, then slowed to speed 20-200 and the whole 0x32C-byte record of each watched building
and the whole 0x490-byte record of each worker unit are read every 1-16 ticks (`site_watch.py`). The
data is in the scratch folder as `site_*.pkl` (re-made by the commands below).

Building records: `0x1A49AD8 + id*0x32C`. Unit records: `0x177F5A8 + id*0x490`. Offsets below are
inside the record. "Exact" means it matched every event seen; "seen" means a few cases only.

## A per-good amount array in every building record (exact)

Every building record holds an array of amounts indexed by good, at **+0x134 + 4·good** (32-bit,
small values). Goods seen: **1 = logs** (unsawn, only in the woodcutter's hut), **2 = wood**, **4 =
stone**, **6 = iron**. So wood is at +0x13C, stone at +0x144, iron at +0x14C, logs at +0x138.

The known stockpile fields (+0x198 amount, +0x19C capacity, +0x1A0 good) also appear in producers,
but in a producer **+0x198 is not kept up to date** when a worker takes goods away (in the hut and the
iron mine it stays at its last value). Read the per-good slot, not +0x198, for producers.

## Quarry (building kind 20) and its stone pile (kind 21)

Placing a quarry creates **two records**: the quarry (kind 20) and its stone pile (kind 21), two tiles
east (quarry at 171,331 -> pile at 178,333; quarry at 171,339 -> pile at 178,341).

| Where | Offset | Type | Meaning | How sure |
|---|---|---|---|---|
| quarry | +0x1A6 | i16 | id of its stone-pile record | exact: 19->20 and 21->22 in the two-quarry game |
| quarry | +0x1B2, +0x1B4, +0x1B6 | i16 | unit ids of its 3 stonemasons (worker list continues after +0x1B2) | exact (ids 1, 7, 9 = the three kind-7 units) |
| pile | +0x144 (= +0x198) | i32 / i16 | **stone blocks waiting for an ox** (what the player sees stacked by the quarry) | exact |
| pile | +0x19C | i16 | 48 while the pile holds any stone, 0 when empty: the cap | exact |
| pile | +0x1A0 | i16 | 4 (stone) | exact |
| quarry | +0x12C..+0x132 | i16 | the cutting cycle (anim stages; +0x132 drops 1->0 at the tick a block lands on the pile) | seen |

- **The pile goes up by 1 block at a time**, about every 210-260 ticks with 3 masons
  (`site_q0`: 3 at tick 2032 -> 48 at 12723, no ox).
- **Maximum 48 blocks, and the quarry stops when the pile is full.** With no tether the pile reached 48
  at tick 12753 and stayed 48 to tick 22176; the quarry's cutting fields +0x12C..+0x132 did not change
  once in those 9,400 ticks, against a change every 20-60 ticks before (`site_q0long`).
- **A block is not a unit of stone in the store: 8 blocks make one ox load of 12 stone** (see below).
  So a full pile is 48 blocks = 6 ox loads = 72 stone.

## Ox tether (building kind 4) and its ox (unit kind 8)

| Where | Offset | Type | Meaning | How sure |
|---|---|---|---|---|
| tether | +0x1B2 | i16 | unit id of its ox | exact |
| tether | **+0x144** | i32 / i16 | **blocks loaded on its ox this round: 0..8**; back to 0 the tick the ox leaves for the stockpile | exact |

- **How the ox loads:** it waits at its tether and walks to a quarry pile once for each block; each
  fetch takes 1 block off the pile (+0x144 of the pile -1) and adds 1 to the tether's +0x144. After the
  8th block it walks to the stockpile, where **12 stone** arrive. Verified on every trip seen: 4 trips in
  `site_q1` (stone 12, 24, 36, 48), 8 trips with two tethers (`site_q1t2`), 4 with two quarries
  (`site_q2t2`); the tether counter read 8 before every departure. Found with a memory value search
  (`site_oxload.py`: only one address held 1, 2, 3 ... with the fetches) and then watched live for 3
  more rounds (0..8, then 0). The ox's own unit record holds no such count.
- **A fetch takes about 160 ticks** when blocks are waiting (fetches 6468, 6627, 6787, 6947, 7107 ...).
- **A tether is not tied to one quarry.** With two quarries and two tethers, the ox of the tether at
  (180,335) walked to the pile of quarry A (178,335) most of the time and to quarry B's pile (178,343)
  sometimes; the other ox the other way round (`site_q2t2`, destinations counted per sample). No field
  of the tether or the ox held a quarry or pile id. Two oxen on one quarry share its pile, alternating.

## Iron mine (building kind 5)

| Where | Offset | Type | Meaning | How sure |
|---|---|---|---|---|
| mine | +0x14C | i32 / i16 | **iron waiting at the mine: 0 or 1** | exact for 6 cycles |
| mine | +0x1B2, +0x1B4 | i16 | its 2 workers: kind 31 (stays inside), kind 32 (the carrier) | exact |
| mine | +0x198 / +0x19C / +0x1A0 | i16 | 1 / 48 / 6 (iron) from the first iron on, never updated again | seen |
| mine | +0x12C, +0x12E, +0x130, +0x132 | i16 | the mining cycle (stage counters); +0x132 goes 1 a little before iron appears | seen |

- **One iron "piece" appears every ~1695 ticks** (+0x14C 0->1 at 3493, 5187, 6885, 8577, 10271,
  11968). The carrier (unit kind 32, a worker of the mine) takes it 90-190 ticks later (+0x14C -> 0) and
  walks it to the stockpile.
- **What arrives alternates 1 and 2 iron:** 5 trips gave +1, +2, +1, +2, +1 (`site_mw`, stockpile pile 7).
  Where the half is kept was not found.
- **Whether the mine stops when iron is not taken was not tested** (the carrier always takes it).

## Woodcutter's hut (building kind 3)

| Where | Offset | Type | Meaning | How sure |
|---|---|---|---|---|
| hut | **+0x138** | i32 / i16 | **logs lying at the hut, 0..3**: +1 each time the woodcutter brings a log, -1 when one is sawn | exact (2 cycles) |
| hut | **+0x13C** | i32 / i16 | **sawn wood waiting at the hut, 0..3**: +1 per sawn log; back to 0 when the woodcutter picks it up | exact (2 cycles) |
| hut | +0x3C | i16 | logs sawn this cycle (= +0x13C until pick-up) | exact |
| hut | +0x1A0 | i16 | 1 while logs are the main good, 2 once wood is | seen |
| hut | +0x4C, +0x50 | i16 | ids (29031, 29032 ...) of the log / plank objects drawn at the hut; 0 when none | seen |

- **One cycle, hut (266,266):** the woodcutter carries a log to the door 3 times (+0x138 = 1, 2, 3 at
  ticks 2740, 3036, 3333), saws them one by one (+0x138 down, +0x13C up at 3765, 4198, 4626), picks the
  3 pieces up at 4678 (+0x13C -> 0) and **18 wood** arrive at the stockpile (6170..6256). Second cycle
  the same (logs 8041, 8334, 8631; sawn 9061, 9493, 9928; picked up 9976).
- **The tree is not stored in the hut record.** While chopping, the woodcutter's walk target
  (unit +0x388 x, +0x38A y) is the tile beside the tree, here (269,268), and the door is (267,269).
  No tree or tree-stand id was found in the hut or the unit record.
- The worker's unit field +0x2C8 reads 1 empty-handed, 257 carrying a log, 513 carrying the sawn wood
  (seen; the other study on what units carry owns that).

## Pitch rig

Not measured: no place to build one was found on Aw-Lub near player 1 (`mech/data/scan_91`, see
raw_materials.md).

## Is there a per-building production counter? No (as far as these records go)

`site_counters.py` checked every 16- and 32-bit field of the quarry, its pile, the tethers, the iron mine,
the woodcutter's hut and all their workers (masons, oxen, mine workers, woodcutter) over 8,000-11,000
ticks per run, for fields that never go down and go up 2..60 times. **The only such fields are the
stockpile piles' amounts.** No field in a producer or its workers counts deliveries or goods produced.
Fields that look like counters are timers (+0x290 in buildings), cycle stages that wrap, or a list of
tick stamps at +0x1DC.. (iron mine, tether), groups of 4 consecutive ticks every ~150 ticks, not linked to
deliveries. A bot that wants per-building output must count it itself: watch the stockpile amounts, the
per-good slots above (+0x138/+0x13C hut, +0x144 pile and tether, +0x14C mine) and their drops.

Per-player totals (like the end-of-game statistics) were not searched.

## Scripts

- `site_lib.py`: setup (fresh game, buildings, optional slow-down planned at a tick) and live sampling.
- `site_watch.py PID NAME T0 UNTIL SPEED "build ..." ...`: the record diffs above. Runs used:
  `site_q1` (quarry 171,331 + tether 180,335; 2000..12000), `site_q0` and `site_q0long` (quarry, no
  tether; 2000..14000 and 11000..22000), `site_mw` (iron mine 172,323 + hut 266,266), `site_wc` (hut
  only, its woodcutter included), `site_q1t2` (+ tether 180,340), `site_q2t2` (quarries 171,331 and
  171,339, tethers 180,335 and 185,345; `SITE_WOOD=100 SITE_GAP=150`).
- `site_oxload.py PID`: the memory search that found the tether's load counter.
- `site_counters.py NAME...`: the production-counter search.

## Not verified

- Whether the per-good slots are 32-bit or 16-bit (values stayed under 50; read them as i32 at
  +0x134+4·good, the high half was always 0).
- Which pile an ox picks when several have stone (nearest? fullest?): only that it is not fixed.
- Where the half iron (1, 2, 1, 2 per trip) and the 8 blocks -> 12 stone conversion are kept.
- Whether an iron mine stops when its iron is not taken; the iron mine's cycle stages in detail.
- Only seed 1181 and these sites; tree depletion was not looked at.
