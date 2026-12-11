# Night report: SHC economy learning (2026-12-08)

Everything below was measured in game (Free Build, "A Mighty Oasis", speed 30, 1024x768) unless noted.
The machine-readable version is `atlas/economy.json`.

## Summary (morning)
- **The bot plays a peaceful economy by itself.** `py econ_bot.py --months 60` restarts Free Build and
  picks a site with the minimap. It builds keep, granary, orchards, woodcutters, hovels, stockpile tiles
  and chapels, and sets rations and taxes. Run 12 held **popularity 100 for all 60 months**,
  grew to 53 people and earned 1515 gold, with every placement checked on screen. No input from me.
- **What it learned** is in `atlas/economy.json` and below: costs, workers, housing, the **24-idle
  campfire cap** (population = jobs + 24), food use (one orchard ≈ 12 people), popularity factors,
  **extra rations paying for average tax**, stockpile caps and adjacency, farm terrain rules.
- **What limits it now:** jobs. Once the nearby oasis is full of orchards, only woodcutters and
  chapels are left as jobs. Next steps: wheat → mill → bakery and hops → brewery → inn chains (more jobs
  and food variety), a market to sell surplus wood and food, and building farther from the keep
  (the camera trips for orchards already work).

## Game control the bot can do now
- Quit / restart a mission (key button → Restart Mission → Yes), start Free Build (Castle Builder → map list).
- Game speed: numpad + / − in steps of 5 ("Game Speed N" shows top right). One month = 26.2 s at speed 30.
- Camera: minimap click jumps the camera there (and the minimap re-centres on it); single 0.05 s arrow taps
  for fine moves (they sometimes don't register, so always close the loop on a picture of the keep).

## Costs (hover tooltip on each build button)
| wood | | gold | |
|---|---|---|---|
| woodcutter 3 | hovel 6 | chapel 250 | well 30 |
| apple orchard 5 | dairy 10 | church 500 | water pot 60 |
| wheat 15 | hops 15 | cathedral 1000 | |
| granary 5 | bakery 10 | apothecary 20 wood + 150 | inn 20 wood + 100 |
| brewery 10 | mill 20 | | |
| market 5 | ox tether 5 | | |
| quarry 20 | iron mine 20 | pitch rig 20 | stockpile free |

Free Build starts with 50 wood, 20 food, 0 gold, popularity 90.

## Housing and population
- Manor House 8, Stone Keep 10, hovel +8 (built instantly).
- New peasants: ~4 per month while popularity is high and there is room.
- **The campfire holds at most 24 idle peasants.** Population stops at jobs + 24 even with free houses and
  popularity 100 (32 people with 8 jobs, 34 with 10, 40 with 16). To grow you need jobs *and* houses.
- Workers per building (measured by that cap): orchard 1, woodcutter 1, mill 3, bakery 1, brewery 1, chapel 1.

## Food
- The granary panel says "N units of food / M months supply"; N ÷ M = food eaten per month.
- Full rations: ~0.16 food per person per month (34 people ate ~5.5/month). Extra rations ~1.5×.
- An apple orchard gives ~2 food/month → **one orchard feeds ~12 people** at full rations.
- 20 starting food is gone in ~5 months; with no food popularity falls ~8/month and the town empties.

## Popularity (per month, changes smoothly through the month)
- No food −8; no taxes +1; low tax −2; average tax −4; half rations ≈ −4; extra rations ≈ +4;
  one chapel (+priest) +2 religion at ~41 people. Below ~50 people start leaving.

## Gold
- **Extra rations (+4) pay for average tax (−4)**: run 6 held popularity 100 at average tax with
  extra rations for 10 months, earning ~33 gold/month with 42 people. Average tax alone sank it ~4/month.
- Low tax: 20 gold/month with 34 people; average tax: 27/month. Paid once a month.

## Placement rules the bot learned the hard way
- Farms need **lush oasis grass**. Sprouts-on-sand scrub looks green but is refused
  ("Farms must be placed on an oasis"). Detector: footprints with >5 mostly-sand 16-px cells fail.
- Palms, ferns, shrubs, olive trees and existing buildings inside the footprint make placement fail
  **silently** (no message, nothing spent).
- The ghost never shows valid/invalid. Rest the cursor ~0.5 s before clicking, then verify:
  farm huts counted, housing read from the book for hovels, gold for gold buildings.
- A building without a worker shows a red "no entry" sign.

## Storage
- Wood stayed at exactly **192** for 8 months with 7 woodcutters working (run 4): the first
  stockpile looks full at 4 piles × 48. Caps seen: 1 tile 192, 2 tiles 288, 3 tiles 576 (run 9). No clean per-tile number, so the bot
  treats wood that stops changing for a month as "full".

- The stockpile grows only by placing more stockpile tiles **adjacent** to it ("Needs to be placed
  adjacent to the stock pile"; industry tab, first button at (160,680), free). In run 6 hovels, orchards
  and a house boxed it in, so the bot now reserves the ground around it from the start.

## Known gaps
- `test_digits.py`: 50/51. Gold 7850 on the old `tab_town` screenshot reads None (the narrow gold font
  finds an extra glyph there). In the bot, gold reads go through a plausibility filter.
- The panel and book digits were harvested from live runs; a value with an unseen glyph shape reads
  `None`. It is never a wrong number: the bot skips that decision for the month.

## Input quirks
- Late in long games, clicks on the map stopped opening buildings while panel clicks still worked
  (runs 10 and 11, after ~36–48 months). Right-clicks and refocusing didn't fix it; clicking a build
  tab did. Likely a build button left armed with no ghost to show (e.g. the stockpile away from the pile).

## Reading the screen
- Book: popularity, gold (two fonts: <1000 wide, ≥1000 narrow), people/housing ("/" template).
- Granary: food units, months supply, food types. Stockpile: 8 goods (digit 7 still unseen there).
- Popularity page: per-factor numbers and "In the coming month".

## The economy bot (`econ_bot.py`)
From a fresh restart it picks a site from the minimap (a view with room for 3 orchards), places
the Stone Keep, the granary, then orchards, woodcutters and hovels, deciding once a month from the
book, granary and stockpile. Every placement is checked on screen. `python3 show_run.py` prints a log.

| run | result | what broke | fix |
|---|---|---|---|
| 1 | keep placed, then stuck | keep verify read `None`; keep at the screen top | poll the book; keep sites y ≥ 220 |
| 2 | 34/34 people, then popularity fell to 61 | 11 woodcutters crowded the keep and stockpile; no room for orchards | woodcutters only next to trees, away from services; orchards in a nearby view (`farm_away`) |
| 3 | **41/50 people, popularity 100, month 9** | about 14 woodcutters placed but only 4 counted (swaying palms fooled the check); camera "lost" at home because the keep picture changed as the town grew | woodcutters counted with a hut template (`atlas/labels/wood_hut.png`); home found from the keep's walls only; retry via the remembered home minimap spot |
| 4 | **42 people / 74 housing, popularity 100, food 50 (7 months), 24 months with no help** | after month 15 the book read `None`: "42/74" is wider than the old crop box; hovels counted as failed, so extra ones were built; wood stuck at 192 | wider population box; when wood ≥ 150 the new job is an orchard, not another woodcutter |
| 5 | **30 months unattended, popularity 100 from month 9 on, 42/50 people, food 180 (26 months' supply), no errors** | nothing broke; growth stops at 42 = jobs + 24 idle, because no oasis was left for orchards and wood was at the 192 cap; gold stayed 0 (no taxes) | a monthly steward: extra rations when food lasts ≥ 8 months, raise taxes while popularity ≥ 90 (to "average"), lower them under 70 |
| 6 | **30 months, ends at average tax + extra rations, popularity 100, 42 people, gold 0 → 467 (~33/month)** | extra rations switched on at month 0 (a tiny town shows "17 months supply"), taxes went to average, then rations had to go back to full and popularity sank 100 → 61 before the steward cut taxes; it recovered with extra rations | extra rations only from 20 people; taxes only while extra rations are on and food lasts ≥ 6 months |
| 7 | **36 months, popularity 100 the whole game, 41/50 people, gold 0 → 626 (~32/month at average tax + extra rations), food 158** | the reserved ground around the stockpile stayed free, but every guessed offset for a second tile was refused | probed by hand: +140,+31 works; a second tile raised the wood cap 192 → 288 |
| 8 | **40 months, popularity 100 throughout, 44/50 people, gold 607 after buying a chapel, wood 576** | the bot placed 3 more stockpile tiles itself (+140,+15 / +140,+31) and bought a chapel (checked by gold 381 → 197); many reads were `None` because the panel font had no "7" and walkers blocked the granary click | harvested panel 7s; reads retry beside the building; woodcutters allowed up to people/4 as the job of last resort |
| 9 | **48 months, popularity 100 every month, 53/58 people, 25 jobs, gold ~42/month, food 141 (11 months)** — best so far | first try stalled at 26/26 (hovel spots within 260 px of the keep ran out once the stockpile ground was reserved); after the fix it ran clean until wood filled 3 stockpile tiles (576) and there was no room for more | hovels search the whole view (closest first); "stockpile full" = wood unchanged for a month; the gold-line "7" harvested (it read as "/") |
| 10 | **48 months, popularity 100 every month, 55/66 people, 27 jobs, gold 1175 (and 1351 a few months later), food ~200** — best so far | from month 37 clicks on the map stopped opening buildings (panel clicks still worked), so food/wood read `None`; gold ≥ 1000 sometimes read as 3 digits | refocus the game every month and rest on a building before clicking it; prefer the 4-digit narrow gold read; up to 3 chapels as gold allows |
| 11 | **60 months, popularity 100 every month, 55/66 people, gold 1953 at the end, food ~250** | the same late loss of building clicks (refocusing didn't help); tests showed a click on a build tab brings them back; gold misread 470 → 4703; the 2nd chapel kept failing | when a building panel won't open, click the town tab and retry ("unstick"); gold jumps > 400 are believed only when two reads agree; chapel attempts log their gold check |
| 12 | **60 months, popularity 100 every month, 53/58 people, 27 jobs, 2 chapels, gold 0 → 1515, food 209, wood 1152 (the stockpile grew to ~6 tiles), every read working to the end** | 3rd chapel refused (no room near the keep: gold unchanged, so nothing was spent) | — |
