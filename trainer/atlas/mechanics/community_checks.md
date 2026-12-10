# The community's claims, checked in the game

Claims from `runs/research/inputs-audit-shc-community.md` (sections 1.5, 1.7, 2.1, 2.4, 2.5),
checked on Aw-Lub, 3k deathmatch skirmish, player 1, on 2026-12-10. Scripts are in
`mech/community_*.py`.

## Goods per trip: skirmish vs scenario

The sources give a "base" and a "skirmish" amount per trip. Our game is a skirmish.

**What we measure matches 1.5 × base**, with fractions carried from trip to trip:

| good | base (S5) | skirmish (S5) | measured here | source |
|---|---|---|---|---|
| wood | 12 | 18 | 18 | fear.md |
| stone, per ox | 8 | 12 | 12 | units.md |
| iron | 1 | 2 | 1, 2 in turn (1.5) | raw_materials.md, site_stores.md |
| apples | 3 | 5 | 4, 5 in turn (4.5) | food.md |
| cheese | 3 | 5 | 4, 5 in turn (4.5) | food.md |
| hops | 2 | 3 | 3 | food.md |
| ale | 1 | 2 | 1, 2 in turn (1.5) | food.md |
| wheat | 2 | 2 | 2 | food.md |
| flour | 1 | 1 | 1 | food.md |
| bread | 8 | 8 | 8 per flour | food.md |

- S5's 5 and 2 are 4.5 and 1.5 rounded up.
- Wheat, flour and bread do not get the factor, as S5 says.
- The skirmish factor is the same kind of rule as negative fear in fear.md:
  `floor(k · base · m)` after k trips. At fear 0 in a skirmish, m is 1.5.
- **Worker speed:** fear changes the goods per trip, not the cycle, the work time or the walking
  (fear.md). So the skirmish "150% productivity" is likely also goods per trip, not speed.
- **Scenario mode** cannot be tested with this preset, so its values are not checked.

## Religion: the top step is at 95% (measured)

- Setup: a town of 24 peasants, 3 chapels, then tax 8 (−12) from tick 8000 so that popularity
  leaves 100 (`community_religion_top.py`, `community_religion_window.py`).
- Coverage, polled tick by tick, read 87, 91, 95 (ticks 8351-8789) and then 100.
- At the step at tick 8600, coverage was 95 at that tick and at 8400. Popularity moved −100, a
  total of −4: tax −12, religion **+8**. A top step at 100% would have given −6.
- **Not explained:** at the step at tick 8400, coverage had read 95 since tick 8351, yet the move
  was −6 (religion +6). Either the religion points lag behind the coverage field, or they take
  the coverage from an earlier moment. The 95 step stands either way.
- The agent's `popularity` (step at 95) is right.

## Crowding: the ratio rule (measured)

- `population_crowding.py` (population.json) measured −2 at 110% and 120%, −4 at 130% and 140%,
  −6 at 150% and 160%, −8 at 170% and 180%, and −10 at 190% and above, with housing 10.
- S1's "−2 up to 7 extra people" predicts −2 at 13 and 17 people. The game gave −4 and −8.
- **S5's rule is right:** thresholds on people/housing at 100, 120, 140, 160 and 180%.

## Store capacities (measured; Stronghold 1's figures hold)

- Pile caps: wood, stone and iron 48; wheat and flour 32; pitch, hops and ale 16
  (raw_materials.md; flour and ale by `community_pile_caps.py`).
- Granary: 250 food of any kind. Armoury: 50 weapons. Both from trade.md, and both are true
  with 1 or 2 of them.
- A full pile loses what does not fit. units.md has a lost load counted by the agent.

## The vanilla worker bugs (UCP's list)

| claim | result |
|---|---|
| The fletcher walks back to his workshop after leaving a weapon at the armoury, before fetching wood | **Confirmed.** Every cycle went armoury, workshop, stockpile, workshop, stockpile, workshop: an extra leg each weapon (`community_worker_bugs.py fletcher`) |
| Fletchers take wood bought for building | True by design here: the stockpile's wood is one pool for everyone |
| A building at an apple orchard's top-left side blocks the farmer | **Not reproduced.** A hovel touching the orchard's north, west, east or south edge, or its north-west corner, delivered on the same ticks as no hovel. One placement (north edge, x+3) only delayed the first delivery (path round it). A second granary touching the north edge raised the output (shorter walk). food.md's one granary that gave no apples is still unexplained |
| The baker vanishes when the stockpile has no flour | **Not reproduced.** With no flour, and with 5 flour then none, the baker stayed (1 baker unit to tick 8000) |
| A tanner goes home without a cow when another took it | Not tested: no tanners |
| Units look for a new path only every 200 ticks | Not tested |
