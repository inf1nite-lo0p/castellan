# Troops: recruiting knights and horse archers

Stronghold Crusader 1.1, Aw-Lub 3k deathmatch preset, player 1, seed `bench.SEED`, the benchmark's
rules (`norush 24000` and `families off` at tick 1). Measured 2026-12-10 in window 12792.
Scripts: `mech/troops_*.py`. The shared addresses are in `mech/troops_lib.py`.

Each statement says how it is known:
- **seen**: measured in a live game;
- **code**: read from the disassembly (`re/text.lst`) or from the exe's data, not checked live.

Player block `B = 0xD60000 + player * 0x39F4`, as in the other notes. Player 1's block is `0xD639F4`.

## 1. The recruit command

**One command recruits every kind: id 31.** (code; seen for knights and horse archers)

| param | meaning |
|---|---|
| 0 | the unit type to recruit (a byte) |
| 1 | a building id (2 bytes). Only a black monk (37) uses it; the bridge sends 0 |
| 2-5 | unused |

- The handler (table entry 31 at `0x663434`, handler `0x482CD0`) calls `0x463FA0(player, type, param1)`.
- That function first refuses the command silently if `[B+0x4234] + [B+0xE6C] >= [0xD83A94]` (the troop cap).
- It then sends the recruit to a building by type:

| types | building the peasant walks to | how the recruit is made |
|---|---|---|
| 22-28 (barracks troops) | `[B+0xA8C]`, the barracks | `units.0x527B10(type, building, player, 0)` |
| 70-76 (mercenaries) | `[B+0xB7C]`, the mercenary post | `units.0x527E00(type, building, player, 0)` |
| 29, 30 | `[B+0xB2C]` | `0x527E00` |
| 5 | `[B+0xB54]` | `0x527E00` |
| 37 | param 1 | `0x527E00` |

- The building UI calls the same two functions with a last argument of 1. That is a dry run: the
  same checks, nothing changes. Only if the dry run passes does the UI queue command 31 with
  param 0 = type (`0x463970` barracks, `0x463CD0` mercenary post).

**Examples that recruited in the live game** (`agent 12792 command 31 ...`):
- `command 31 28 0`: one knight.
- `command 31 74 0`: one horse archer.

The reply is only `{"ok": true, "id": 31}`: the command was queued. Success shows in `units`:

```
{'id': 1, 'owner': 1, 'kind': 28, 'x': 208, 'y': 319}      knight
{'id': 7, 'owner': 1, 'kind': 74, 'x': 213, 'y': 340}      horse archer
```

The unit types were confirmed by the per-type speech files the game plays on a refusal, which sit
in tables at `0x661324 + (t-22)*32` and `0x661404 + (t-70)*32`: type 28 is `knight_s4.wav` and
type 74 is `ahorse_s1.wav`.

**"Recruit N" does not exist.** There is one command per troop. Many commands may be queued on the
same tick and each one is handled in turn. Seen: 24 commands at tick 24010 (12 knights and 12 horse
archers) were all accepted on that tick. Each one took a different peasant: the peasant search skips
peasants already marked for a recruit (task step `+0x580 = 0x6D`).

## 2. What each one takes (from the game's tables)

| unit | type | gold | goods | other | where the numbers are |
|---|---|---|---|---|---|
| knight | 28 | 40 | 1 sword (good 22), 1 metal armour (24) | 1 horse, 1 idle peasant | gold `i32 [0x652598 + 28*4]`; goods `4 x i32 at 0x683CD4 + (28-22)*16` = 22, 24, 0, -1 (-1 = a horse) |
| horse archer | 74 | 80 | none | 1 idle peasant | the check reads `i32 [0x652500 + 74*4]` = 80; the take is hard-coded in `0x527E00` (`mov ebx, 0x50`) |

- **Seen.** 12 knights and 12 horse archers on one tick took exactly 12×40 + 12×80 = 1,440 gold,
  12 swords, 12 metal armour and 12 horses.
- **Seen.** A single knight took 40 gold, 1 sword, 1 armour and 1 horse.
- **Seen.** A single horse archer took 80 gold and nothing else.
- **When.** The gold, the goods and the horse go at the command (the snapshot 5 ticks later shows
  them gone). The peasant only turns into the unit later.
- **Read-only tables.** The tables are in `.data` and never written, so the agent can `peek` them
  at the same addresses. `python3 -m mech.troops_tables` reads them from the exe.
- **Free troops branch** (code). When `net_mode [0x1687BF8] != 0` and `[0x1766274] == 0`, the
  barracks gold is 0. Offline this lab read `net_mode = 99` and `[0x1766274] = 1`, so gold was
  charged (seen).

## 3. Conditions, refusals, and how to read them

The dry-run checks run in this order: barracks `0x527B10`, others `0x527E00`, UI checks `0x463BD0`
and `0x463F10`.

**When a check fails, the recruit is refused silently.** Nothing is taken. The reason goes to
`i32 [0x177F860]` (units + 0x2B8), and for a missing good the good goes to `[0x177F864]`.

| # | condition | read it at | refused when | fail code | seen? |
|---|---|---|---|---|---|
| 1 | troop count under the cap | `[B+0xE6C]` live troops + `[B+0x4234]` recruits on their way, against `[0xD83A94]` | count ≥ cap | (nothing written) | cap read as 1160; never reached |
| 2 | gold | `[B+0xE3C]` (= `state.gold`) | gold < cost | 1 | code only |
| 3 | goods (barracks types) | `[B+0xE00 + good*4]` (= `state.stock`) | a needed good ≤ 0 | 2, good in `[0x177F864]` | **seen**: a knight with 50 swords and 0 armour left gold 58,800 untouched; fail = 2, good = 24 |
| 4 | horse (knight) | `u16 [B+0x2B82]`, free horses over all the player's stables | 0 | 4 | **seen**: knight tries after the 12 horses were used took nothing |
| 5 | an idle peasant | `[B+0x9BC]` | no peasant passes the search (below) | 3 | **seen**: horse archer tries every 10 ticks succeeded only when a peasant was free; fail = 3 read afterwards |
| 6 | the type allowed in this game | `[0xD81FE8 + type*4]` (barracks), `[0xD83A9C + type*4]` (mercenaries) | 0 | (UI code 2) | read 1 for 28 and 74 |

- **The peasant search** (code, `0x527C63`) takes the first unit record that is all of:
  - a peasant (`+0x34E = 1`), owned by the player (`+0x356`), alive (`+0x34C = 2`);
  - `+0x560 = 0`;
  - task step `+0x580` not 4, 5, 0x6A or 0x6D;
  - and either `+0x580 != 0` or `+0x632 != 0`.
- **Freshly arrived peasants do not qualify at once** (seen). After the burst a new peasant arrived
  every 50 ticks, yet the first horse archer after it was taken 210 ticks after the first arrival. A
  new peasant walks from the keep door to the campfire for about 225 ticks (population.md).
- **The building is NOT a condition** (seen):
  - with the mercenary post deleted (`[B+0xB7C] = 0`), `command 31 74 0` still took 80 gold, and
    a horse archer (kind 74) appeared about 45 ticks later;
  - with the barracks deleted (`[B+0xA8C] = 0`), `command 31 28 0` still took 40 gold, a sword,
    an armour and a horse, and a knight appeared.
  - The UI only offers the buttons in the building's panel. **The agent must check the building
    itself**: `[B+0xA8C] != 0` / `[B+0xB7C] != 0`, or a kind 9 / kind 8 building in `buildings`.
- **Only the first building of each kind is used** (code). `B+0xA8C` and `B+0xB7C` are the first of
  small per-kind lists in the player block (copied and swapped together at `0x40BAAA`). Every recruit
  goes to that one building. This was not tested with two barracks.

Gold and goods are what the bridge already shows (`state`). Horses, idle peasants, the cap and the
two building ids are `peek`s at the addresses above.

## 4. The stable and horses

| building | build type | kind | cost | size |
|---|---|---|---|---|
| Stable | 65 | 35 | 20 wood, 400 gold | 6 |
| Stone Barracks | 87 | 9 | 15 stone | 5 |
| Mercenary post | 86 | 8 | 10 wood | 5 (takes 1 worker) |
| Armory | 81 | 11 | 5 wood | 4 |

Build types are from `build` replies. Kinds and costs are from the bridge's `costs`, which reads
the game's table at `0x01BD62AC + kind*20`.

- **Horses come by themselves, 4 per stable at most** (seen).
  - A new stable showed its first horse 490 ticks after it was placed, then 1032, 1581 and 2119
    ticks: about one every 540 ticks (`mech/troops_stable.py`, sampled every ~20 ticks).
  - The stable needs no worker.
  - Three stables placed near tick 2100 held 12 horses by tick 9243.
- **Per stable** (code `0x459A50` and `0x459AE0`):
  - horses there: `u8` at record + 0x2AB;
  - horses promised to knights: `u8` at record + 0x2BB;
  - four `i16` slots at record + 0x2F4 hold the knights' unit ids.
  - Free horses are 0x2AB − 0x2BB. The game totals them into `u16 [B+0x2B82]` whenever a knight is
    recruited (and elsewhere).
- **A horse is not replaced while its knight lives** (seen). With 12 knights alive, the three full
  stables stayed at 4 horses and 4 promised (slots holding unit ids 1, 2, 9, 11 / 13, 15, 17, 19 /
  21, 23, 26, 27). For 10,000 ticks no horse came free. What frees a slot (the knight's death?) was
  not tested.
- So the knights a town can have at one time = 4 × its stables.
- **The armoury holds 50 goods in all** (seen: record +0x198 = 50 = capacity +0x19C with 50 swords,
  and 60 metal armour could not come in). A second armoury could not be placed anywhere near the
  first (the `check` refused every tile scanned). Why was not looked into.

## 5. During the no-rush

**The game does not refuse recruiting offline.**
- Code:
  - The no-rush counter `[0xD83AAC]` is read by the four troop-building panel functions
    (`0x462F00`, `0x463530`, `0x4636F0`, `0x463820`).
  - Each one hides the panel (`[0x99BD70] = 1`) only when `net_mode` is not 0 and not 99 and the
    counter is not 0. That is a multiplayer game.
  - Command 31, `0x463FA0`, `0x527B10` and `0x527E00` never read the counter.
  - So in multiplayer the refusal is the UI's (no panel). Offline, with the bridge's raw command,
    nothing refuses.
- **Seen, at tick 20000 of the benchmark game:**
  - `command 31 74 0` and `command 31 28 0` were both accepted;
  - 120 gold, 1 sword and 1 metal armour were taken at once;
  - a knight and a horse archer were in `units` at tick 20035;
  - by tick 20040 both were gone, and so were the gold and the goods.
- **What removed them is the agent's `norush`, not the game.**
  - `norush` (`actions.rs` → `schedule::norush`) writes the counter and its total, shows the bar,
    and sets a flag.
  - From then on the tick hook (`schedule.rs`, after the plan's steps) calls `sweep` every tick while
    `[0xD83AAC] > 0`.
  - `sweep` sets the state of every live unit of kind 22-30 or 70-79 (`troop_units`), of any player,
    to 3 (taken out of play).
  - Knights (28) and horse archers (74) are in those ranges.
  - So during the countdown a recruit is paid for and then deleted the tick it appears. The peasant
    is lost too: people 24 → 22 → back to 24 as new peasants came.
- **If the bot is not to recruit during the no-rush, the agent must refuse it itself** (for example
  refuse command 31 while `[0xD83AAC] > 0`).
- **Buildings during the no-rush** (seen): granary, armoury, mercenary post, 3 stables, 5 hovels and
  the stone barracks were all placed between ticks 2000 and 9300 with the countdown running.
  - In the first test game an engineer's guild, a tunneler's guild and a siege tent were not tried
    to the end (site / cost refusals, not the no-rush).
  - Code: neither the placement check (`0x4F7D70`) nor the place handler reads the counter. Its only
    readers are the four panels above, the countdown (`0x455C97`), the bar (`0x437254`, `0x4A9700`),
    the AI (`0x4C3122`, `0x522B87`), unit movement limits (`0x43AD14`, `0x43B47B`, `0x43B5C9`) and
    `0x56B138`. All of those also test `net_mode` except the countdown, the bar and the AI.
- **When the countdown ends** (seen): the 24 recruits queued at tick 24010 all lived, so the sweep
  was off by then. The game counts the counter down once a tick (`0x455C97`), from 24,000 written at
  tick 1. The exact tick it reaches 0 (expected ≈ 24,001) was not read.

## 6. Throughput in the 1,200 ticks after the no-rush (seen)

The town at tick 24,000:
- 24 people, all idle peasants (no jobs; the campfire holds at most 24 idle, population.md);
- housing 50, popularity 100;
- 58,680 gold, 19 swords and 19 metal armour;
- 12 free horses in 3 stables;
- a barracks about 17 tiles from the campfire and a mercenary post about 11 tiles from it.

| tick | event |
|---|---|
| 24010 | 12 × `command 31 28 0` + 12 × `command 31 74 0`: all taken |
| 24015 | gold −1,440, swords and armour −12, horses 0; no unit yet |
| 24045 | 12 knights (28) and 12 horse archers (74) in `units`; peasants 1, people 0 (none at 24040) |
| 24050-25200 | one knight and one horse archer tried every 10 ticks |
| 24255, 24305, ... 25155 | a horse archer taken every 50 ticks (gold −80); each shows 30 ticks later |
| 25200 | **12 knights, 31 horse archers**; every later knight try refused (no horse) |

- **From command to unit: about 30-35 ticks** here. All 24 recruits from one tick appeared together
  between ticks 24040 and 24045. Each later horse archer appeared 30 ticks after its gold went.
  - The peasant walks from the campfire to the building, so a farther building should take longer.
    This was not measured.
  - The unit counts as a troop only when it appears. Until then the peasant still counts in `people`
    and `[B+0x4234]` counts it as on its way.
- **The limits were:**
  - idle peasants: 24 at the end of the countdown;
  - then new arrivals, 1 per 50 ticks at popularity ≥ 95 (population.md), each usable about 200
    ticks after it spawns;
  - horses: 4 per stable, not replaced while their knights live.
  - Gold and goods were not short.
  - In this town the 1,190 ticks gave 24 + 19 = 43 troops.
- **More barracks / mercenary posts would not raise the rate** (code): every recruit goes to the
  first building of its kind, and the limit is peasants.
- **A building nearer the campfire** only shortens the 30-35 tick walk. It does not change how many
  can be made.
- **Weapons and horses must be ready when the countdown ends.**
  - 1,200 ticks is about 2 horses per stable from empty (540 ticks per horse).
  - Making 1 sword and 1 metal armour takes the blacksmith's and armorer's cycles (units.md: the
    armorer stays 57+ ticks at the armoury per delivery). Making weapons was not measured here.
- **Peasants are the only source** (code): both recruit functions search only kind-1 units, so a
  worker who is not idle is never taken.

## 7. Population (seen)

- **Soldiers are not people.** After the burst, `people` went 24 → 0 while 24 troops stood. With 43
  troops alive, `people` refilled to 24 (peasants) by tick 26,276.
  - The scribe's count (`B+0x2AB0`) is what tax and the popularity factors use (population.md,
    fear.md). So soldiers pay no tax and do not count for crowding.
- **Housing**: troops take no housing. Housing stayed 50, and with 43 troops alive peasants kept
  arriving while people < min(housing, jobs + 24).
- **A recruit frees a place at the campfire.** Arrivals continue at the popularity rate, so the town
  keeps refilling to its cap while troops are made.
- **The troop count**: `[B+0xE6C]` counted 43 live troops, 44 after one more horse archer.
  `[B+0x4234]` is 1 while a recruit is on its way. Their sum is checked against `[0xD83A94]` = 1160.
- **Do troops eat? Do they pay?** Not measured. Food use was not compared with and without troops.

## 8. Others, not tested (from the tables)

`python3 -m mech.troops_tables` gives these. All gold is taken at the command.

| type | unit (from the speech-file tables) | gold | goods (barracks) |
|---|---|---|---|
| 22 | archer | 12 | bow (17) |
| 23 | crossbowman | 20 | crossbow (18), leather armour (23) |
| 24 | spearman | 8 | spear (19) |
| 25 | pikeman | 20 | pike (20), metal armour (24) |
| 26 | maceman | 20 | mace (21), leather armour (23) |
| 27 | swordsman | 40 | sword (22), metal armour (24) |
| 70 | Arabian archer | 75 | (mercenary post) |
| 71 | slave | 5 | |
| 72 | slinger | 12 | |
| 73 | assassin | 60 | |
| 75 | Arabian swordsman | 80 | |
| 76 | fire thrower | 100 | |
| 30 | engineer (to `[B+0xB2C]`) | 30 | |
| 29 | ladderman (to `[B+0xB2C]`) | 4 | |
| 5 | tunneler (to `[B+0xB54]`) | 30 | |
| 37 | black monk (to the building in param 1) | 10 | |

- The names of 29, 30, 5 and 37 are inferred from the gold and the building they go to. There is no
  speech-file table for them.
- Buildings, from `costs` / `shctrain/types.json`:
  - Engineer's Guild: type 88, kind 24, 10 wood + 100 gold;
  - Tunneler's Guild: type 89, kind 25, 10 wood + 100 gold;
  - Siege Tent: kind 29, 10 wood (its build type was not confirmed);
  - Cathedral: type 97, kind 38, 1,000 gold;
  - Oil Smelter: kind 28, 10 iron + 100 gold.
- Siege equipment and the build types 110-114 (sizes 3-6, `cannot afford` in the type survey) were
  not looked at.

## Not known

- **Gold short.** A refusal for gold (fail code 1) was not produced live; gold was always plenty.
- **The troop cap.** `[0xD83A94]` read 1160 in two games. Where it is set and whether it changes
  were not looked for.
- **What frees a stable's horse slot**, and whether the horse comes back when its knight dies.
- **Why the build command refused some barracks sites that `check` accepted.** At 9 sites near the
  keep the build was queued and run (`watch` showed command 28 run) but nothing was placed. A site
  farther out (208,314) worked.
- **Two barracks or two mercenary posts**: whether the second is ever used (code says no).
- **Distance and walking time**: only one layout was measured.
- **Whether troops eat or affect food and fear.**
- **The exact tick the no-rush countdown reaches 0.**
- **Pending goods given after the start.** In these lab games, pending wood set at tick 300 or later
  never came in. Pending swords and metal armour set later did. Pending goods come in in goods order,
  so stone waits for wood and needs an empty stockpile pile. Not looked into further.
