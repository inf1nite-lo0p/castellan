//! The pipe server: one client at a time, one JSON line per request line.

use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::FromRawHandle;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use shc_core::addresses::Layout;
use shc_core::json::{array, string};
use shc_core::protocol::{error, ok, Request};
use shc_core::{pipe_name, win};

use crate::gamethread;
use crate::log;
use crate::mem::{self, Area, Candidates, Filter, Store, Ty};
use crate::watch;

const MAX_READ: i64 = 64 * 1024;
const MAX_LISTED: usize = 64;

/// What the connection loop should do after a reply.
enum After {
    Continue,
    Unload,
}

pub fn run() {
    log::line(&format!("agent {} loaded", env!("CARGO_PKG_VERSION")));
    match mem::image() {
        Some((fp, _)) => match fp.build() {
            Some(b) => log::line(&format!("game build: {}", b.name())),
            None => log::line(&format!(
                "unknown game build {fp:?}: reads work, game-specific commands will refuse"
            )),
        },
        None => log::line("could not read the game's PE header"),
    }
    let mut store = Store::new();
    let name = win::wide(&pipe_name(unsafe { win::GetCurrentProcessId() }));
    loop {
        let pipe = unsafe {
            win::CreateNamedPipeW(
                name.as_ptr(),
                win::PIPE_ACCESS_DUPLEX,
                win::PIPE_TYPE_BYTE | win::PIPE_READMODE_BYTE | win::PIPE_WAIT | win::PIPE_REJECT_REMOTE_CLIENTS,
                win::PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                null_mut(),
            )
        };
        if pipe == win::INVALID_HANDLE_VALUE {
            log::line(&format!("CreateNamedPipeW failed: {}", unsafe { win::GetLastError() }));
            std::thread::sleep(std::time::Duration::from_secs(1));
            continue;
        }
        let connected = unsafe { win::ConnectNamedPipe(pipe, null_mut()) } != 0
            || unsafe { win::GetLastError() } == win::ERROR_PIPE_CONNECTED;
        // The File owns the handle from here and closes it when dropped.
        let file = unsafe { File::from_raw_handle(pipe) };
        if !connected {
            continue;
        }
        if let After::Unload = serve(file, &mut store) {
            log::line("unloading");
            unsafe { win::FreeLibraryAndExitThread(crate::module(), 0) };
        }
    }
}

fn serve(file: File, store: &mut Store) -> After {
    let mut out = match file.try_clone() {
        Ok(f) => f,
        Err(_) => return After::Continue,
    };
    for line in BufReader::new(file).lines() {
        let Ok(line) = line else { break };
        let Some(req) = Request::parse(&line) else {
            continue;
        };
        let reply = catch_unwind(AssertUnwindSafe(|| handle(&req, store)))
            .unwrap_or_else(|_| Err("internal error (panic) while handling the command".into()));
        let (text, after) = match reply {
            Ok((text, after)) => (text, after),
            Err(e) => (error(&e), After::Continue),
        };
        if writeln!(out, "{text}").and_then(|_| out.flush()).is_err() {
            break;
        }
        if let After::Unload = after {
            return After::Unload;
        }
    }
    After::Continue
}

fn handle(req: &Request, store: &mut Store) -> Result<(String, After), String> {
    let done = |s: String| Ok((s, After::Continue));
    match req.cmd {
        "ping" => done(ok().bool("pong", true).finish()),
        "help" => done(ok().raw("commands", &array(HELP.iter().map(|h| string(h)))).finish()),
        "info" => {
            let (fp, secs) = mem::image().ok_or("could not read the game's PE header")?;
            let sections = array(secs.iter().map(|s| {
                format!(
                    "{{\"name\":{},\"start\":{},\"size\":{}}}",
                    string(&s.name),
                    s.start,
                    s.size
                )
            }));
            done(
                ok().str("agent", env!("CARGO_PKG_VERSION"))
                    .str("build", fp.build().map(|b| b.name()).unwrap_or("unknown"))
                    .int("pid", unsafe { win::GetCurrentProcessId() } as i64)
                    .int("timestamp", fp.timestamp as i64)
                    .raw("sections", &sections)
                    .str("log", &log::path().display().to_string())
                    .finish(),
            )
        }
        "state" => {
            let l = layout()?;
            let player = match req.args.first() {
                Some(_) => req.int(0, "player")? as u32,
                None => local_player(l)?,
            };
            if local_player(l).ok() != Some(player) {
                others_offline_only(l)?;
            }
            l.block(player)
                .ok_or_else(|| format!("player must be 1..={}", l.max_player))?;
            let mut o = ok()
                .int("player", player as i64)
                .bool("local", local_player(l).ok() == Some(player));
            for (name, at) in [("tick", l.tick), ("year", l.year), ("month", l.month), ("speed", l.speed)] {
                o = match Ty::I32.read(at) {
                    Some(v) => o.int(name, v),
                    None => o.raw(name, "null"),
                };
            }
            for f in l.fields {
                let a = l.addr(player, f.offset).expect("player checked above");
                o = match Ty::I32.read(a) {
                    Some(v) => o.int(f.name, v),
                    None => o.raw(f.name, "null"),
                };
            }
            // The real gold (what building spends); `gold_shown` is the panel's, which lags.
            let gold = l
                .addr(player, l.goods_stock + 4 * l.good_gold)
                .expect("player checked above");
            o = match Ty::I32.read(gold) {
                Some(v) => o.int("gold", v),
                None => o.raw("gold", "null"),
            };
            let goods = |base: u32| {
                let mut g = shc_core::json::Obj::new();
                for good in l.goods {
                    let a = l.addr(player, base + 4 * good.id).expect("player checked above");
                    g = g.int(good.name, Ty::I32.read(a).unwrap_or(-1));
                }
                g.finish()
            };
            o = o
                .raw("stock", &goods(l.goods_stock))
                .raw("pending", &goods(l.goods_pending));
            done(o.finish())
        }
        "tax" => {
            let l = layout()?;
            let level = req.int(0, "level (0..=11; 3 = no taxes)")?;
            if !(0..=11).contains(&level) {
                return Err("tax level must be 0..=11 (0-2 bribes, 3 none, 4-11 taxes)".into());
            }
            offline(l)?;
            let committed = gamethread::run(move || -> Result<i64, String> {
                offline(l)?; // checked again on the game thread, where it cannot change under us
                let player = local_player(l)?;
                let tax = l.addr(player, l.tax).ok_or("no local player")?;
                unsafe {
                    (tax as usize as *mut i32).write_volatile(level as i32);
                    let commit: unsafe extern "C" fn() = std::mem::transmute(l.fn_commit_tax as usize);
                    commit();
                }
                let committed = l.addr(player, l.tax_committed).ok_or("no local player")?;
                Ty::I32
                    .read(committed)
                    .ok_or_else(|| "could not read the tax back".to_string())
            })??;
            if committed != level {
                return Err(format!("the game kept tax level {committed}"));
            }
            done(ok().int("tax", committed).finish())
        }
        "build" => {
            let l = layout()?;
            let ty = req.int(0, "building type (hovel 54, chapel 95, church 96)")?;
            let x = req.int(1, "x (map tile)")?;
            let y = req.int(2, "y (map tile)")?;
            if !(0..=400).contains(&x) || !(0..=400).contains(&y) {
                return Err("x and y must be map tiles, 0..=400".into());
            }
            if l.unsupported_build_types
                .iter()
                .any(|&(a, b)| (a as i64..=b as i64).contains(&ty))
            {
                return Err(format!(
                    "building type {ty} needs extra parameters that are not mapped yet"
                ));
            }
            let (ty, x, y) = (ty as i32, x as i32, y as i32);
            offline(l)?;
            let (player, size, before) = gamethread::run(move || -> Result<(u32, i32, Vec<Record>), String> {
                offline(l)?;
                let player = local_player(l)?;
                unsafe {
                    let size = match placement(l, player as i32, ty, x, y)? {
                        Placement::Allowed(size) => size,
                        Placement::Refused { reason, text } => {
                            return Err(format!("the game refuses {ty} at {x},{y}: {text} (reason {reason})"))
                        }
                    };
                    let afford: unsafe extern "thiscall" fn(u32, i32, i32, i32) -> i32 =
                        std::mem::transmute(l.fn_can_afford as usize);
                    if afford(l.costs, ty, player as i32, 0) == 0 {
                        return Err(format!(
                            "cannot afford building type {ty} (goods must be in your stores)"
                        ));
                    }
                    let before = records(l, Some(player));
                    let p = l.command_params as usize as *mut i32;
                    let param = |i: usize, v: i32| p.add(i).write_volatile(v);
                    let read = |a: u32| (a as usize as *const i32).read_volatile();
                    param(0, x);
                    param(1, y);
                    param(2, ty);
                    param(3, size);
                    param(4, read(l.ui_build_param5));
                    param(5, read(l.ui_build_param6));
                    let queue: unsafe extern "thiscall" fn(u32, i32) = std::mem::transmute(l.fn_queue_command as usize);
                    queue(l.command_queue, l.cmd_build as i32);
                    Ok((player, size, before))
                }
            })??;
            // The game runs the command on its next update; wait for the new record to appear.
            let reply = ok()
                .int("type", ty as i64)
                .int("x", x as i64)
                .int("y", y as i64)
                .int("size", size as i64);
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end {
                std::thread::sleep(Duration::from_millis(50));
                if let Some(r) = records(l, Some(player)).into_iter().find(|r| !before.contains(r)) {
                    return done(
                        reply
                            .bool("placed", true)
                            .int("id", r.id as i64)
                            .int("kind", r.kind)
                            .finish(),
                    );
                }
            }
            // A paused game places it when it resumes.
            done(
                reply
                    .bool("placed", false)
                    .str("note", "queued, but not placed within 3 s (is the game paused?)")
                    .finish(),
            )
        }
        "check" => {
            let l = layout()?;
            let ty = req.int(0, "building type")? as i32;
            let x = req.int(1, "x")? as i32;
            let y = req.int(2, "y")? as i32;
            let verdict = gamethread::run(move || -> Result<Placement, String> {
                let player = local_player(l)? as i32;
                unsafe { placement(l, player, ty, x, y) }
            })??;
            done(match verdict {
                Placement::Allowed(size) => ok().bool("can_build", true).int("size", size as i64).finish(),
                Placement::Refused { reason, text } => ok()
                    .bool("can_build", false)
                    .int("reason", reason)
                    .str("why", &text)
                    .finish(),
            })
        }
        "text" => {
            let l = layout()?;
            let group = req.int(0, "group")?;
            let index = req.int(1, "index")?;
            if !(0..l.text_groups as i64).contains(&group) || !(0..=999).contains(&index) {
                return Err(format!("group must be 0..{} and index 0..=999", l.text_groups));
            }
            let text = gamethread::run(move || unsafe { game_text(l, group as u32, index as u32) })?;
            done(ok().str("text", &text.ok_or("no such text")?).finish())
        }
        "afford" => {
            let l = layout()?;
            let ty = req.int(0, "building type")? as i32;
            let yes = gamethread::run(move || -> Result<bool, String> {
                let player = local_player(l)? as i32;
                let afford: unsafe extern "thiscall" fn(u32, i32, i32, i32) -> i32 =
                    unsafe { std::mem::transmute(l.fn_can_afford as usize) };
                Ok(unsafe { afford(l.costs, ty, player, 0) } != 0)
            })??;
            done(ok().int("type", ty as i64).bool("can_afford", yes).finish())
        }
        "types" => {
            let l = layout()?;
            let found = gamethread::run(move || {
                let size_of: unsafe extern "thiscall" fn(u32, i32) -> i32 =
                    unsafe { std::mem::transmute(l.fn_building_size as usize) };
                (0..256)
                    .filter_map(|t| {
                        let s = unsafe { size_of(l.map, t) };
                        (s >= 0).then(|| format!("[{t},{s}]"))
                    })
                    .collect::<Vec<_>>()
            })?;
            done(
                ok().int("count", found.len() as i64)
                    .raw("types", &array(found))
                    .finish(),
            )
        }
        "buildings" => {
            let l = layout()?;
            let want = match req.args.first() {
                Some(_) => Some(req.int(0, "player")?),
                None => None,
            };
            // Outside offline games only your own buildings are listed.
            let mine = local_player(l).ok().map(|p| p as i64);
            let want = match (want, offline(l).is_ok()) {
                (w, true) => w,
                (None, false) => Some(mine.ok_or("no game in progress")?),
                (Some(w), false) if Some(w) == mine => Some(w),
                (Some(_), false) => return Err(others_offline_only(l).unwrap_err()),
            };
            let rows: Vec<String> = records(l, want.map(|w| w as u32))
                .iter()
                .map(|r| {
                    format!(
                        "{{\"id\":{},\"owner\":{},\"kind\":{},\"x\":{},\"y\":{}}}",
                        r.id, r.owner, r.kind, r.x, r.y
                    )
                })
                .collect();
            done(
                ok().int("count", rows.len() as i64)
                    .raw("buildings", &array(rows))
                    .finish(),
            )
        }
        "restart" => {
            let l = layout()?;
            offline(l)?;
            gamethread::run(move || -> Result<(), String> {
                offline(l)?;
                unsafe {
                    let prepare: unsafe extern "thiscall" fn(u32) = std::mem::transmute(l.fn_prepare_settings as usize);
                    let start: unsafe extern "C" fn(i32) = std::mem::transmute(l.fn_start_game as usize);
                    prepare(l.settings);
                    start(0);
                }
                Ok(())
            })??;
            let name = mem::read(l.map_name, 80).unwrap_or_default();
            let name = String::from_utf8_lossy(name.split(|&b| b == 0).next().unwrap_or(&[])).to_string();
            if req.args.first() == Some(&"nowait") {
                // Reply as soon as the map is loaded, while the starting goods are still counting
                // in: moving the starting stockpile is only possible then (deleting a stockpile
                // loses what is in it).
                let end = Instant::now() + Duration::from_secs(30);
                while Ty::I32.read(l.year).unwrap_or(0) <= 0 && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(20));
                }
                return done(ok().str("map", &name).bool("loaded", Ty::I32.read(l.year).unwrap_or(0) > 0).finish());
            }
            // Starting goods count in over several seconds (gold in steps up to 8 s apart): reply
            // once the map is loaded, no gold is pending and the other pending goods stand still.
            let (settled, gold) = settle(l);
            let o = ok().str("map", &name).bool("settled", settled);
            done(match gold {
                Some(g) => o.int("gold", g).finish(),
                None => o.finish(),
            })
        }
        "maps" => {
            let names = map_files()?;
            done(
                ok().int("count", names.len() as i64)
                    .raw("maps", &array(names.iter().map(|n| string(n))))
                    .finish(),
            )
        }
        "setup" => {
            let l = layout()?;
            let what = req.args.first().copied().unwrap_or("");
            if !what.is_empty() {
                offline(l)?;
            }
            let set = l.settings;
            let st = l.setup;
            match what {
                "" => {}
                "map" => {
                    let want = req.args[1..].join(" ");
                    if want.is_empty() {
                        return Err("missing argument: map name (see `maps`)".into());
                    }
                    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
                    let name = map_files()?
                        .into_iter()
                        .find(|m| squash(m) == squash(&want))
                        .ok_or_else(|| format!("no map called {want:?} in the maps folder (see `maps`)"))?;
                    if name.len() >= st.map_len as usize || !name.is_ascii() {
                        return Err(format!("map name {name:?} does not fit the game's settings"));
                    }
                    gamethread::run(move || unsafe {
                        let at = (set + st.map) as usize as *mut u8;
                        for (i, b) in name.bytes().chain(std::iter::once(0)).enumerate() {
                            at.add(i).write_volatile(b);
                        }
                    })?;
                }
                "position" => {
                    // Where a player starts: one of the map's start positions (0..slots).
                    // Whoever starts there now swaps with them.
                    let player = req.int(1, "player")?;
                    if !(1..=l.max_player as i64).contains(&player) {
                        return Err(format!("player must be 1..={}", l.max_player));
                    }
                    let slot = req.int(2, "position (0..=7)")?;
                    if !(0..st.slots as i64).contains(&slot) {
                        return Err(format!("position must be 0..{}", st.slots));
                    }
                    let (who, slot) = (player as u8 - 1, slot as u32);
                    gamethread::run(move || -> Result<(), String> {
                        let at = |i: u32| (set + st.slot + i) as usize as *mut u8;
                        unsafe {
                            let from = (0..st.slots)
                                .find(|&i| at(i).read_volatile() == who)
                                .ok_or_else(|| format!("player {player} has no start position in this game"))?;
                            let other = at(slot).read_volatile();
                            at(from).write_volatile(other);
                            at(slot).write_volatile(who);
                        }
                        Ok(())
                    })??;
                }
                "lord" | "team" => {
                    let player = req.int(1, "player")?;
                    let (lo, hi) = (1, l.max_player as i64);
                    if !(lo..=hi).contains(&player) {
                        return Err(format!("player must be {lo}..={hi}"));
                    }
                    let p = player as u32;
                    let in_game = Ty::U8.read(set + st.team + p).ok_or("cannot read the settings")? != 255;
                    if !in_game {
                        return Err(format!(
                            "player {p} is not in this game (adding players is not mapped yet)"
                        ));
                    }
                    let lord_at = set + st.lord + 4 * p;
                    if what == "lord" {
                        let arg = req.str(2, "lord (number or name, e.g. 7 or sultan)")?;
                        if Ty::I32.read(lord_at) == Some(0) {
                            return Err(format!("player {p} is a human player"));
                        }
                        let lord = match shc_core::protocol::parse_int(arg) {
                            Some(n) if (1..=st.lords as i64).contains(&n) => n as i32,
                            Some(_) => return Err(format!("lord must be 1..={}", st.lords)),
                            None => {
                                let names = gamethread::run(move || lord_names(l))?;
                                let i = names
                                    .iter()
                                    .position(|n| n.eq_ignore_ascii_case(arg))
                                    .ok_or_else(|| format!("no lord called {arg:?}; lords: {}", names.join(", ")))?;
                                i as i32 + 1
                            }
                        };
                        gamethread::run(move || unsafe { (lord_at as usize as *mut i32).write_volatile(lord) })?;
                    } else {
                        // Starting a skirmish puts every team back to 0 (checked: both set to 1, both
                        // 0 in the game after `restart`); refuse until the real source is found.
                        return Err("teams are reset when a skirmish starts; not supported yet".into());
                    }
                }
                _ => {
                    return Err(format!(
                        "setup takes map NAME, lord PLAYER LORD, position PLAYER POS or team PLAYER TEAM, not {what:?}"
                    ))
                }
            }
            // Show the settings as they are now; `restart` starts a game with them.
            let names = gamethread::run(move || lord_names(l))?;
            let map = mem::read(set + st.map, st.map_len).unwrap_or_default();
            let map = String::from_utf8_lossy(map.split(|&b| b == 0).next().unwrap_or(&[])).to_string();
            let mut players = Vec::new();
            for p in 1..=l.max_player {
                if Ty::U8.read(set + st.team + p) == Some(255) {
                    continue;
                }
                let lord = Ty::I32.read(set + st.lord + 4 * p).unwrap_or(-1);
                let team = Ty::U8.read(set + st.team + p).unwrap_or(-1);
                let position = (0..st.slots)
                    .find(|&i| Ty::U8.read(set + st.slot + i) == Some(p as i64 - 1))
                    .map_or(-1, |i| i as i64);
                let name = match lord {
                    0 => "human".to_string(),
                    n => names.get(n as usize - 1).cloned().unwrap_or_else(|| "?".into()),
                };
                players.push(format!(
                    "{{\"player\":{p},\"lord\":{lord},\"name\":{},\"position\":{position},\"team\":{team}}}",
                    string(&name)
                ));
            }
            done(
                ok().str("map", &map)
                    .raw("players", &array(players))
                    .str("note", "restart starts a game with these")
                    .finish(),
            )
        }
        "costs" => {
            // What every building kind costs: [kind, name, wood, stone, iron, pitch, gold].
            let l = layout()?;
            let rows = gamethread::run(move || {
                let mut rows = Vec::new();
                for k in 0..l.building_kinds {
                    let c: Vec<i64> =
                        (0..5).map(|i| Ty::I32.read(l.building_costs + k * 20 + 4 * i).unwrap_or(0)).collect();
                    if c.iter().all(|&v| v == 0) {
                        continue;
                    }
                    let name = unsafe { game_text(l, l.kind_text, k) }.unwrap_or_default();
                    let name = name.trim_start_matches("This was ").trim_start_matches("an ").trim_start_matches("a ");
                    rows.push(format!(
                        "[{k},{},{},{},{},{},{}]",
                        string(name), c[0], c[1], c[2], c[3], c[4]
                    ));
                }
                rows
            })?;
            done(ok().str("columns", "kind name wood stone iron pitch gold").raw("costs", &array(rows)).finish())
        }
        "prices" => {
            // Market prices: [good, name, buy price for 5, sell price for 5].
            let l = layout()?;
            let rows = gamethread::run(move || {
                let mut rows = Vec::new();
                for g in 0..25u32 {
                    let buy = Ty::I32.read(l.prices + g * 8).unwrap_or(0);
                    let sell = Ty::I32.read(l.prices + g * 8 + 4).unwrap_or(0);
                    if buy == 0 && sell == 0 {
                        continue;
                    }
                    let name = unsafe { game_text(l, l.goods_text, g) }.unwrap_or_default();
                    rows.push(format!("[{g},{},{buy},{sell}]", string(&name)));
                }
                rows
            })?;
            done(
                ok().str("columns", "good name buy5 sell5")
                    .str("note", "buying is 5 units a click; selling is all if under 5, else 5, 10, 20 or 50 from 5, 50, 100, 200 held")
                    .raw("prices", &array(rows))
                    .finish(),
            )
        }
        "popularity" => {
            // The scribe's popularity report: each factor as the game computes it, in points.
            let l = layout()?;
            let player = match req.args.first() {
                Some(_) => {
                    let p = req.int(0, "player")? as u32;
                    if p != local_player(l)? {
                        others_offline_only(l)?;
                    }
                    p
                }
                None => local_player(l)?,
            };
            let f = l.popularity;
            let read = |off: u32| l.addr(player, off).and_then(|a| Ty::I32.read(a)).ok_or("no such player");
            let people = read(f.people)?;
            let gold = l.addr(player, l.goods_stock + 4 * l.good_gold).and_then(|a| Ty::I32.read(a)).unwrap_or(0);
            let step = |v: i64, at: [i64; 4]| at.iter().filter(|&&t| v >= t).count() as i64 * 2;
            let (food, tax, crowding, fear, religion, ale);
            let coverage;
            if people == 0 {
                (food, tax, crowding, fear, religion, ale, coverage) = (0, 0, 0, 0, 0, 0, 0);
            } else {
                let rations = read(f.rations)?;
                let base = if read(f.food)? == 0 {
                    -8
                } else {
                    match rations {
                        0 => -8,
                        1 => -4,
                        2 => 0,
                        3 => 4,
                        4 => 8,
                        _ => 0,
                    }
                };
                let kinds = read(f.food_kinds)?;
                food = base + if (2..=4).contains(&kinds) { kinds - 1 } else { 0 };
                let level = read(f.tax)?;
                tax = if read(l.tax)? < 3 && gold <= 0 {
                    1
                } else {
                    [7, 5, 3, 1, -2, -4, -6, -8, -12, -16, -20, -24].get(level as usize).copied().unwrap_or(-24)
                };
                let used = read(f.crowding)?;
                crowding = -2 * [100, 120, 140, 160, 180].iter().filter(|&&t| used > t).count() as i64;
                fear = read(f.fear)?;
                religion = step(read(f.religion)?, [25, 50, 75, 95])
                    + if read(f.church)? != 0 { 1 } else { 0 }
                    + if read(f.cathedral)? != 0 { 2 } else { 0 };
                coverage = (read(f.inns)? * 3000 / people).clamp(0, 100);
                ale = step(coverage, [25, 50, 75, 100]);
            }
            done(
                ok().int("player", player as i64)
                    .int("food", food)
                    .int("tax", tax)
                    .int("crowding", crowding)
                    .int("fear", fear)
                    .int("religion", religion)
                    .int("ale", ale)
                    .int("total", food + tax + crowding + fear + religion + ale)
                    .int("ale_coverage", coverage)
                    .int("inns_serving", read(f.inns).unwrap_or(0))
                    .int("people", people)
                    .int("good_things", read(f.good_things).unwrap_or(0))
                    .int("bad_things", read(f.bad_things).unwrap_or(0))
                    .int("things_per_fear_level", people / 16 + 1)
                    .int("work_speed", read(f.work_speed).unwrap_or(100))
                    .finish(),
            )
        }
        "market" => {
            // market buy|sell GOOD [BATCHES]: trade like the marketplace panel, one batch per
            // click. Refused without a marketplace, as the game's UI would.
            let l = layout()?;
            let side = match req.str(0, "buy or sell")? {
                "buy" => 0,
                "sell" => 1,
                other => return Err(format!("market takes buy or sell, not {other:?}")),
            };
            let good = good_arg(l, req.str(1, "good (name or number)")?)?;
            let batches = if req.args.len() > 2 { req.int(2, "batches")? } else { 1 };
            if !(1..=50).contains(&batches) {
                return Err("batches must be 1..=50".into());
            }
            offline(l)?;
            let (player, before) = gamethread::run(move || -> Result<(u32, (i64, i64)), String> {
                offline(l)?;
                let player = local_player(l)?;
                if !records(l, Some(player)).iter().any(|r| r.kind == l.market_kind as i64) {
                    return Err("you have no marketplace (build type 77)".into());
                }
                let before = stock(l, player, good.id);
                for _ in 0..batches {
                    queue(l, l.cmd_market, &[side, good.id as i32]);
                }
                Ok((player, before))
            })??;
            // The game trades on its next updates.
            std::thread::sleep(Duration::from_millis(400));
            let after = stock(l, player, good.id);
            done(
                ok().str("good", good.name)
                    .int("batches", batches)
                    .int("gold_change", after.0 - before.0)
                    .int("goods_change", after.1 - before.1)
                    .int("gold", after.0)
                    .int(good.name, after.1)
                    .finish(),
            )
        }
        "sleep" => {
            // sleep KIND on|off: every building of a kind sleeps or wakes together (the game's
            // ZZZ button). Without on/off, say whether that kind is asleep; with no KIND, list.
            let l = layout()?;
            let player = local_player(l)?;
            let flag = move |kind: u32| l.addr(player, l.sleep_flags + kind).and_then(|a| Ty::U8.read(a));
            if req.args.is_empty() {
                let asleep: Vec<String> =
                    (0..l.sleep_kinds).filter(|&k| flag(k) == Some(1)).map(|k| k.to_string()).collect();
                return done(ok().raw("asleep", &array(asleep)).finish());
            }
            let kind = req.int(0, "building kind (as `buildings` shows it)")?;
            if !(0..l.sleep_kinds as i64).contains(&kind) {
                return Err(format!("kind must be 0..{}", l.sleep_kinds));
            }
            let kind = kind as u32;
            let want = match req.args.get(1).copied() {
                None => return done(ok().int("kind", kind as i64).bool("asleep", flag(kind) == Some(1)).finish()),
                Some("on") => 1,
                Some("off") => 0,
                Some(other) => return Err(format!("sleep takes on or off, not {other:?}")),
            };
            offline(l)?;
            gamethread::run(move || -> Result<(), String> {
                offline(l)?;
                if flag(kind) != Some(want) {
                    queue(l, l.cmd_sleep, &[kind as i32]);
                }
                Ok(())
            })??;
            let end = Instant::now() + Duration::from_secs(3);
            while flag(kind) != Some(want) && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(50));
            }
            let now = flag(kind) == Some(1);
            if now != (want == 1) {
                return Err("the game did not change it within 3 s (is the game paused?)".into());
            }
            done(ok().int("kind", kind as i64).bool("asleep", now).finish())
        }
        "delete" => {
            // delete ID: remove one of your buildings, as the delete tool does (half its cost
            // comes back).
            let l = layout()?;
            let id = req.int(0, "building id (from `buildings`)")?;
            let last = Ty::I32.read(l.buildings).unwrap_or(0) as i64;
            if !(1..=last).contains(&id) {
                return Err(format!("no building {id}"));
            }
            let id = id as u32;
            let rec = l.buildings + id * l.building_stride;
            offline(l)?;
            let stamp = gamethread::run(move || -> Result<i64, String> {
                offline(l)?;
                let player = local_player(l)?;
                if Ty::I16.read(rec + l.building.owner) != Some(player as i64) {
                    return Err(format!("building {id} is not yours"));
                }
                let stamp = Ty::I32.read(rec + l.building.stamp).ok_or("cannot read the building")?;
                // Ask the delete tool's own check, at the building's tile: some buildings (the
                // keep and its parts) cannot be deleted, and the command does not check.
                let x = Ty::I16.read(rec + l.building.x).unwrap_or(-1) as i32;
                let y = Ty::I16.read(rec + l.building.y).unwrap_or(-1) as i32;
                let read = |a: u32| Ty::I32.read(a).unwrap_or(-1);
                let blocked = l.map + l.placement_blocked;
                let (refused, reason, target) = unsafe {
                    let hover = l.hover_building as usize as *mut i32;
                    let was = hover.read_volatile();
                    hover.write_volatile(id as i32);
                    ((blocked + 4) as usize as *mut i32).write_volatile(0);
                    ((l.map + l.delete_target) as usize as *mut i32).write_volatile(0);
                    let check: unsafe extern "thiscall" fn(u32, i32, i32, i32) =
                        std::mem::transmute(l.fn_check_delete as usize);
                    check(l.map, player as i32, x, y);
                    hover.write_volatile(was);
                    (read(blocked), read(blocked + 4), read(l.map + l.delete_target))
                };
                if refused != 0 {
                    let text = match u32::try_from(reason) {
                        Ok(r) if r == l.placement_reason_alt => unsafe { game_text(l, l.placement_text_alt.0, l.placement_text_alt.1) },
                        Ok(r) if r > 0 && r < 1000 => unsafe { game_text(l, l.placement_text, r) },
                        _ => None,
                    };
                    return Err(format!(
                        "the game will not delete building {id}: {}",
                        text.unwrap_or_else(|| "the delete tool refuses it (no message)".into())
                    ));
                }
                if target != id as i64 {
                    return Err(format!("the delete tool would not pick building {id} (it picks {target})"));
                }
                queue(l, l.cmd_delete, &[id as i32, l.delete_param as i32, stamp as i32]);
                Ok(stamp)
            })??;
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end {
                std::thread::sleep(Duration::from_millis(50));
                if Ty::I32.read(rec + l.building.stamp) != Some(stamp) || !records(l, None).iter().any(|r| r.id == id) {
                    return done(ok().int("id", id as i64).bool("deleted", true).finish());
                }
            }
            done(ok().int("id", id as i64).bool("deleted", false).str("note", "queued, but still there after 3 s (is the game paused?)").finish())
        }
        "command" => {
            // Low-level: queue player command ID with up to six parameters, exactly as the UI
            // does. For finding out what commands do; offline games only, like every write.
            let l = layout()?;
            let id = req.int(0, "command id")?;
            if !(0..l.command_count as i64).contains(&id) {
                return Err(format!("command id must be 0..{}", l.command_count));
            }
            if req.args.len() > 7 {
                return Err("at most six parameters".into());
            }
            let mut params = [0i32; 6];
            for (i, p) in params.iter_mut().enumerate().take(req.args.len() - 1) {
                *p = req.int(i + 1, "parameter")? as i32;
            }
            offline(l)?;
            gamethread::run(move || -> Result<(), String> {
                offline(l)?;
                local_player(l)?;
                unsafe {
                    let p = l.command_params as usize as *mut i32;
                    for (i, v) in params.iter().enumerate() {
                        p.add(i).write_volatile(*v);
                    }
                    let queue: unsafe extern "thiscall" fn(u32, i32) =
                        std::mem::transmute(l.fn_queue_command as usize);
                    queue(l.command_queue, id as i32);
                }
                Ok(())
            })??;
            done(ok().int("id", id).finish())
        }
        "speed" => {
            let l = layout()?;
            let speed = req.int(0, "speed (20..=100000)")?;
            // The game's +/- keys stop at 90; it runs above that too (more ticks per second),
            // which is for training only: real games are played at 90 or less.
            if !(20..=100000).contains(&speed) {
                return Err("speed must be 20..=100000 (the game's own keys go 20..=90)".into());
            }
            offline(l)?;
            let now = gamethread::run(move || -> Result<i64, String> {
                offline(l)?;
                unsafe { (l.speed as usize as *mut i32).write_volatile(speed as i32) };
                Ty::I32
                    .read(l.speed)
                    .ok_or_else(|| "could not read the speed back".to_string())
            })??;
            done(ok().int("speed", now).finish())
        }
        "rations" => {
            let l = layout()?;
            let level = req.int(0, "level (0 none, 1 half, 2 normal, 3 extra, 4 double)")?;
            if !(0..=4).contains(&level) {
                return Err("rations must be 0..=4 (0 none, 1 half, 2 normal, 3 extra, 4 double)".into());
            }
            offline(l)?;
            let now = gamethread::run(move || -> Result<i64, String> {
                offline(l)?;
                let player = local_player(l)?;
                unsafe {
                    let set: unsafe extern "C" fn(i32) = std::mem::transmute(l.fn_set_rations as usize);
                    set(level as i32);
                }
                let at = l.addr(player, l.rations).ok_or("no local player")?;
                Ty::I32
                    .read(at)
                    .ok_or_else(|| "could not read the rations back".to_string())
            })??;
            if now != level {
                return Err(format!("the game kept rations at {now}"));
            }
            done(ok().int("rations", now).finish())
        }
        "read" => {
            let addr = addr(req, 0)?;
            let len = req.int(1, "length")?;
            if !(1..=MAX_READ).contains(&len) {
                return Err(format!("length must be 1..={MAX_READ}"));
            }
            let bytes = mem::read(addr, len as u32).ok_or("memory not readable")?;
            let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            done(ok().int("addr", addr as i64).str("hex", &hex).finish())
        }
        "peek" => {
            let ty = ty(req, 0)?;
            if req.args.len() < 2 {
                return Err("usage: peek TYPE ADDR [ADDR...]".into());
            }
            let vals = (1..req.args.len())
                .map(|i| Ok(ty.read(addr(req, i)?).map_or("null".to_string(), |v| v.to_string())))
                .collect::<Result<Vec<_>, String>>()?;
            done(ok().raw("values", &array(vals)).finish())
        }
        "scan" => {
            let name = req.str(0, "name")?;
            let ty = ty(req, 1)?;
            let value = req.int(2, "value")?;
            let area = match req.args.get(3).copied() {
                None | Some("static") => Area::Static,
                Some("all") => Area::All,
                Some(a) => return Err(format!("area must be static or all, not {a:?}")),
            };
            let c = Candidates::scan(ty, value, area)?;
            let others: usize = store
                .iter()
                .filter(|(k, _)| k.as_str() != name)
                .map(|(_, c)| c.hits.len())
                .sum();
            if others + c.hits.len() > mem::MAX_HITS * 2 {
                return Err(
                    "saved scans hold too many candidates; narrow them with keep or drop some with forget".into(),
                );
            }
            let reply = listing(&c).int("count", c.hits.len() as i64).finish();
            store.insert(name.to_string(), c);
            done(reply)
        }
        "keep" => {
            let name = req.str(0, "name")?;
            let how = req.str(1, "value, changed, same, up or down")?;
            let filter = Filter::parse(how).ok_or_else(|| format!("bad filter {how:?}"))?;
            let c = store.get_mut(name).ok_or_else(|| format!("no scan named {name:?}"))?;
            let n = c.keep(filter);
            done(listing(c).int("count", n as i64).finish())
        }
        "list" => {
            let name = req.str(0, "name")?;
            let c = store.get(name).ok_or_else(|| format!("no scan named {name:?}"))?;
            done(listing(c).int("count", c.hits.len() as i64).finish())
        }
        "forget" => {
            let name = req.str(0, "name")?;
            done(ok().bool("forgot", store.remove(name).is_some()).finish())
        }
        "watch" => {
            let l = layout()?;
            match req.args.first().copied() {
                Some("on") => {
                    let n = gamethread::run(move || watch::install(l))??;
                    return done(ok().bool("watching", true).int("handlers", n as i64).finish());
                }
                Some("off") => gamethread::run(move || watch::uninstall(l))?,
                Some(other) => return Err(format!("watch takes on or off, not {other:?}")),
                None => {}
            }
            let seen = watch::take();
            let rows = seen.iter().map(|c| {
                format!(
                    "{{\"seq\":{},\"id\":{},\"params\":[{}]}}",
                    c.seq,
                    c.id,
                    c.params.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",")
                )
            });
            done(
                ok().bool("watching", watch::watching())
                    .raw("commands", &array(rows))
                    .finish(),
            )
        }
        "unload" => {
            // The game must not call into this DLL once it is gone: put the handlers back first.
            if let Ok(l) = layout() {
                gamethread::run(move || watch::uninstall(l))?;
            }
            gamethread::uninstall()?;
            Ok((ok().bool("unloading", true).finish(), After::Unload))
        }
        other => Err(format!("unknown command {other:?}; try help")),
    }
}

const HELP: &[&str] = &[
    "ping",
    "info                          build, sections, log path",
    "state [PLAYER]                a player's tax, people, popularity, gold, goods (default: you)",
    "build TYPE X Y                place a building through the game's own build command; waits until placed (offline only)",
    "check TYPE X Y                ask the game whether TYPE can be placed at X Y, and why not",
    "afford TYPE                   ask the game whether you can pay for TYPE now",
    "types                         placeable building types and their sizes: [type, size]",
    "buildings [PLAYER]            list building records: id, owner, kind, x, y",
    "restart [nowait]              start the current map again with the same settings; waits for the starting goods unless nowait (offline only)",
    "maps                          the maps in the game's maps folder",
    "setup                         the skirmish settings restart uses: map, players' lords and teams",
    "setup map NAME | lord PLAYER LORD | position PLAYER POS | team PLAYER TEAM   change them (offline only)",
    "speed N                       set the game speed: 20..=90 like the game, up to 100000 for training (offline only)",
    "costs                         every building kind's cost: wood, stone, iron, pitch, gold",
    "prices                        market prices: buy and sell price for 5 units",
    "popularity [PLAYER]           the scribe's popularity factors, in points, and ale coverage",
    "market buy|sell GOOD [N]      trade N batches at your marketplace (offline only)",
    "sleep [KIND [on|off]]         put every building of a kind to sleep or wake it, like ZZZ (offline only)",
    "delete ID                     delete one of your buildings; half its cost comes back (offline only)",
    "rations LEVEL                 set rations: 0 none, 1 half, 2 normal, 3 extra, 4 double (offline only)",
    "tax LEVEL                     set your tax: 0-2 bribes, 3 none, 4-11 taxes (offline only)",
    "text GROUP INDEX              a string from the game's text file",
    "read ADDR LEN                 raw bytes as hex",
    "peek TYPE ADDR...             values (TYPE: i32 i16 u16 u8)",
    "scan NAME TYPE VALUE [static|all]   start a value search",
    "keep NAME VALUE|changed|same|up|down   narrow it",
    "list NAME                     show candidates",
    "forget NAME",
    "watch on|off                  note every command the game runs (its id and parameters)",
    "watch                         the commands noted since the last `watch`",
    "unload                        remove the agent from the game",
];

/// Candidates are listed (address and current value) once few enough remain.
fn listing(c: &Candidates) -> shc_core::json::Obj {
    let r = ok();
    if c.hits.len() > MAX_LISTED {
        return r;
    }
    r.raw("hits", &array(c.hits.iter().map(|(a, v)| format!("[{a},{v}]"))))
}

fn addr(req: &Request, i: usize) -> Result<u32, String> {
    let a = req.int(i, "address")?;
    u32::try_from(a).map_err(|_| format!("address out of range: {a}"))
}

fn ty(req: &Request, i: usize) -> Result<Ty, String> {
    let s = req.str(i, "type")?;
    Ty::parse(s).ok_or_else(|| format!("type must be i32, i16, u16 or u8, not {s:?}"))
}

fn layout() -> Result<&'static Layout, String> {
    let (fp, _) = mem::image().ok_or("could not read the game's PE header")?;
    let build = fp.build().ok_or("unknown game build: no address table for it")?;
    Ok(shc_core::addresses::layout(build))
}

fn local_player(l: &Layout) -> Result<u32, String> {
    let p = Ty::I32.read(l.local_player).ok_or("cannot read the local player")?;
    u32::try_from(p)
        .ok()
        .filter(|p| l.block(*p).is_some())
        .ok_or_else(|| format!("no game in progress (local player {p})"))
}

/// Other players' towns are only shown in offline games: online they would be a map hack.
fn others_offline_only(l: &Layout) -> Result<(), String> {
    offline(l).map_err(|_| "other players' towns are only shown in offline games".to_string())
}

/// Refuse unless the game is in a mode confirmed to be offline.
fn offline(l: &Layout) -> Result<(), String> {
    let mode = Ty::I32.read(l.game_mode).ok_or("cannot read the game mode")?;
    if l.offline_modes.iter().any(|&m| m as i64 == mode) {
        Ok(())
    } else {
        Err(format!(
            "refused: game mode {mode} is not a confirmed offline mode (commands never run in multiplayer)"
        ))
    }
}

/// What the game's placement rules say about one spot.
enum Placement {
    Allowed(i32),
    Refused { reason: i64, text: String },
}

/// Ask the game's own placement check about `ty` at `x`,`y`, the way the build menu does.
///
/// # Safety
/// Game thread only.
unsafe fn placement(l: &Layout, player: i32, ty: i32, x: i32, y: i32) -> Result<Placement, String> {
    let size_of: unsafe extern "thiscall" fn(u32, i32) -> i32 = std::mem::transmute(l.fn_building_size as usize);
    let size = size_of(l.map, ty);
    if size < 0 {
        return Err(format!("building type {ty} cannot be placed"));
    }
    let check: unsafe extern "thiscall" fn(u32, i32, i32, i32, i32, i32) =
        std::mem::transmute(l.fn_check_placement as usize);
    // The check writes a reason only when it has a message; clear it first, as the build menu
    // does (0x43CF2F), so a refusal without one does not show the last one.
    ((l.map + l.placement_blocked + 4) as usize as *mut i32).write_volatile(0);
    check(l.map, player, x, y, ty, size);
    let blocked = Ty::I32.read(l.map + l.placement_blocked).unwrap_or(1);
    if blocked == 0 {
        return Ok(Placement::Allowed(size));
    }
    let reason = Ty::I32.read(l.map + l.placement_blocked + 4).unwrap_or(-1);
    let text = match u32::try_from(reason) {
        Ok(r) if r == l.placement_reason_alt => game_text(l, l.placement_text_alt.0, l.placement_text_alt.1),
        Ok(r) if r < 1000 => game_text(l, l.placement_text, r),
        _ => None,
    };
    let text = match text {
        Some(t) if reason != 0 => t,
        // The game shows only a red footprint: ground taken (buildings, people, rock) or unusable.
        _ => "the ground is taken or unsuitable here (the game gives no message)".into(),
    };
    Ok(Placement::Refused { reason, text })
}

/// A string from the game's text file, as the game itself looks it up.
///
/// # Safety
/// Game thread only; `group` and `index` must be in the ranges the game uses.
unsafe fn game_text(l: &Layout, group: u32, index: u32) -> Option<String> {
    let text: unsafe extern "thiscall" fn(u32, i32, i32) -> u32 = std::mem::transmute(l.fn_text as usize);
    let mut at = text(l.text, group as i32, index as i32);
    let mut out = Vec::new();
    // Byte by byte: a string near the end of a page must not fail a longer read.
    while out.len() < 512 {
        match mem::read(at, 1)?[0] {
            0 => break,
            b => out.push(b),
        }
        at += 1;
    }
    // The text file is Windows-1252; its ASCII range is all the game's English text uses.
    Some(out.iter().map(|&b| b as char).collect::<String>().trim().to_string())
}

/// One building record, as the `buildings` command lists it.
#[derive(PartialEq)]
struct Record {
    id: u32,
    owner: i64,
    kind: i64,
    x: i64,
    y: i64,
}

/// Queue player command `id` with `params` (the rest zero), as the UI does. Game thread only.
fn queue(l: &Layout, id: u32, params: &[i32]) {
    unsafe {
        let p = l.command_params as usize as *mut i32;
        for i in 0..6 {
            p.add(i).write_volatile(params.get(i).copied().unwrap_or(0));
        }
        let queue: unsafe extern "thiscall" fn(u32, i32) = std::mem::transmute(l.fn_queue_command as usize);
        queue(l.command_queue, id as i32);
    }
}

/// A player's real gold and stock of `good`.
fn stock(l: &Layout, player: u32, good: u32) -> (i64, i64) {
    let read = |g: u32| l.addr(player, l.goods_stock + 4 * g).and_then(|a| Ty::I32.read(a)).unwrap_or(-1);
    (read(l.good_gold), read(good))
}

/// A good by name (`wood`, `metal_armor`) or number.
fn good_arg(l: &'static Layout, arg: &str) -> Result<&'static shc_core::addresses::Good, String> {
    l.goods
        .iter()
        .find(|g| g.name.eq_ignore_ascii_case(arg) || shc_core::protocol::parse_int(arg) == Some(g.id as i64))
        .ok_or_else(|| {
            let names: Vec<&str> = l.goods.iter().map(|g| g.name).collect();
            format!("no good {arg:?}; goods: {}", names.join(", "))
        })
}

/// The building records in use, optionally only one player's.
fn records(l: &Layout, owner: Option<u32>) -> Vec<Record> {
    let last = Ty::I32.read(l.buildings).unwrap_or(0);
    (1..=last.clamp(0, 10_000) as u32)
        .filter_map(|id| {
            let rec = l.buildings + id * l.building_stride;
            let word = |off: u32| Ty::I16.read(rec + off).unwrap_or(-1);
            let r = Record {
                id,
                owner: word(l.building.owner),
                kind: word(l.building.kind),
                x: word(l.building.x),
                y: word(l.building.y),
            };
            owner.map_or(true, |o| r.owner == o as i64).then_some(r)
        })
        .collect()
}

/// Wait (up to 30 s) until a freshly started game has its starting goods: the map is loaded
/// (the year is set), no gold is pending and the pending goods have not moved for a second.
/// Returns whether it settled, and the gold then.
fn settle(l: &Layout) -> (bool, Option<i64>) {
    let pending = || -> Option<Vec<i64>> {
        if Ty::I32.read(l.year)? <= 0 {
            return None; // still loading
        }
        let p = local_player(l).ok()?;
        (0..32)
            .map(|g| Ty::I32.read(l.addr(p, l.goods_pending + 4 * g)?))
            .collect()
    };
    let gold = |shown: bool| {
        let p = local_player(l).ok()?;
        let at = match shown {
            true => l.addr(p, l.field("gold_shown")?.offset)?,
            false => l.addr(p, l.goods_stock + 4 * l.good_gold)?,
        };
        Ty::I32.read(at)
    };
    let (end, mut last, mut still) = (Instant::now() + Duration::from_secs(30), None, 0);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
        let now = pending();
        // The panel's gold also catches up, so a reader of either sees the final amount.
        let gold_in = now.as_ref().is_some_and(|p| p[l.good_gold as usize] == 0) && gold(true) == gold(false);
        still = if gold_in && now == last { still + 1 } else { 0 };
        last = now;
        if still >= 10 {
            return (true, gold(false));
        }
    }
    (false, gold(false))
}

/// The maps in the game's `maps` folder, without `.map`, sorted.
fn map_files() -> Result<Vec<String>, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find the game folder: {e}"))?;
    let dir = exe.with_file_name("maps");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map_err(|e| format!("cannot list {}: {e}", dir.display()))?
        .filter_map(|e| {
            let name = e.ok()?.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".map").or_else(|| name.strip_suffix(".MAP"))?;
            Some(stem.to_string())
        })
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    Ok(names)
}

/// The AI lords' names, lord 1 first, from the game's text.
fn lord_names(l: &Layout) -> Vec<String> {
    let (group, first, step) = l.setup.lord_text;
    (1..=l.setup.lords)
        .map(|n| unsafe { game_text(l, group, first + step * n) }.unwrap_or_else(|| format!("lord {n}")))
        .collect()
}
