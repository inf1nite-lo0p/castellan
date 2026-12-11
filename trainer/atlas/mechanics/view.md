# The map view (scroll position), edge scrolling, and a camera API

Measured in window 28204 (Stronghold Crusader 1.1, image base 0x400000, 1024x768, cnc-ddraw
windowed) on Aw-Lub (400x400), lab preset, seed 1181. Data: `view.json`. Scripts: `mech/view_*.py`
(`view_lib.py` holds the helpers; `view_win.py` runs under Windows python for the cursor, window
rect, PostMessage keys and PrintWindow screenshots). Static analysis: the exe disassembled with
capstone (read-only copy).

The view is **not** part of the simulation (checked: item 4). Everything below holds for rotation 0
and normal zoom, the only state seen in these games (see "Uncertain").

## 1. Where the view lives (exact)

The view object is at **0x9A9C18**. Its `i32` fields:

| addr | offset | what |
|---|---|---|
| **0x9A9C90** | +0x78 | **x**: the view's left edge in screen pixels. `x/32` = left grid column |
| **0x9A9C94** | +0x7C | **y**: the top edge in screen pixels. `y/8` = top grid row |
| 0x9A9C98 | +0x80 | fine x = 150 + (x & 31), written only by the clamp |
| 0x9A9C9C | +0x84 | fine y = 16 + (y & 15), written only by the clamp |
| 0x9A9CA0 | +0x88 | view width in 32-px columns (37 at 1024x768) |
| 0x9A9CA4 | +0x8C | view height in 8-px rows (84) |
| 0x9A9CA8 | +0x90 | zoom flag (0 here; changes the clamp and fine offsets) |
| 0x9A9CC4 | +0xAC | what centring subtracts from a tile's column (15) |
| 0x9A9CC8 | +0xB0 | what centring subtracts from a tile's row (46) |
| 0x9F81F8 | +0x4E5E0 | the screen grid: cell -> tile index (4 copies, one per rotation) |
| 0xB32340 | +0x188728 | row table: tile index = `start[y] + x` (12-byte entries; the map's own table) |

Also: `i32` **0x150FE84** = rotation (0, 2, 4, 6; 0 here); `i32` 0x150FFF0 = map size (400).

There is **no second copy** of the view: the minimap rectangle is drawn each frame from x/y
(0x4AC9C0: at column `(cols-5)/2 + x/32`, row `rows/2 + y/8` of the minimap), and the minimap moved
with every poke in the screenshots.

How found: the scroll routine 0x438770 (a UI callback of the main view) adds the per-frame scroll
amount to 0x9A9C90/0x9A9C94 by direction and calls the clamp 0x4E2DF0 (`this` = 0x9A9C18, which
clamps +0x78/+0x7C). Followed from the GetCursorPos call (0x467BD2) to the edge flags it sets, and
to the scroll state that 0x438770 reads. At runtime the values change with edge scrolling and the
arrow keys and stay put otherwise.

## 2. Units, the tile mapping, and how to set it (exact, rotation 0)

The screen is a grid of **400 rows** (8 px apart) of **200 cells (even rows) / 201 cells (odd rows)**,
each cell 32 px wide, odd rows shifted 16 px. A map tile (x, y) is in cell

    r = x + y - 199          c = x - floor(r / 2)
    x = c + floor(r / 2)     y = r + 199 - x               (inverse)

`mech/view_grid.py` read the game's grid table (80,200 cells) and the row table: **all 80,200 cells
agree** with this formula. In pixels, one tile step moves the view by
`dx_px = 16 * (DX - DY)`, `dy_px = 8 * (DX + DY)`.

**Centre on tile (X, Y)** (the game's own rule, 0x4E38C0):

    view.x = (c - [0x9A9CC4]) * 32      view.y = (r - [0x9A9CC8]) * 8      then clamp

**Clamp** (0x4E2DF0, 400x400 map, zoom 0, rotation 0): x in [32, (200 - cols + 4) * 32] = [32, 5344],
y in [16, (401 - rows) * 8] = [16, 2536]. A centre near the map's edge is clamped (the Sultan at
(381,194) can only be shown at x = 5344, y = 2536).

**Tile at the view's centre:** `c = floor(x/32) + 15`, `r = floor(y/8) + 46` -> cell_to_tile (exact
for views the centring made; ±1 tile for arbitrary pixel offsets). The centre tile is drawn at about
client (512, 368), a little above the middle of the map area (the panel covers the bottom).

Checks:
- At game start (edge scrolling off) the view was **(704, 2232)** = centre on **(199, 325)**: the
  keep's origin (197, 323) + (2, 2), exactly what the formula gives, and the same +2 the game's
  "go to building" uses (0x4AB257).
- Poking the centring result for keep, stockpile (206,327), (150,300), (200,200) and the Sultan
  moved the picture accordingly (PrintWindow screenshots; at (200,200) the minimap rectangle sits
  in the middle of the minimap) and `centre_tile()` read back the tile each time
  (`mech/view_centre.py`).
- Arrow keys posted to the window move x/y in the stated directions (`mech/view_edge.py`).

**Setting it by poking works and persists:** with edge scrolling off nothing else writes x/y
(poked 2000,1600: unchanged for 2 s). Two rules when poking:
1. write the fine offsets too (`0x9A9C98 = 150 + (x & 31)`, `0x9A9C9C = 16 + (y & 15)`): the
   renderer takes the sub-cell part from them, so a poke of x=720, y=2236 with stale fine offsets drew
   the same picture as 704, 2232;
2. stay inside the clamp limits (a poke is not clamped until the next scroll or centre).
`View.put()` / `View.centre()` in `mech/view_lib.py` do both.

**The game's functions** (better than poking: they handle rotation and clamp):

| addr | signature | use |
|---|---|---|
| **0x4E38A0** | `void __thiscall centre_on_tile(view = 0x9A9C18, int x, int y)`, callee pops 8 | tile index = row_table[y].start + x, then 0x4E38C0. Called by "go to building" (0x4AB25F: rec.x+2, rec.y+2), event messages (0x4AB3B5) and 6 other sites |
| 0x4E38C0 | `void __thiscall centre_on_index(view, int tile_index)`, pops 4 | finds the cell in the current rotation's grid, sets x/y, clamps. F-key bookmarks use it (Ctrl+F saves the centre tile in 0xD8125C[]) |
| 0x4E2DF0 | `void __thiscall clamp(view)` | clamps x/y, writes the fine offsets |
| 0x4ACDC0 | minimap click | `x = (minimap col - (cols-5)/2) << 5`, `y = (minimap row - rows/2) << 3`, clamp |

An off-map tile makes 0x4E38C0 run off its grid (it ends at row 400, then the clamp puts the view at
the bottom): check `0 <= r < 400` and `0 <= c < 200 + r%2` first. These functions were read, not
called (the agent cannot call functions today); see the proposed agent code below.

## 3. Edge scrolling (exact) and how to switch it off

Each frame, while `[0xBA6DB4] == 0 && [0xBA6DB8] != 0`, the main loop (0x57AAB3) runs the mouse poll
**0x467B10** (`this` = 0x1BD8F50). It calls GetCursorPos, stores the point at 0x1BD8F68/0x1BD8F6C and
sets edge flags: `cx <= 0` left (0xDC3DE4), `cx >= [0xBA6D38]-1 = 1023` right (0xDC3DE0),
`cy <= 0` up (0xDC3DEC), `cy >= [0xBA6D3C]-1 = 767` down (0xDC3DE8). Then the scroll state
**0xDC3DD8** is updated by 0x468840 (main loop 0x57ABA9): the arrow-key flags (0xDC3DF0 right,
F4 left, F8 down, FC up; set by the WM_KEYDOWN/UP handlers) are copied in unless `[0xDC2610] != 0`,
the direction goes to 0xDC3DDC (0 up, 1 up-right, 2 right, ... 7 up-left, 15 none), the amount to
0xDC3E14 (`min(ms held / 20, 26)` px per frame, accelerating), and the flags are cleared. The view's
callback 0x438770 then moves x/y and clamps.

**Why the lab windows drift down-right:** the imports GetCursorPos, ClientToScreen and
GetAsyncKeyState (IAT 0x589198, 0x5891AC, 0x5891D0) point into `ddraw.dll` (cnc-ddraw, windowed,
`devmode=true`), which returns the cursor in client coordinates clamped to 0..1023 x 0..767. A
cursor outside the window reads as an edge: a window parked off-screen (it was at -30000,-30000)
reads (1023, 767) and scrolls down-right (direction 3) for ever; a window at (0,0) scrolls right or
down whenever the desktop cursor is right of / below it.

**The game has no option for it** (the only scroll option is the speed, 0xDC3E10). The switch is a
**2-byte code patch** that keeps everything else (arrow keys, minimap, mouse clicks and hover):

| site | on (original) | off |
|---|---|---|
| **0x467BE8** | `7F 06` (`jg 0x467BF0`) | `EB 38` (`jmp 0x467C22`: skips all four edge tests) |

Write the first byte, then the second: the intermediate `EB 06` is a valid jump that skips only the
left-edge store. The agent's `poke u8` can do it today (WriteProcessMemory writes the code page):
`poke u8 0x467BE8 0xEB`, `poke u8 0x467BE9 0x38`; back: `0x7F`, `0x06`. `View.edge(on)` does this.

Verified with the window off-screen and the desktop cursor outside it (game cursor 1023, 767): edge
on -> x 2000, 3175, 4739, 5344 within 1.2 s (direction 3); edge off -> x/y unchanged over 2-4 s,
direction 15; on->off done twice. With it off, arrow keys (PostMessage WM_KEYDOWN/WM_KEYUP
VK_RIGHT/DOWN/LEFT/UP to this window only) still scroll: right x 704 -> 4143, down y -> 2536,
left x -> 32, up y -> 16 (`mech/view_edge.py`). Later the window was moved to (0,0) with the cursor
inside it, so the last run of `view_edge.py` has no drift in either state: it shows only the keys.

## 4. The view does not affect the simulation (exact, one test)

`mech/view_sim.py`: the same game (seed 1181, hovel/woodcutter/granary/hovel, rations 3, tax 5,
until tick 3000, speed 150, snapshots with units and buildings at 1000/2000/3000) three times:
A edge scrolling on, view untouched; B edge off, untouched; C edge off with the view moved by us
during the game (46 rounds of centre on a random tile + a random raw poke, plus arrow keys held).
**B and C are identical to A in every snapshot**: state, popularity, players, 45 units, 22
buildings with their stamps (`mech/data/view_sim.json`).

## Screenshots of one window

`View.shot(path)` (PrintWindow with PW_RENDERFULLCONTENT from Windows python, `mech/view_win.py
shot`) captures this window only, also while it is off-screen, without touching the user's input.
Use it to check a camera position by eye.

## Uncertain / not done

- Rotation (0x150FE84) and zoom (+0x90) were 0 throughout. The formulas, clamp limits and fine
  offsets are for that case; 0x4E38A0 handles every rotation itself. The name "rotation" is inferred
  from code (0x4F03E0 saves the centre tile, sets it, re-centres on the tile) and not tested.
- Only a 400x400 map: smaller maps change the clamp (0x150FFF0) and probably the 199.
- Other resolutions change cols/rows/half_cols/half_rows: read them, do not hard-code 37/84/15/46.
- The game functions were not called (the agent cannot call them); the agent code below would.
- What `[0xBA6DB4]`/`[0xBA6DB8]` mean exactly (the poll's gate) was not checked.

## Proposed agent commands (not applied, not built)

`bridge/shc-core/src/addresses.rs`, in `pub struct Layout`:

```rust
    /// The main map view (`this` for the view functions). `i32` fields: +0x78 x, +0x7C y (screen
    /// pixels of the left/top edge: x/32 a grid column, y/8 a grid row), +0x80/+0x84 fine
    /// offsets the clamp derives from them, +0x88/+0x8C the view's size in columns/rows, +0x90
    /// zoom, +0xAC/+0xB0 what centring subtracts from a tile's column/row. Found from the scroll
    /// routine 0x438770; checked against the start-of-game centring and screenshots.
    pub view: u32,
    /// `void __thiscall centre_on_tile(view, int x, int y)` (callee pops 8): "go to building"
    /// and event messages call it; sets x/y for the current rotation and clamps.
    pub fn_view_centre: u32,
    /// `void __thiscall clamp(view)`: clamps x/y to the map and writes the fine offsets.
    pub fn_view_clamp: u32,
    /// `i32` map rotation (0, 2, 4, 6); the tile <-> grid formula holds for 0.
    pub view_rotation: u32,
    /// Edge scrolling: the `jg` after GetCursorPos in the mouse poll (0x467B10). `edgescroll off`
    /// writes `edge_off` (a jmp past the four edge tests), `on` puts `edge_orig` back.
    pub edge_site: u32,
    pub edge_orig: [u8; 2],
    pub edge_off: [u8; 2],
```

and in `CRUSADER_11`:

```rust
    view: 0x009A_9C18,
    fn_view_centre: 0x004E_38A0,
    fn_view_clamp: 0x004E_2DF0,
    view_rotation: 0x0150_FE84,
    edge_site: 0x0046_7BE8,
    edge_orig: [0x7F, 0x06],
    edge_off: [0xEB, 0x38],
```

`bridge/shc-agent/src/server.rs`, in `handle`'s match (next to `"poke"`):

```rust
        "view" => {
            // view: report; view X Y: centre on tile X,Y with the game's own function.
            let l = layout()?;
            if req.args.is_empty() {
                return done(view_json(l)?);
            }
            let x = req.int(0, "x")? as i32;
            let y = req.int(1, "y")? as i32;
            can_start(l)?;
            if !on_map(x, y) {
                return Err(format!("tile {x} {y} is not on the map"));
            }
            gamethread::run(move || unsafe {
                let centre: unsafe extern "thiscall" fn(u32, i32, i32) =
                    std::mem::transmute(l.fn_view_centre as usize);
                centre(l.view, x, y);
            })?;
            done(view_json(l)?)
        }
        "scroll" => {
            // scroll DX DY: move the view by DX, DY map tiles (rotation 0), then the game's clamp.
            let l = layout()?;
            let dx = req.int(0, "dx")? as i32;
            let dy = req.int(1, "dy")? as i32;
            can_start(l)?;
            gamethread::run(move || -> Result<(), String> {
                if Ty::I32.read(l.view_rotation) != Some(0) {
                    return Err("scroll needs the normal rotation; use view X Y".into());
                }
                unsafe {
                    let px = (l.view + 0x78) as usize as *mut i32;
                    let py = (l.view + 0x7C) as usize as *mut i32;
                    px.write_volatile(px.read_volatile() + 16 * (dx - dy));
                    py.write_volatile(py.read_volatile() + 8 * (dx + dy));
                    let clamp: unsafe extern "thiscall" fn(u32) = std::mem::transmute(l.fn_view_clamp as usize);
                    clamp(l.view);
                }
                Ok(())
            })??;
            done(view_json(l)?)
        }
        "edgescroll" => {
            let l = layout()?;
            let on = match req.args.first().copied() {
                None => return done(ok().bool("edgescroll", edge_on(l)?).finish()),
                Some("on") => true,
                Some("off") => false,
                Some(other) => return Err(format!("edgescroll takes on or off, not {other:?}")),
            };
            can_start(l)?;
            gamethread::run(move || -> Result<(), String> {
                let now = mem::read(l.edge_site, 2).ok_or("cannot read the game's code")?;
                let (from, to) = if on { (l.edge_off, l.edge_orig) } else { (l.edge_orig, l.edge_off) };
                if now[..] == to[..] {
                    return Ok(());
                }
                if now[..] != from[..] {
                    return Err("the game's code is not what this build expects there".into());
                }
                schedule::patch(l.edge_site, &to)
            })??;
            done(ok().bool("edgescroll", on).finish())
        }
```

helpers (same file, beside `popularity_json`):

```rust
/// Whether tile (x, y) is on the screen grid (rotation 0, 400x400): row r = x + y - 199 in
/// 0..400, column c = x - r/2 in 0..200 (0..201 in odd rows).
fn on_map(x: i32, y: i32) -> bool {
    let r = x + y - 199;
    let c = x - r.div_euclid(2);
    (0..400).contains(&x) && (0..400).contains(&y) && (0..400).contains(&r) && (0..200 + (r & 1)).contains(&c)
}

fn edge_on(l: &Layout) -> Result<bool, String> {
    let now = mem::read(l.edge_site, 2).ok_or("cannot read the game's code")?;
    if now[..] == l.edge_orig[..] {
        Ok(true)
    } else if now[..] == l.edge_off[..] {
        Ok(false)
    } else {
        Err("unexpected code at the edge-scroll site".into())
    }
}

fn view_json(l: &Layout) -> Result<String, String> {
    let f = |off: u32| Ty::I32.read(l.view + off).ok_or("cannot read the view");
    let (x, y, cols, rows, zoom) = (f(0x78)?, f(0x7C)?, f(0x88)?, f(0x8C)?, f(0x90)?);
    let (half_cols, half_rows) = (f(0xAC)?, f(0xB0)?);
    let rot = Ty::I32.read(l.view_rotation).ok_or("cannot read the rotation")?;
    let mut o = ok().int("x", x).int("y", y).int("cols", cols).int("rows", rows)
        .int("rotation", rot).int("zoom", zoom).bool("edgescroll", edge_on(l)?);
    if rot == 0 && zoom == 0 {
        // The tile at the view's centre (inverse of the game's centring).
        let r = y.div_euclid(8) + half_rows;
        let c = x.div_euclid(32) + half_cols;
        let tx = c + r.div_euclid(2);
        o = o.int("tile_x", tx).int("tile_y", r + 199 - tx);
    }
    Ok(o.finish())
}
```

help lines (in the `commands` list):

```rust
    "view [X Y]                    the map view: position, size, the tile at its centre; X Y: centre on that tile (offline only)",
    "scroll DX DY                  move the view by DX, DY map tiles (offline only)",
    "edgescroll [on|off]           mouse-at-the-edge scrolling (2-byte code patch at 0x467BE8); arrow keys keep working (offline only)",
```

Notes: `can_start` matches `poke` (offline game or the menu). `edgescroll` stays until switched
back or the process ends; it is not undone on `unload` unless `unload` is taught to (as with
`families`). A `view X Y` sent while an arrow key is held still scrolls on from the new place.
