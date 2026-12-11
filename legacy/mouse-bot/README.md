# SHC mouse bot

A Stronghold Crusader AI that plays **only with the mouse and keyboard**, like a human.
It reads the screen and moves a real cursor. There's no memory hacking and no game API.

> Use it against the built-in AI or in private lobbies only, never in public online matches.

## Roadmap
1. **v1 (now):** a scripted build-order bot that clicks buildings around your keep and checks with screenshots whether each placement worked. Expect it to be clumsy.
2. **v2:** read gold and popularity from the screen, and react to them (taxes, rations, when to build).
3. **v3:** record your games (`record.py`), then train a model to copy you.

## Setup (Windows PowerShell, not WSL)
The game runs on Windows, so the bot has to run on Windows Python.

```powershell
winget install Python.Python.3.12        # once; then open a NEW PowerShell
cd \\wsl.localhost\dev\home\inf1nite-lo0p\inf1nite-lo0p\shc
py -m pip install -r requirements.txt
```

## Use
1. Start a **skirmish** against one weak AI, at normal speed and in **fullscreen** (or a fixed window).
2. Center the camera on your keep and **don't move it** while the bot runs.
3. Calibrate once: `py calibrate.py`. For each point, hover over it in the game and press **F8**.
4. Watch it play: `py bot.py`. Use `--speed 3` for pro speed, or `--dry-run` to see it move the mouse without clicking.
5. Stop it with **F12** at any time, or by slamming the mouse into the top-left corner.

If you change the resolution or the camera, recalibrate: `py calibrate.py --only keep_center`.

## Economy bot (Free Build, no army)
`py econ_bot.py --months 24` restarts the current Free Build map ("A Mighty Oasis" was used), finds an
oasis with the minimap, places a Stone Keep, the granary and the first orchards, woodcutters and hovels,
then runs the town month by month from what it reads on screen (book, granary, stockpile).
Everything it learned about the game is in `atlas/economy.json`; `python3 show_run.py` prints the last run.
Each month it decides, in order: orchards if food is short (at home, else in a nearby view and back),
woodcutters, a new job when the campfire is nearly full (24 idle max), another stockpile tile when wood
stops changing, a chapel when gold allows, hovels when housing is nearly full; then the steward sets
extra rations and taxes (never taxes without extra rations). Every placement is checked on screen.
F12 stops it. See NIGHT_REPORT.md for the runs.

## Measuring tools
| File | What it does |
|---|---|
| `drive.py` | Run a list of steps: `drive.py c,512,400 w,1 k,add s,name` (click, wait, key, screenshot) |
| `watch.py` | Log popularity, gold, people/housing and months; `--granary X,Y` / `--stockpile X,Y` also read food and goods |
| `probe_place.py` | Try a building on a grid of spots until one sticks (verified on screen) |
| `exp_rations.py` | Rations experiment (full / half / extra) |
| `shcbot/terrain.py` | Oasis / blocked / sandy / trees cells of the screen, and farm spots |

## Files
| File | What it does |
|---|---|
| `bot.py` | Plays the build order |
| `calibrate.py` | Records where the buttons and the keep are on your screen |
| `record.py` | Records you playing (frames + inputs), as training data for later |
| `build_orders/*.json` | Strategies, as plain lists of buildings. Write your own. |
| `runs/` | A screenshot after each building the bot places |

## Tuning
In `bot.py`:
- `CHANGE_THRESHOLD`: raise it if the bot thinks walking peasants are new buildings; lower it if it misses buildings that it did place.
- `spiral_spots(step=75)`: spacing between candidate spots, in pixels.
