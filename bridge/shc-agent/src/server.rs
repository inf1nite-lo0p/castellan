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

use crate::actions::{Action, Outcome};
use crate::gamethread;
use crate::schedule;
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
            done(state_json(l, player))
        }
        "tax" => {
            let l = layout()?;
            let action = Action::parse(l, req)?.ok_or("not an action")?;
            offline(l)?;
            let out = gamethread::run(move || action.apply(l))??;
            done(out.json())
        }
        "build" => {
            let l = layout()?;
            let action = Action::parse(l, req)?.ok_or("not an action")?;
            offline(l)?;
            let out = gamethread::run(move || action.apply(l))??;
            let Outcome::Build { player, size, before, .. } = out else { unreachable!() };
            let (ty, x, y) = (req.int(0, "type")?, req.int(1, "x")?, req.int(2, "y")?);
            // The game runs the command on its next update; wait for the new record to appear.
            let reply = ok().int("type", ty).int("x", x).int("y", y).int("size", size as i64);
            let end = Instant::now() + Duration::from_secs(3);
            while Instant::now() < end {
                std::thread::sleep(Duration::from_millis(50));
                if let Some(r) = records(l, Some(player)).into_iter().find(|r| !before.contains(r)) {
                    return done(reply.bool("placed", true).int("id", r.id as i64).int("kind", r.kind).finish());
                }
            }
            // A paused game places it when it resumes.
            done(reply.bool("placed", false).str("note", "queued, but not placed within 3 s (is the game paused?)").finish())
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
                        "{{\"id\":{},\"owner\":{},\"kind\":{},\"x\":{},\"y\":{},\"stamp\":{},\"workers_need\":{},\"workers\":{}}}",
                        r.id, r.owner, r.kind, r.x, r.y, r.stamp, r.need, r.have
                    )
                })
                .collect();
            done(
                ok().int("count", rows.len() as i64)
                    .raw("buildings", &array(rows))
                    .finish(),
            )
        }
        "units" => {
            let l = layout()?;
            let want = match req.args.first() {
                Some(_) => Some(req.int(0, "player")?),
                None => None,
            };
            // Outside offline games only your own units are listed, like buildings.
            let mine = local_player(l).ok().map(|p| p as i64);
            let want = match (want, offline(l).is_ok()) {
                (w, true) => w,
                (None, false) => Some(mine.ok_or("no game in progress")?),
                (Some(w), false) if Some(w) == mine => Some(w),
                (Some(_), false) => return Err(others_offline_only(l).unwrap_err()),
            };
            let rows: Vec<String> = units(l, want.map(|w| w as u32))
                .iter()
                .map(|u| {
                    format!(
                        "{{\"id\":{},\"owner\":{},\"kind\":{},\"x\":{},\"y\":{}}}",
                        u.id, u.owner, u.kind, u.x, u.y
                    )
                })
                .collect();
            done(ok().int("count", rows.len() as i64).raw("units", &array(rows)).finish())
        }
        "screen" => {
            // screen: the screen shown; screen N: switch the front end to screen N (from the menus
            // of an offline game only, never in a game).
            let l = layout()?;
            if !req.args.is_empty() {
                let n = req.int(0, "screen")?;
                if !(1..=0x3ea).contains(&n) {
                    return Err("screen must be 1..=1002".into());
                }
                can_start(l)?;
                if Ty::I32.read(l.game_mode) != Some(0) {
                    return Err("only from the menus (use quit first)".into());
                }
                gamethread::run(move || unsafe {
                    let set: unsafe extern "thiscall" fn(u32, i32, i32) = std::mem::transmute(l.fn_screen as usize);
                    set(l.screens, n as i32, 0);
                })?;
                std::thread::sleep(Duration::from_millis(300));
            }
            done(ok().int("screen", Ty::I32.read(l.screens + 0x18).unwrap_or(-1)).int("game_mode", Ty::I32.read(l.game_mode).unwrap_or(-1)).finish())
        }
        "lobby" => {
            // Open the offline skirmish lobby the way the menu does (from the main menu only):
            // `restart` then starts games with the lobby's setup, as a real skirmish does.
            let l = layout()?;
            can_start(l)?;
            if Ty::I32.read(l.game_mode) != Some(0) {
                return Err("only from the main menu (use quit first)".into());
            }
            gamethread::run(move || unsafe {
                let open: unsafe extern "C" fn(i32) = std::mem::transmute(l.fn_open_skirmish as usize);
                open(0);
            })?;
            done(ok().int("screen", Ty::I32.read(l.screens + 0x18).unwrap_or(-1))
                .int("network_mode", Ty::I32.read(l.net_mode).unwrap_or(-1)).finish())
        }
        "quit" => {
            // Back to the main menu, the way the game's own menu does it; offline only.
            let l = layout()?;
            let at_menu = || Ty::I32.read(l.game_mode) == Some(0) && Ty::I32.read(l.screens + 0x18) == Some(l.menu_screen as i64);
            if at_menu() {
                return done(ok().bool("menu", true).str("note", "already at the main menu").finish());
            }
            // In an offline game, or on any front-end screen (the intro too) of an offline game.
            can_start(l)?;
            gamethread::run(move || -> Result<(), String> {
                can_start(l)?;
                schedule::disarm();
                unsafe {
                    let set: unsafe extern "thiscall" fn(u32, i32, i32) = std::mem::transmute(l.fn_screen as usize);
                    set(l.screens, l.menu_screen, 0);
                }
                Ok(())
            })??;
            let end = Instant::now() + Duration::from_secs(10);
            let menu = at_menu;
            while !menu() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(20));
            }
            if !menu() {
                return Err(format!(
                    "the main menu did not come up (screen {:?}, game mode {:?})",
                    Ty::I32.read(l.screens + 0x18),
                    Ty::I32.read(l.game_mode)
                ));
            }
            done(ok().bool("menu", true).finish())
        }
        "restart" => {
            let l = layout()?;
            can_start(l)?;
            let want = settings_map(l);
            let start_tick = gamethread::run(move || -> Result<i64, String> {
                can_start(l)?;
                unsafe {
                    let prepare: unsafe extern "thiscall" fn(u32) = std::mem::transmute(l.fn_prepare_settings as usize);
                    let start: unsafe extern "C" fn(i32) = std::mem::transmute(l.fn_start_game as usize);
                    prepare(l.settings);
                    schedule::disarm();
                    start(0);
                }
                // The new game has not ticked yet: a plan written before the restart runs from
                // its first tick.
                let tick = Ty::I32.read(l.tick).unwrap_or(-1);
                if schedule::installed() {
                    schedule::arm(l);
                }
                Ok(tick)
            })??;
            let name = mem::read(l.map_name, 80).unwrap_or_default();
            let name = String::from_utf8_lossy(name.split(|&b| b == 0).next().unwrap_or(&[])).to_string();
            // The game loads `map_name`, which prepare_settings copied from the settings: they
            // must agree, or a different map than the one asked for was started.
            if !name.eq_ignore_ascii_case(&want) {
                return Err(format!("started map {name:?}, but the settings name {want:?}"));
            }
            if req.args.first() == Some(&"nowait") {
                // Reply as soon as the map is loaded, while the starting goods are still counting
                // in: moving the starting stockpile is only possible then (deleting a stockpile
                // loses what is in it).
                let end = Instant::now() + Duration::from_secs(30);
                while Ty::I32.read(l.year).unwrap_or(0) <= 0 && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(20));
                }
                return done(ok().str("map", &name).int("start_tick", start_tick).bool("loaded", Ty::I32.read(l.year).unwrap_or(0) > 0).finish());
            }
            // Starting goods count in over several seconds (gold in steps up to 8 s apart): reply
            // once the map is loaded, no gold is pending and the other pending goods stand still.
            let (settled, gold) = settle(l);
            let o = ok().str("map", &name).int("start_tick", start_tick).bool("settled", settled);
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
                can_start(l)?;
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
                            // Whoever starts at `slot` moves to the player's old position; any
                            // other (stale) entry for the player is cleared.
                            let other = at(slot).read_volatile();
                            for i in 0..st.slots {
                                if at(i).read_volatile() == who {
                                    at(i).write_volatile(st.slot_empty);
                                }
                            }
                            if other != who {
                                at(from).write_volatile(other);
                            }
                            at(slot).write_volatile(who);
                        }
                        Ok(())
                    })??;
                }
                "raw" => {
                    // setup raw: the whole settings block as hex (a preset: save it from a game
                    // set up in the game's own skirmish screen); setup raw HEX: load one.
                    if let Some(hex) = req.args.get(1) {
                        let bytes: Vec<u8> = (0..hex.len())
                            .step_by(2)
                            .map(|i| hex.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok()))
                            .collect::<Option<_>>()
                            .ok_or("the preset is not hex")?;
                        if bytes.len() != st.size as usize {
                            return Err(format!("a preset is {} bytes, this is {}", st.size, bytes.len()));
                        }
                        gamethread::run(move || unsafe {
                            for (i, b) in bytes.iter().enumerate() {
                                ((set as usize + i) as *mut u8).write_volatile(*b);
                            }
                        })?;
                    }
                    let b = mem::read(set, st.size).ok_or("cannot read the settings")?;
                    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
                    return done(ok().str("raw", &hex).finish());
                }
                "you" => {
                    // Which player you are: a human (lord 0) with a start position.
                    let player = req.int(1, "player")?;
                    if !(1..=l.max_player as i64).contains(&player) {
                        return Err(format!("player must be 1..={}", l.max_player));
                    }
                    let p = player as u32;
                    let placed = (0..st.slots).any(|i| Ty::U8.read(set + st.slot + i) == Some(p as i64 - 1));
                    if !placed || Ty::I32.read(set + st.lord + 4 * p) != Some(0) {
                        return Err(format!("player {p} is not a human player with a start position"));
                    }
                    gamethread::run(move || unsafe { ((set + st.you) as usize as *mut i32).write_volatile(p as i32) })?;
                }
                "options" => {
                    let mut v = [0i32; 3];
                    for (i, x) in v.iter_mut().enumerate() {
                        let n = req.int(i + 1, "option (three numbers, e.g. 3 1 4)")?;
                        if !(0..=4).contains(&n) {
                            return Err("each option must be 0..=4".into());
                        }
                        *x = n as i32;
                    }
                    gamethread::run(move || unsafe {
                        for (i, x) in v.iter().enumerate() {
                            ((set + st.options + 4 * i as u32) as usize as *mut i32).write_volatile(*x);
                        }
                    })?;
                }
                "lord" | "team" => {
                    let player = req.int(1, "player")?;
                    let (lo, hi) = (1, l.max_player as i64);
                    if !(lo..=hi).contains(&player) {
                        return Err(format!("player must be {lo}..={hi}"));
                    }
                    let p = player as u32;
                    // In the game: a team (255 is none) and a start position. A game started
                    // without the skirmish screen can list players with a team but no position.
                    let placed = (0..st.slots).any(|i| Ty::U8.read(set + st.slot + i) == Some(p as i64 - 1));
                    let in_game = Ty::U8.read(set + st.team + p).ok_or("cannot read the settings")? != 255 && placed;
                    let me = local_player(l).unwrap_or(1);
                    let lord_at = set + st.lord + 4 * p;
                    if what == "lord" && req.args.get(2) == Some(&"remove") {
                        // Take the player out of the game: no team, no start position, no lord.
                        if p == me {
                            return Err("you cannot remove yourself".into());
                        }
                        gamethread::run(move || unsafe {
                            for i in 0..st.slots {
                                let at = (set + st.slot + i) as usize as *mut u8;
                                if at.read_volatile() == (p - 1) as u8 {
                                    at.write_volatile(st.slot_empty);
                                }
                            }
                            ((set + st.team + p) as usize as *mut u8).write_volatile(255);
                            (lord_at as usize as *mut i32).write_volatile(0);
                        })?;
                    } else if what == "lord" {
                        let arg = req.str(2, "lord (number or name, e.g. 7 or sultan)")?;
                        if p == me {
                            return Err(format!("player {p} is you"));
                        }
                        let lord = match shc_core::protocol::parse_int(arg) {
                            Some(n) if (1..=st.lords as i64).contains(&n) => n as i32,
                            // No AI: the player only does what it is told (`commandas`), for
                            // replaying a recorded multiplayer game.
                            _ if arg == "none" => 0,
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
                        gamethread::run(move || -> Result<(), String> {
                            unsafe {
                                if !in_game {
                                    // Add the player: team 0 (for themselves) and one start
                                    // position, the first free one (`setup position` moves them).
                                    let at = |i: u32| (set + st.slot + i) as usize as *mut u8;
                                    for i in 0..st.slots {
                                        if at(i).read_volatile() == (p - 1) as u8 {
                                            at(i).write_volatile(st.slot_empty);
                                        }
                                    }
                                    let free = (0..st.slots)
                                        .find(|&i| at(i).read_volatile() == st.slot_empty)
                                        .ok_or("no free start position on this map")?;
                                    at(free).write_volatile((p - 1) as u8);
                                    ((set + st.team + p) as usize as *mut u8).write_volatile(0);
                                }
                                (lord_at as usize as *mut i32).write_volatile(lord);
                            }
                            Ok(())
                        })??;
                    } else if !in_game {
                        return Err(format!("player {p} is not in this game"));
                    } else {
                        // Starting a skirmish puts every team back to 0 (checked: both set to 1, both
                        // 0 in the game after `restart`); refuse until the real source is found.
                        return Err("teams are reset when a skirmish starts; not supported yet".into());
                    }
                }
                _ => {
                    return Err(format!(
                        "setup takes map NAME, you PLAYER, options A B C, lord PLAYER LORD, position PLAYER POS or team PLAYER TEAM, not {what:?}"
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
                    .int("you", Ty::I32.read(set + st.you).unwrap_or(-1))
                    .raw("options", &array((0..3).map(|i| Ty::I32.read(set + st.options + 4 * i).unwrap_or(-1).to_string())))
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
        "detail" => {
            // What each of your buildings that takes workers is doing now (see building.rs).
            let l = layout()?;
            let rows = gamethread::run(move || local_player(l).map(|p| crate::building::json(l, p)))??;
            done(ok().str("columns", crate::building::COLUMNS).raw("detail", &rows).finish())
        }
        "works" => {
            // What each building's workers did this game (see works.rs).
            done(ok()
                .str("columns", "kind x y good delivered trips first_tick last_tick input taken looks walking waiting tiles")
                .int("ticks_per_look", crate::works::EVERY)
                .raw("works", &crate::works::json())
                .finish())
        }
        "map" => {
            // The map once: ground, height, walking, regions, trees, ores, landmarks (land.rs);
            // map X Y: one tile and the steps to it from your keep and stockpile.
            let l = layout()?;
            if req.args.len() >= 2 {
                let (x, y) = (req.int(0, "x")? as i32, req.int(1, "y")? as i32);
                return done(gamethread::run(move || local_player(l).and_then(|p| crate::land::dist_json(l, p, x, y)))??);
            }
            done(gamethread::run(move || local_player(l).map(|p| crate::land::json(l, p)))??)
        }
        "nature" => {
            let l = layout()?;
            done(gamethread::run(move || local_player(l).map(|p| crate::nature::json(l, p)))??)
        }
        "traffic" => done(crate::nature::traffic_json()),
        "wealth" => {
            // His gold, and his goods at the game's selling prices (wealth.rs).
            let l = layout()?;
            done(gamethread::run(move || local_player(l).map(|p| crate::wealth::command_json(&crate::wealth::read(l, p))))??)
        }
        "army" => {
            // The horse archers you could hire now and what limits them (army.rs).
            let l = layout()?;
            done(gamethread::run(move || local_player(l).map(|p| crate::army::json(&crate::army::read(l, p))))??)
        }
        "ledger" => {
            // Where each good came from and went this game (see ledger.rs).
            let l = layout()?;
            done(ok().raw("ledger", &crate::ledger::json(l)).finish())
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
            done(popularity_json(l, player)?)
        }
        "market" => {
            // market buy|sell GOOD [BATCHES]: trade like the marketplace panel, one batch per
            // click. Refused without a marketplace, as the game's UI would.
            let l = layout()?;
            let action = Action::parse(l, req)?.ok_or("not an action")?;
            offline(l)?;
            let out = gamethread::run(move || action.apply(l))??;
            let Outcome::Market { player, before } = out else { unreachable!() };
            let good = good_arg(l, req.str(1, "good")?)?;
            let batches = if req.args.len() > 2 { req.int(2, "batches")? } else { 1 };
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
            let Some(action) = Action::parse(l, req)? else {
                return done(ok().int("kind", kind as i64).bool("asleep", flag(kind) == Some(1)).finish());
            };
            let want = matches!(action, Action::Sleep { on: true, .. });
            offline(l)?;
            gamethread::run(move || action.apply(l))??;
            let end = Instant::now() + Duration::from_secs(3);
            while (flag(kind) == Some(1)) != want && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(50));
            }
            let now = flag(kind) == Some(1);
            if now != want {
                return Err("the game did not change it within 3 s (is the game paused?)".into());
            }
            done(ok().int("kind", kind as i64).bool("asleep", now).finish())
        }
        "deletecheck" => {
            // deletecheck ID [X Y]: whether the game's delete tool takes building ID, hovered at
            // tile X Y (default: its record's tile). Research; deletes nothing.
            let l = layout()?;
            let id = req.int(0, "id")? as u32;
            let at = if req.args.len() >= 3 { Some((req.int(1, "x")? as i32, req.int(2, "y")? as i32)) } else { None };
            let r = gamethread::run(move || crate::actions::delete_check_at(l, id, at))?;
            done(match r {
                Ok(()) => ok().bool("deletable", true).finish(),
                Err(e) => ok().bool("deletable", false).str("why", &e).finish(),
            })
        }
        "delete" => {
            // delete ID: remove one of your buildings, as the delete tool does (half its cost
            // comes back).
            let l = layout()?;
            let action = Action::parse(l, req)?.ok_or("not an action")?;
            offline(l)?;
            let out = gamethread::run(move || action.apply(l))??;
            let Outcome::Delete { stamp } = out else { unreachable!() };
            let id = req.int(0, "id")? as u32;
            let rec = l.buildings + id * l.building_stride;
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
            let action = Action::parse(l, req)?.ok_or("not an action")?;
            offline(l)?;
            let out = gamethread::run(move || action.apply(l))??;
            let _ = out;
            done(ok().int("id", req.int(0, "id")?).finish())
        }
        "commandas" => {
            let l = layout()?;
            let action = Action::parse(l, req)?.ok_or("not an action")?;
            offline(l)?;
            gamethread::run(move || action.apply(l))??;
            done(ok().int("player", req.int(0, "player")?).int("id", req.int(1, "id")?).finish())
        }
        "speed" => {
            let l = layout()?;
            let action = Action::parse(l, req)?.ok_or("not an action")?;
            offline(l)?;
            let out = gamethread::run(move || action.apply(l))??;
            done(out.json())
        }
        "rations" => {
            let l = layout()?;
            let action = Action::parse(l, req)?.ok_or("not an action")?;
            offline(l)?;
            let out = gamethread::run(move || action.apply(l))??;
            done(out.json())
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
        "poke" => {
            // poke TYPE ADDR VALUE: write one value on the game's thread. A research tool for
            // things that are not part of the simulation (the view); offline only.
            let l = layout()?;
            let ty = ty(req, 0)?;
            let at = addr(req, 1)?;
            let value = req.int(2, "value")?;
            can_start(l)?;
            if at % ty.size() != 0 {
                return Err("the address is not aligned for this type".into());
            }
            let was = ty.read(at).ok_or("memory not readable")?;
            let bytes = (value as i32).to_le_bytes();
            let n = ty.size() as usize;
            if !gamethread::run(move || mem::write(at, &bytes[..n]))? {
                return Err("memory not writable".into());
            }
            done(ok().int("was", was).int("now", ty.read(at).unwrap_or(0)).finish())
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
                    "{{\"seq\":{},\"tick\":{},\"frame\":{},\"run\":{},\"run_frame\":{},\"player\":{},\"id\":{},\"params\":[{}]}}",
                    c.seq,
                    c.tick,
                    c.frame,
                    c.run,
                    c.run_frame,
                    c.player,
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
        "seed" => {
            // seed: the random seed the next game (restart) starts from; seed N: set it.
            // A multiplayer game's seed is shared by every player, so a recorded seed and the
            // players' commands replay it.
            let l = layout()?;
            if !req.args.is_empty() {
                let v = req.int(0, "seed")?;
                can_start(l)?;
                gamethread::run(move || unsafe { (l.random_seed as usize as *mut i32).write_volatile(v as i32) })?;
            }
            done(ok().int("seed", Ty::I32.read(l.random_seed).ok_or("cannot read the seed")?).finish())
        }
        "at" => {
            // at TICK ACTION...: run an action right after the game reaches TICK (see `plan`).
            let l = layout()?;
            let tick = req.int(0, "tick")?;
            if !(0..=u32::MAX as i64).contains(&tick) {
                return Err("tick must be 0 or more".into());
            }
            let rest = req.args[1..].join(" ");
            let sub = Request::parse(&rest).ok_or("missing the action (build, delete, tax, rations, market, sleep, command, speed, snapshot)")?;
            let action = Action::parse(l, &sub)?
                .ok_or_else(|| format!("{:?} cannot be planned (actions: build, delete, tax, rations, market, sleep KIND on|off, command, speed, snapshot)", sub.cmd))?;
            // Planning is allowed wherever a game may be started (also the main menu); each
            // action still checks the game is offline when it runs.
            can_start(l)?;
            gamethread::run(move || schedule::install(l))??;
            let n = schedule::add(l, tick as u32, rest, action)?;
            done(ok().int("tick", tick).int("pending", n as i64).finish())
        }
        "queue" => {
            // queue [#LANE] ACTION... | queue [#LANE] wait WHAT [below|up|down] N | queue patience N
            let l = layout()?;
            let mut args = &req.args[..];
            if args.first() == Some(&"patience") {
                let n = req.int(1, "ticks")?;
                if !(1..=1_000_000).contains(&n) {
                    return Err("patience must be 1..=1000000 ticks".into());
                }
                schedule::set_patience(n as u32);
                return done(schedule::status());
            }
            let mut lane = 0usize;
            if let Some(n) = args.first().and_then(|a| a.strip_prefix('#')) {
                lane = n.parse().map_err(|_| format!("lane must be #0..=#{}", schedule::LANES - 1))?;
                args = &args[1..];
            }
            let rest = args.join(" ");
            let sub = Request::parse(&rest).ok_or("missing the step (an action, or wait WHAT [below|up|down] N)")?;
            let step = if sub.cmd == "wait" {
                use schedule::{Mode, What};
                let what = sub.str(0, "tick, people, popularity, food, mood, beds, unstaffed, piles, idle, ale_coverage, blessed, granary_room, armory_room or a good")?;
                let (mode, at) = match sub.args.get(1).copied() {
                    Some("below") => (Mode::Below, 2),
                    Some("up") => (Mode::Up, 2),
                    Some("down") => (Mode::Down, 2),
                    Some("still") => (Mode::Still, 2),
                    _ => (Mode::AtLeast, 1),
                };
                let n = sub.int(at, "amount")?;
                if !(-1_000_000..=u32::MAX as i64).contains(&n) {
                    return Err("the amount is out of range".into());
                }
                let what = match what {
                    "tick" => {
                        if at != 1 || n < 0 {
                            return Err("wait tick takes a tick, 0 or more, and nothing else".into());
                        }
                        return_tick(n as u32)
                    }
                    "people" => Ok(What::People),
                    "popularity" => Ok(What::Popularity),
                    "food" => Ok(What::Food),
                    "mood" => Ok(What::Mood),
                    "beds" => Ok(What::Beds),
                    "unstaffed" => Ok(What::Unstaffed),
                    "piles" => Ok(What::Piles),
                    "idle" => Ok(What::Idle),
                    "ale_coverage" => Ok(What::Ale),
                    "blessed" => Ok(What::Blessed),
                    "granary_room" => Ok(What::GranaryRoom),
                    "housing" => Ok(What::Housing),
                    "jobs" => Ok(What::Jobs),
                    "jobs_open" => Ok(What::JobsOpen),
                    "work_speed" => Ok(What::Report("work_speed")),
                    "pop_food" => Ok(What::Report("food")),
                    "pop_tax" => Ok(What::Report("tax")),
                    "pop_crowding" => Ok(What::Report("crowding")),
                    "pop_fear" => Ok(What::Report("fear")),
                    "pop_religion" => Ok(What::Report("religion")),
                    "pop_ale" => Ok(What::Report("ale")),
                    "armory_room" => Ok(What::ArmoryRoom),
                    n if crate::nature::wait_name(n).is_some() => Ok(What::Nature(crate::nature::wait_name(n).unwrap())),
                    e if crate::econ::WAITS.contains(&e) => {
                        Ok(What::Econ(crate::econ::WAITS.iter().find(|w| **w == e).copied().unwrap_or("events")))
                    }
                    of if of.starts_with("unstaffed:") => Ok(What::UnstaffedOf(
                        of[10..].parse().map_err(|_| "unstaffed:KIND takes a building kind number".to_string())?,
                    )),
                    of if of.starts_with("built:") => Ok(What::Built(
                        of[6..].parse().map_err(|_| "built:KIND takes a building kind number".to_string())?,
                    )),
                    at if at.starts_with("at:") => {
                        // at:KIND:X:Y:FIELD (one building, as the plan placed it).
                        let p: Vec<&str> = at[3..].splitn(4, ':').collect();
                        let num = |i: usize, what: &str| -> Result<i64, String> {
                            p.get(i).and_then(|v| v.parse().ok()).ok_or_else(|| format!("at:KIND:X:Y:FIELD needs a number for {what}"))
                        };
                        let (kind, x, y) = (num(0, "KIND")?, num(1, "X")?, num(2, "Y")?);
                        let field = crate::building::Field::parse(l, p.get(3).copied().unwrap_or(""))?;
                        Ok(What::At { kind, x, y, field })
                    }
                    good => Ok(What::Good(good_arg(l, good)?.id)),
                };
                match what {
                    Ok(what) => schedule::Step::When { what, mode, n },
                    Err(step) => step,
                }
            } else {
                schedule::Step::Do(
                    Action::parse(l, &sub)?.ok_or_else(|| format!("{:?} cannot be queued (see `at` for the actions)", sub.cmd))?,
                )
            };
            can_start(l)?;
            gamethread::run(move || schedule::install(l))??;
            let n = schedule::enqueue(lane, rest, step)?;
            done(ok().int("lane", lane as i64).int("queued", n as i64).finish())
        }
        "load" => {
            // load SLOT: put the game back as `save SLOT` (or `at TICK save SLOT`) left it, and arm
            // the plan as it stands now. Write the plan for the ticks after the save first:
            //     plan clear; at ... ; queue ... ; load 0
            let l = layout()?;
            offline(l)?;
            let slot = req.int(0, "slot (0..=3)")?;
            if !(0..schedule::SLOTS as i64).contains(&slot) {
                return Err(format!("slots are 0..={}", schedule::SLOTS - 1));
            }
            gamethread::run(move || schedule::install(l))??;
            let (before, tick) = schedule::request_load(slot as usize)?;
            let end = Instant::now() + Duration::from_secs(5);
            while schedule::loads() == before {
                if Instant::now() > end {
                    return Err("the game is not ticking (a load happens between two ticks of a running game)".into());
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            done(ok().int("slot", slot).int("tick", tick as i64).finish())
        }
        "profile" => {
            // profile [MS]: sample where the game's main thread is, for MS milliseconds (default 3000).
            let ms = if req.args.is_empty() { 3000 } else { req.int(0, "milliseconds")? };
            if !(10..=60_000).contains(&ms) {
                return Err("10..=60000 milliseconds".into());
            }
            done(crate::profile::run(ms as u64)?)
        }
        "perf" => {
            // perf: ticks run and the time spent inside the game's tick step (the rest of the
            // wall time goes to drawing, input and waiting).
            let (ticks, ns) = schedule::perf();
            let (rebuilds, rns) = crate::steady::cost();
            done(ok().int("ticks", ticks as i64).int("tick_us", (ns / 1000) as i64).raw("gaps", &schedule::gaps())
                .int("effect_list_rebuilds", rebuilds as i64).int("effect_list_us", (rns / 1000) as i64).finish())
        }
        "det" if req.args.first() == Some(&"rng") => {
            // det rng [on|off]: note every draw from the random generator (research)
            match req.args.get(1).copied() {
                Some("on") => gamethread::run(|| crate::detrng::set(true))??,
                Some("off") => gamethread::run(|| crate::detrng::set(false))??,
                _ => {}
            }
            done(crate::detrng::json())
        }
        "det" if req.args.first() == Some(&"ticks") => {
            // det ticks T0 T1: the counters before every tick's step, and changes between ticks
            let t0 = req.int(1, "first tick").unwrap_or(0);
            let t1 = req.int(2, "last tick").unwrap_or(-1);
            done(crate::det::ticks_json(t0, t1))
        }
        "det" => {
            let (trace, events) = crate::det::json();
            done(ok().raw("trace", &trace).raw("events", &events).finish())
        }
        "steady" => {
            // steady [on|off]: whether the effect-tile list is rebuilt on ticks (default on;
            // off leaves it to the minimap, as the game does). See steady.rs.
            // steady books on|off: whether the agent's own books are emptied when a game starts
            // (default on; off: a rule looking at tick 0 sees the last game's numbers).
            let l = layout()?;
            match req.args.first().copied() {
                Some("books") => match req.args.get(1).copied() {
                    Some("on") => crate::steady::set_fresh_books(true),
                    Some("off") => crate::steady::set_fresh_books(false),
                    o => return Err(format!("steady books takes on or off, not {o:?}")),
                },
                Some("on") => {
                    crate::steady::set_first(req.args.get(1).and_then(|v| v.parse().ok()).unwrap_or(0));
                    gamethread::run(move || crate::steady::set(l, true))??
                }
                Some("off") => gamethread::run(move || crate::steady::set(l, false))??,
                None => {}
                Some(o) => return Err(format!("steady takes on or off, not {o:?}")),
            }
            done(ok().bool("steady", crate::steady::is_on()).bool("books", crate::steady::fresh_books()).finish())
        }
        "dump" => {
            let tag = req.str(0, "tag")?.to_string();
            let path = gamethread::run(move || crate::det::dump(&tag))??;
            done(ok().str("path", &path).finish())
        }
        "sound" => {
            // sound: is the game's sound system running; sound off: shut it down until the game
            // is launched again (see schedule::sound_off).
            let l = layout()?;
            match req.args.first().copied() {
                None => {}
                Some("off") => gamethread::run(move || schedule::sound_off(l))?,
                Some(other) => return Err(format!("sound takes off, not {other:?}")),
            }
            done(ok().bool("sound", schedule::sound_on(l)).bool("videos", !schedule::videos_silent(l)).finish())
        }
        "savediff" => {
            // savediff SLOT [MAX]: what differs between a saved game and now (pointer words).
            let slot = req.int(0, "slot (0..=3)")?;
            let max = if req.args.len() > 1 { req.int(1, "max groups")? } else { 200 };
            let other = if req.args.len() > 2 { Some(req.int(2, "other slot")? as usize) } else { None };
            done(schedule::diff(slot as usize, max as usize, other)?)
        }
        "saved" => {
            // saved: [[slot, tick, bytes]...]; saved drop [SLOT]: free one slot, or all.
            if req.args.first() == Some(&"drop") {
                schedule::drop_saved(req.args.get(1).and_then(|v| v.parse().ok()));
            }
            done(ok().raw("saved", &schedule::saved()).finish())
        }
        "plan" => {
            // plan: what is planned; plan clear: drop it all; plan arm: run it in this game.
            let l = layout()?;
            match req.args.first().copied() {
                None => done(schedule::status()),
                Some("clear") => {
                    schedule::clear();
                    done(schedule::status())
                }
                Some("arm") => {
                    offline(l)?;
                    gamethread::run(move || -> Result<(), String> {
                        schedule::install(l)?;
                        schedule::arm(l);
                        Ok(())
                    })??;
                    done(schedule::status())
                }
                Some(other) => Err(format!("plan takes clear or arm, not {other:?}")),
            }
        }
        "results" => {
            // results [FROM [MAX]]: what the plan's actions did, in order, from result FROM.
            let from = if req.args.is_empty() { 0 } else { req.int(0, "from")?.max(0) as usize };
            let max = if req.args.len() > 1 { req.int(1, "max")?.clamp(1, 10_000) as usize } else { 1000 };
            done(schedule::results(from, max))
        }
        "rule" => {
            // rule [#ID] every TICKS [times N] when WHAT [below|up|down|still] N do ACTION [; ACTION...]
            // rule: the rules; rule drop ID. (See `schedule::Rule`.)
            layout()?;
            let args = &req.args[..];
            match args.first().copied() {
                None => return done(schedule::rules()),
                Some("drop") => {
                    let id = req.int(1, "rule id")?;
                    let gone = u32::try_from(id).is_ok_and(schedule::drop_rule);
                    return done(ok().bool("dropped", gone).finish());
                }
                _ => {}
            }
            let usage = "rule [#ID] every TICKS [times N] when WHAT [below|up|down|still] N do ACTION [; ACTION...]";
            let num = |i: usize, what: &str| -> Result<i64, String> {
                let a = args.get(i).ok_or_else(|| format!("missing {what}: {usage}"))?;
                shc_core::protocol::parse_int(a).ok_or_else(|| format!("not a number for {what}: {a:?}"))
            };
            let mut i = 0;
            let mut id = None;
            if let Some(n) = args[0].strip_prefix('#') {
                id = Some(n.parse::<u32>().ok().filter(|&n| n < 1000).ok_or("a rule id is #0..=#999")?);
                i = 1;
            }
            if args.get(i) != Some(&"every") {
                return Err(usage.into());
            }
            let every = num(i + 1, "the cool-down")?;
            if !(schedule::MIN_EVERY as i64..=1_000_000).contains(&every) {
                return Err(format!("the cool-down is {}..=1000000 ticks", schedule::MIN_EVERY));
            }
            i += 2;
            let mut times = None;
            if args.get(i) == Some(&"times") {
                let n = num(i + 1, "times")?;
                if !(1..=1_000_000).contains(&n) {
                    return Err("times is 1..=1000000".into());
                }
                times = Some(n as u32);
                i += 2;
            }
            if args.get(i) != Some(&"when") {
                return Err(usage.into());
            }
            let d = args[i..].iter().position(|a| *a == "do").map(|d| d + i).ok_or(usage)?;
            let cond = args[i + 1..d].join(" ");
            if cond.is_empty() || cond.starts_with("tick") {
                return Err("a rule's condition is WHAT [below|up|down|still] N, as in `queue wait` (not tick)".into());
            }
            // The condition and the actions go through the `queue` command's own parser.
            let line = format!("queue wait {cond}");
            let (_, step) = schedule::capture(|| handle(&Request::parse(&line).ok_or(usage)?, store).map(|_| ()))?;
            let schedule::Step::When { what, mode, n } = step else {
                return Err("a rule's condition is WHAT [below|up|down|still] N (not tick)".into());
            };
            let joined = args[d + 1..].join(" ");
            let mut acts = Vec::new();
            for text in joined.split(';').map(str::trim).filter(|t| !t.is_empty()) {
                if text.starts_with(['#']) || matches!(text.split_whitespace().next(), Some("wait" | "patience")) {
                    return Err(format!("a rule's actions are actions, not {text:?}"));
                }
                let line = format!("queue {text}");
                match schedule::capture(|| handle(&Request::parse(&line).ok_or(usage)?, store).map(|_| ()))? {
                    (t, schedule::Step::Do(a)) => acts.push((t, a)),
                    _ => return Err(format!("a rule's actions are actions, not {text:?}")),
                }
            }
            let id = schedule::add_rule(id, every as u32, times, cond, (what, mode, n), acts)?;
            done(ok().int("rule", id as i64).finish())
        }
        "policy" => {
            // policy ...: a network drives the game, or the plan is watched (policy/mod.rs).
            done(crate::policy::command(&req.args)?)
        }
        "unload" => {
            // The game must not call into this DLL once it is gone: put the handlers back first.
            if let Ok(l) = layout() {
                gamethread::run(move || watch::uninstall(l))?;
                gamethread::run(move || schedule::uninstall(l))??;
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
    "buildings [PLAYER]            list building records: id, owner, kind, x, y, workers needed and present",
    "pending PLAYER GOOD N         set what a player has coming of a good (starting goods arrive from it); offline set-up only",
    "families on|off               off: hovels let out no women and children, as in multiplayer (stays until on or the game closes; offline only)",
    "aioff PLAYER                  stop a player's AI for the rest of the game, its town stays: an idle opponent (plan it at tick 1; offline only)",
    "units [PLAYER]                list live units: id, owner, kind (1 peasant, 22 archer, 24 spearman ...), x, y",
    "norush TICKS [TYPE...]        a multiplayer-style no-rush: no troops at the start, the AI makes none for TICKS (24000 = 10 min); TYPEs: also take out these unit types meanwhile; plan it at tick 1 (offline only)",
    "screen [N]                    the front-end screen shown; N switches to it (menus of an offline game only)",
    "lobby                         open the offline skirmish lobby, as the menu does (from the main menu); then restart",
    "quit                          go to the main menu: from an offline game, or skip the intro",
    "restart [nowait]              start the settings' map (also from the main menu) and check that map loaded; waits for the starting goods unless nowait (offline only)",
    "maps                          the maps in the game's maps folder",
    "setup                         the skirmish settings restart uses: map, players' lords and teams",
    "setup raw [HEX]               the whole settings block: save it as a preset, or load one (offline only)",
    "setup map NAME | you PLAYER | options A B C | lord PLAYER LORD|none|remove | position PLAYER POS | team PLAYER TEAM   change them (offline only)",
    "speed N                       set the game speed: 20..=90 like the game, up to 100000 for training (offline only)",
    "costs                         every building kind's cost: wood, stone, iron, pitch, gold",
    "prices                        market prices: buy and sell price for 5 units",
    "popularity [PLAYER]           the scribe's popularity factors, in points, and ale coverage",
    "works                         each building's workers this game: goods delivered and taken, trips, first and last delivery tick, and of the looks at them how many found them walking or waiting, and tiles moved",
    "detail                        each of your buildings that takes workers, now: kind x y workers missing working progress asleep waiting drink crop phase delivered trips {good: held} (the fields of queue wait at:...)",
    "wealth                        your gold and the value of every good you hold (stockpile, granary, armoury) at the game's selling price now (prices' sell5 / 5 a unit): goods, gold, rows [good held sell5]. In every snapshot as wealth {goods, gold} with `policy wealth on`",
    "army                          the horse archers (type 74) you could hire now: archers = min(people, gold / price, cap - troops - on_way), 0 unless post; post (your first mercenary post, player block +0xB7C, not 0), post_id, posts, idle (peasants the recruit command would take now: kind 1, yours, +0x560 0, alive, task not 4/5/0x6A/0x6D), people (the people counter: peasants and workers, who are idle once their buildings sleep), gold, price (the recruit code's own figure, 80), price_table (the panel's table), troops, on_way, cap, last (the game's outcome of the last recruit command: 0 made, 1 gold, 3 no peasant). Nothing is recruited",
    "map [X Y]                     the map once (~0.15 MB on Aw-Lub): layers as rows [x0, v, n, v, n...] per y: height (8 low ground, 80 Aw-Lub's plateaus), ground (byte: 16 oasis and 128 grass take farms, 2 earth, 1/64 other grounds, 4 / 8 the game's marks for height 80 / 130), flags (u32 bits: 0x1000 tree, 0x2000 grove floor, 0x80 rock, 0x100000 cliff/wall line, 0x20000 stone, 0x80000 iron, 0x20000000 marsh, 0x80000000 pitch, 0x10000000 keep floor, 0x8000 plain), walk (bit k: a walker may step to (dx,dy) = (0,-1),(1,-1),(1,0),(1,1),(0,1),(-1,1),(-1,0),(-1,-1)), region (the game's walking regions: same id = reachable from each other, 0 none), building (the building record on the tile, 0 none), reach (1: reachable from your keep); objects (trees and other map objects) [id x y kind state stage cuts_left cuts_full cut steps_keep steps_stockpile]; stone/iron/pitch tiles [x y steps_keep steps_stockpile] (-1: unreachable); players [p keep_x keep_y campfire_x campfire_y stockpile_x stockpile_y granary_x granary_y]. X Y: that tile's steps from your keep and stockpile, region, walk, height, ground, flags",
    "nature                        trees standing / being cut / felled, trees_near (within 20 of your woodcutter's huts), per hut [x y nearest_tree trees_within_10 20 40] (tiles, Chebyshev, from the hut's centre), animals: units of no player that belong to no building (none on Aw-Lub; whether they are the game's wild animals is not confirmed), every unit of no player [id kind x y home_kind] (home_kind 33: a dairy's cow, 7: the hunter's post's unit, 4: an ox, 0: none), those of no building per kind [kind count mean_x mean_y], series every 200 ticks [tick standing being_cut felled animals]",
    "traffic                       where your units walked this game: rows [x y n], n = looks (every 8 ticks) that found one of your units walking on that tile; looks = looks taken",
    "ledger                        your goods this game by cause: start, made, bought, sold, built (spent on buildings), used",
    "market buy|sell GOOD [N]      trade N batches at your marketplace (offline only)",
    "sleep [KIND [on|off]]         put every building of a kind to sleep or wake it, like ZZZ (offline only)",
    "deletecheck ID [X Y]          whether the game's delete tool would take building ID, hovered at tile X Y (default: its record's tile); deletes nothing",
    "delete ID                     delete one of your buildings; half its cost comes back (offline only)",
    "rations LEVEL                 set rations: 0 none, 1 half, 2 normal, 3 extra, 4 double (offline only)",
    "gap N                         the gap (0, 1, 2) the policy keeps around the buildings it places, from now, this game only: the plan step of the move gap N (policy layout on). Not the game's",
    "tax LEVEL                     set your tax: 0-2 bribes, 3 none, 4-11 taxes (offline only)",
    "text GROUP INDEX              a string from the game's text file",
    "read ADDR LEN                 raw bytes as hex",
    "peek TYPE ADDR...             values (TYPE: i32 i16 u16 u8)",
    "poke TYPE ADDR VALUE          write one value (research: the view and other things outside the simulation; offline only)",
    "scan NAME TYPE VALUE [static|all]   start a value search",
    "keep NAME VALUE|changed|same|up|down   narrow it",
    "list NAME                     show candidates",
    "forget NAME",
    "watch on|off                  note every command the game runs (its id and parameters)",
    "watch                         the commands noted since the last `watch`",
    "seed [N]                      the random seed games start from (restart uses it); set it to replay a recorded game (offline only)",
    "queue [#LANE] ACTION...       plan an action with no tick: it runs when the steps before it in its lane (0..=7) are done and the game allows it (a building: the first tick its cost is in your stores). Also: queue wait tick N; queue wait WHAT [below|up|down] N, WHAT = people, popularity, food (granary), mood (popularity's points a month), beds (free housing), unstaffed (buildings short of workers; unstaffed:KIND for one kind of building), piles (empty stockpile piles), idle (peasants with no job), ale_coverage, blessed (percent), granary_room, armory_room (units they can still take), housing, jobs, jobs_open, trees (standing on the map), trees_near (standing within 20 tiles of your woodcutter's huts), animals (units of no player and no building), work_speed, pop_food / pop_tax / pop_crowding / pop_fear / pop_religion / pop_ale (the popularity report's lines), built:KIND (how many buildings of that kind you have), at:KIND:X:Y:FIELD (one of your buildings, by its kind and origin tile as it was placed; until it stands the wait holds; FIELD = delivered and trips (what its workers brought to the stores this game), workers, missing (workers it is short), working (1 while producing: busy, and its count of ticks worked rose in the last 8-15 ticks), held:GOOD (goods lying at it; also held:logs, held:hides), waiting (output waiting to be taken: a quarry's blocks on its pile, up to 48; an iron mine's iron; a woodcutter's sawn wood; else 1 while a product waits), progress (ticks worked in the job under way, 0 when not working), asleep (1), drink (an inn's: 160 an ale), crop (a wheat or hops farm's highest growth stage on its field), phase (a farm's phase, a dairy's stage)) or a good: at least N, under N, risen / fallen by N since the step's turn came, or (still) unchanged for N ticks; queue patience TICKS (how long a step may wait before it is dropped; default 4000)",
    "save SLOT | at TICK save SLOT keep the game as it stands at the end of that tick, in memory (slots 0..=3; offline only)",
    "load SLOT                     put the game back as saved, at once, and arm the plan written since: plan clear, at ..., queue ..., load SLOT (same match only)",
    "saved [drop [SLOT]]           what is saved: [[slot, tick, bytes]...]; drop frees it",
    "savediff SLOT [MAX [OTHER]]   what differs between a save and now (or save OTHER): dwords, and groups of those holding heap addresses",
    "sound [off]                   is the game's sound running; off shuts it down until the game is launched again (loads and starts repeat exactly only with it off)",
    "at TICK ACTION...             plan an action for right after TICK: build, delete, tax, rations, market, sleep KIND on|off, command, commandas, commandat KIND X Y ID ..., norush, aioff, pending, families, speed, snapshot [units] [buildings] [works] [detail] [map] [nature] [traffic] (offline only)",
    "commandas PLAYER ID [params]  queue a raw command as another player (replaying a recorded multiplayer game; offline only)",
    "plan [clear|arm]              the plan; clear drops it; arm runs it in this game (restart arms it from tick 0)",
    "rule [#ID] every TICKS [times N] when WHAT [below|up|down|still] N do ACTION [; ACTION...]   a repeating rule of the plan: on every 8th tick (64th for a line of the popularity report) once its cool-down has passed (TICKS since it last fired, at least 20), if WHAT is as asked (as in queue wait; up / down / still count from its last firing or the start of the game) it fires: its actions run one a tick, in order, like a lane's (a building waits for its cost), at most N times if given. At most 16 rules of 1..=8 actions; the same #ID replaces a rule. Each firing is in the results with \"rule\": ID (the condition as a wait line, then each action with its tick). rule: list them; rule drop ID; plan clear drops them",
    "results [FROM [MAX]]          what planned actions did, in order: tick, cmd, ok, reply or error (a refusal also has \"why\": {code, and for cannot_afford kind, cost and short {good: n}, for placement the game's reason and text}; a wait's or rule's reply has saw, and first / min / max: what it saw when its turn came and the least and most while it held)",
    "economy waits (econ-data r3)  queue wait / rule WHAT also takes: food_months (months of food left at the current rations and people, x10; 9999 nobody eats), eaten_month / eaten_last (food eaten this month / last month), ale_month / ale_last (ale taken to the inns), drink_month (inn drink used, 160 an ale), tax_last (gold the last tax day paid; bribes negative), tax_rate (gold a month at the current level and people), popularity_exact (0..10000), popularity_change (its change over the last month, 1/100 points), events (map events run), idle_longest (ticks the longest-waiting peasant has stood at the campfire), on_break (workers at or going to a good or bad thing), jobs_filled, peasants_hired",
    "snapshot economy|prices|taxes|campfire|things|events|timeline   economy tables: month rows (food, ale, tax, popularity lines, idle), market prices, tax levels, campfire waits and open jobs, workers at good/bad things and the fear inputs, map events, the plan's buildings (ordered, placed, stands, assigned, arrived, first delivery)",
    "policy space types TYPE:KIND,... goods NAME,... sleep KIND,...   the action list: nothing; build TYPE near ANCHOR for every type and anchor (keep, stockpile, granary, trees, stone, iron, last: the last building ordered, same: your nearest building of its kind); tax 0..11; rations 0..4; market buy|sell GOOD 1|5|20 batches; sleep KIND on|off. Replies as policy spec",
    "policy spec                   the observation's names, the action list, n_obs, n_act, the decision interval, home and the hash weights and records carry",
    "policy load PATH              the network's weights (format in policy/core.rs: SHCW header, then f32 W1 b1 W2 b2 W3 b3): obs -> tanh -> tanh -> one logit per action",
    "policy every K | until T | seed S | greedy on|off | home R   decide every K ticks (default 100) from tick K until tick T (default 24000, not included: the record file is closed there); the sampling seed (per game: a new game starts from it); take the most likely action instead of sampling; build only within R tiles (default 100) of your first stockpile",
    "policy record PATH|off        write one record per decision (format in policy/core.rs) to PATH, one file per game (a new game starts it afresh)",
    "policy on|off                 with policy on, the network drives every game restart starts (the plan's own actions still run): every K ticks it reads the town and picks one action of the list among those the mask allows (a build: its cost is in the stores and the nearest tile the game allows to its anchor within 40 tiles and inside home, a stockpile or later granary on a tile beside its own kind anywhere in home; dropped and drawn again when there is none, and left out of the mask until a building of yours goes, the anchor's tile moves, one more of its kind stands or the empty stockpile piles change, or 1200 ticks pass; no stockpile while 32 or more of your stockpile piles are empty, the game's rule); its actions are in the results with \"policy\": INDEX",
    "policy watch PATH|off         teacher mode: no network; each action the plan runs that is in the list is written to PATH as a record (observation and mask just before it, a build mapped to the anchor whose tile is nearest to where it went), and a decision tick from which the plan did nothing until the next as nothing",
    "policy prefilter on|off       on (default): a build's search does not ask the game about tiles it refuses anyway (a building on the tile, no stone / iron / oasis or grass near a quarry's / mine's / farm's tile, no stockpile or granary of its own near a stockpile's or later granary's); off asks about every tile (same answers, for checking)",
    "policy gap 0|1|2              0 (default): a build goes to the nearest tile the game allows, as before. N: a policy build only takes a site where no tile within N tiles of its footprint holds a building of any player (keep, walls, stockpiles... count; trees, rocks, water and the map's edge do not), besides the game's own check; the mask agrees (a build with no such site is not offered once found out). Types placed beside their own kind (stockpile, granary, armoury) keep their rule. Not in the spec. It is the game's gap from now, and each new game starts at it (`gap N` moves and plan steps change the game's only).",
    "policy hands on|off           off (default): as before. on: moves appended last (after the gap moves): delete TYPE newest|oldest|idle (one building of the type's kind: placed last, placed first, the first placed of those taking workers with none; masked with none, and when the game's delete tool refuses it), make TYPE GOOD (fletcher bows/crossbows, poleturner spears/pikes, blacksmith swords/maces: every building of the kind now and later; the one in force masked), side any|north|east|south|west and reach near|mid|far (where later builds look round their anchor: that half, starting 0/12/25 rings out), market buy|sell GOOD 50|100, build TYPE near trees2|trees3|stone2|iron2 (the 2nd and 3rd grove: trees within 4 tiles of each other on both axes, 10 or more, by their tree nearest home, not the trees anchor's; the 2nd stone and iron patch); inputs appended last (after info's): makes:T:GOOD, side:S, reach:R one-hot, per new anchor anchor dist free10 free40 own10 (and with info own10_log room fit). Remakes the spec",
    "deleteof TYPE newest|oldest|idle   delete one of your buildings of the type's kind by that rule (as delete)",
    "make TYPE GOOD                what the type's workshops make, from now: every one you have and every later one (player command 33)",
    "side any|north|east|south|west   reach near|mid|far   where the policy's later builds look round their anchor, this game (the plan steps of the moves; not the game's)",
    "policy ground on|off|show     off (default): as before. on: inputs appended last (after the view's): per ground, per type of the list (its kind, as built:T): under_stone:T, under_iron:T, under_farm:T = the tiles of stone, of iron, of farm ground (oasis or grass) under your buildings of that kind, ln(1+n)/ln(1+cap) with cap 500, 500, 2000. A building's tiles are the map's tiles of its record (looked for within its side less one of its tile: a stockpile's piles without the lane, a quarry without its stone pile); a farm's (wheat, hops 9x9; apples, dairy 10x10) its square from its tile, the top-left corner, while its hut stands there (the field's tiles carry no record). No move changes. Remakes the spec. show: what it reads now (needs the spec, on or off): per type buildings, tiles, stone, iron, farm; the inputs by name; per building id kind x y, tiles counted, its record's tiles in the square of its side from x y and in the window looked in, stone iron farm",
    "policy jobs on|off            off (default): as before. on: inputs appended last (after the ground's): per type that takes workers, ahead:T = the open jobs (awake buildings) the game fills before a new job of T's kind (the game's fixed order of kinds, measured: atlas/mechanics/raw_materials.md; its own kind's open jobs count too), unfilled:T = how many of those the peasants now waiting cannot fill; both log-scaled to 60. Information only: no move changes",
    "policy econ9 on|off           off (default): as before. on: econ9's input list (policy/v9.rs): every other switch's list with the wrong inputs, copies and constants left out (ale_cover as it was, inns_dry as a share, score:now and score:people with people cut at 300, starved:T, at_sites:GOOD, to_job_fill, taxpop:N, ratpop:0, taxgold:3, time_left, norush_left, the delivery inputs of types that bring nothing to a store), phase:K named horizon:K, pending:GOOD initial_pending:GOOD, walk:T walk_gap:T, and appended last: ale_cover, ale_to_step (the game's coverage), inns_all, inns_serving, inns_dry (counts), inn_drink_serving, inn_drink_least, score:now (people not cut), walk_none:T, reach:ANCHOR:stockpile|granary. Set it before policy space",
    "policy dropwhy on|off              research (off by default; no record changes): every build drawn and dropped is searched again to say why (zone: a tile with side/reach any; gap: with gap 0 too; other_anchor; nowhere; no_anchor; searched_all for high and beside-their-kind types) and what the failure memory had (first, expired, settings_changed, building_gone, kin_changed, anchor_moved, same_key); policy stats drops: [type, anchor, side, reach, gap, why, memory, count]",
    "policy view every N | layout every N  N ticks (0, the default: every reading). The view's inputs / the layout's inputs are made only at the first reading of each N-tick period (tick / N) and held between (as of that reading); the mask, placement and other inputs stay current. Not a cache: policy exact keeps them. Not in the spec",
    "policy view off | on [ANCHOR...]  off (default): as before. on: how his workers walk and what they carry (trip, detour, farthest, walkshare, stuck, away, load, load_brought per work type; stuck, walk_steps_win, detour_all, carry_share, crowd_max, crowd_tiles, to_work_walk; carried:GOOD) and a 7x7 picture of 5x5-tile cells round each anchor named (none named: every anchor with a place, high and the hands' when on; `same` has none): own, other, trees, free, walk, traffic. Inputs appended last; changes the spec (and its hash)",
    "policy exact on|off           off (default); on: every cached reading is made afresh at every decision (for checking that the caches change no input)",
    "policy info on|off            off (default): as before. on: inputs appended last (after wealth:goods), all logs are ln(1+|x|)/ln(1+cap) with the sign: made:G used:G bought:G sold:G per good (the agent's ledger over the last 2400 ticks, log cap 1000); food_made_win food_eaten_win food_net_win (bread cheese meat apples, log 1000); gold_tax_win (ledger made) gold_bribe_win (used: bribes and other payments) gold_sold_win (in from selling) gold_spent_buy_win gold_spent_build_win (log 10000); sites:T (special-ground types: more that fit at home now, at most 20, / 20) and sites_used:T (built / (built + sites)); trees_reach (standing trees in the home box, log 200), trees_change_win (log 50); taxpop:L (the game's popularity for tax level L / 24) taxgold:L (gold a month at L with his people / 1000); ratpop:L (rations popularity -8 -4 0 4 8, + food variety at 2+, -8 with no food; / 8) ratmonths:L (months his food lasts at L, log 120; 1 at 0); pop_target (popularity after the report's total for a month / 100) pop_step (the total / 40, -1..1); moveK:KIND one-hot and moveK:ago (decisions / 20, at most 1; 1: none) for his last 4 moves, newest first; since_build since_tax since_rations since_market since_people_change (decisions / 50, at most 1); with wealth on also score:people (min(people,300)/300) score:wealth ((gold+goods)/13017, not capped) score:wealth_log (log 100000) score:now (sqrt of their product). Remakes the spec",
    "policy wealth on|off          off (default): as before. on: one input appended last (after layout's): wealth:goods = your goods at the game's selling prices (as `wealth`) / 100000, linear, not capped; and a wealth block {goods, gold} in every snapshot. Remakes the spec",
    "policy layout on|off          off (default): the lists as before. on: three moves appended last (after high's builds), gap 0 / gap 1 / gap 2: the gap the policy's later builds keep (as policy gap; the one in force is masked); and inputs appended last (after the army's): gap:now (gap / 2), layout:boxed and layout:free (shares of your buildings with 3/4 or more of their edge against other buildings / touching none), layout:unreached (workplaces no free tile reached from the keep touches, / 10, at most 1), and per anchor with a point (keep stockpile granary trees stone iron last, then high) walk:ANCHOR:stockpile and walk:ANCHOR:granary (steps on foot to the nearest one / 200, at most 1; 1: none or no way). Remakes the spec",
    "policy high off | on [TYPE...]   off (default): the lists as before. on: a ninth anchor, high, for the build types named (none named: every type; a type not in the action list is refused): the ground a walker cannot reach from your keep (walking regions of 500 tiles or more, leaving out those within 3 tiles of another player's keep, campfire, stockpile or granary; on Aw-Lub the west plateau); build TYPE near high (for those types, in the action list's type order, appended after the sleep actions) goes on the allowed tile of that ground nearest to home, outside home and NEAR alike; its anchor inputs (anchor, dist, free10, free40, own10 :high) are appended to the observation. Changes the spec (and its hash): weights for the other list are dropped and the policy turned off",
    "policy army on|off            off (default): the lists as before. on: four inputs appended last (after high's): army:post (1 a mercenary post of yours stands), army:idle (peasants the recruit command would take now / 1000), army:people (the people counter, peasants and workers / 1000), army:archers (horse archers you could hire now / 1000; see army); and every snapshot carries the army block. Changes the spec (and its hash) as policy high does",
    "policy force K A [reseed S] | off   at decision K (0-based) of the next game the policy plays, take action A instead of drawing (the random stream still advances as one draw); A masked or a build with no tile: drawn as usual, the record flagged 16 (force not possible); forced: flagged 8. reseed S: the stream restarts from S after decision K. Cleared when a new game starts after a game used it",
    "policy stats                  this game's decisions, their time, placement checks, dropped builds, refusals by kind and reason; in teacher mode the plan's actions mapped and not (why), the builds left out as known to find no tile (known_failed) and those remembered now, and the time reading the observation's detail by group (obs_us); with view, info or layout on: walks_us (reading the walk bits once a reading), view_us and view_parts_us (the view's cache, tree walks, trips and workers, traffic window, assembling, pictures)",
    "policy spotcheck TYPE [STEP]  the observation's free 3x3 spots (open tiles: on the map, no building, a walker may step out) against the game's placement check for TYPE at every STEP-th tile of home (default 4): agreement for each way the game's tile may sit in the spot",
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

pub(crate) fn local_player(l: &Layout) -> Result<u32, String> {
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

/// The map named in the skirmish settings (what `restart` starts).
fn settings_map(l: &Layout) -> String {
    let raw = mem::read(l.settings + l.setup.map, 80).unwrap_or_default();
    String::from_utf8_lossy(raw.split(|&b| b == 0).next().unwrap_or(&[])).to_string()
}

/// Refuse unless a single-player game may be set up and started here: offline, and either in
/// a single-player game or in the main menu (no game running).
pub(crate) fn can_start(l: &Layout) -> Result<(), String> {
    if offline(l).is_ok() {
        return Ok(());
    }
    let mode = Ty::I32.read(l.game_mode).ok_or("cannot read the game mode")?;
    let net = Ty::I32.read(l.net_mode).ok_or("cannot read the network mode")?;
    if mode == 0 && (net == 0 || net == 0x63) {
        return Ok(());
    }
    offline(l)
}

/// Refuse unless the game is in a mode confirmed to be offline.
pub(crate) fn offline(l: &Layout) -> Result<(), String> {
    let mode = Ty::I32.read(l.game_mode).ok_or("cannot read the game mode")?;
    let net = Ty::I32.read(l.net_mode).ok_or("cannot read the network mode")?;
    // 0 offline; 0x63 (99) is what an offline game shows after a multiplayer session, and the
    // game treats it as offline too (0x47ABA0, 0x455CAF).
    if net != 0 && net != 0x63 {
        return Err(format!(
            "refused: this is a multiplayer game (network mode {net}); commands never run in multiplayer"
        ));
    }
    if l.offline_modes.iter().any(|&m| m as i64 == mode) {
        Ok(())
    } else {
        Err(format!(
            "refused: game mode {mode} is not a confirmed offline mode (commands never run in multiplayer)"
        ))
    }
}

/// What the game's placement rules say about one spot.
pub(crate) enum Placement {
    Allowed(i32),
    Refused { reason: i64, text: String },
}

/// Ask the game's own placement check about `ty` at `x`,`y`, the way the build menu does.
///
/// # Safety
/// Game thread only.
pub(crate) unsafe fn placement(l: &Layout, player: i32, ty: i32, x: i32, y: i32) -> Result<Placement, String> {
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
pub(crate) unsafe fn game_text(l: &Layout, group: u32, index: u32) -> Option<String> {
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
pub(crate) struct Record {
    pub(crate) id: u32,
    pub(crate) owner: i64,
    pub(crate) kind: i64,
    pub(crate) x: i64,
    pub(crate) y: i64,
    /// The game's stamp for this record (commands about the building carry it).
    pub(crate) stamp: i64,
    /// Workers the building takes, and has now.
    pub(crate) need: i64,
    pub(crate) have: i64,
}

/// One live unit record, as the `units` command lists it.
pub(crate) struct Unit {
    pub(crate) id: u32,
    pub(crate) owner: i64,
    pub(crate) kind: i64,
    pub(crate) x: i64,
    pub(crate) y: i64,
}

/// The live units, optionally only one player's.
pub(crate) fn units(l: &Layout, owner: Option<u32>) -> Vec<Unit> {
    (1..l.unit_count)
        .filter_map(|id| {
            let rec = l.units + id * l.unit_stride;
            let word = |off: u32| Ty::I16.read(rec + off).unwrap_or(-1);
            if word(l.unit.state) == 0 {
                return None;
            }
            let u = Unit { id, owner: word(l.unit.owner), kind: word(l.unit.kind), x: word(l.unit.x), y: word(l.unit.y) };
            owner.map_or(true, |o| u.owner == o as i64).then_some(u)
        })
        .collect()
}

/// Queue player command `id` with `params` (the rest zero), as the UI does. Game thread only.
pub(crate) fn queue(l: &Layout, id: u32, params: &[i32]) {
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
pub(crate) fn stock(l: &Layout, player: u32, good: u32) -> (i64, i64) {
    let read = |g: u32| l.addr(player, l.goods_stock + 4 * g).and_then(|a| Ty::I32.read(a)).unwrap_or(-1);
    (read(l.good_gold), read(good))
}

/// A good by name (`wood`, `metal_armor`) or number.
pub(crate) fn good_arg(l: &'static Layout, arg: &str) -> Result<&'static shc_core::addresses::Good, String> {
    l.goods
        .iter()
        .find(|g| g.name.eq_ignore_ascii_case(arg) || shc_core::protocol::parse_int(arg) == Some(g.id as i64))
        .ok_or_else(|| {
            let names: Vec<&str> = l.goods.iter().map(|g| g.name).collect();
            format!("no good {arg:?}; goods: {}", names.join(", "))
        })
}

/// The building records in use, optionally only one player's.
pub(crate) fn records(l: &Layout, owner: Option<u32>) -> Vec<Record> {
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
                stamp: Ty::I32.read(rec + l.building.stamp).unwrap_or(-1),
                need: word(l.building.workers_need),
                have: word(l.building.workers_have),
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

/// The `state` reply for `player` (checked to exist). Reads only.
pub(crate) fn state_json(l: &Layout, player: u32) -> String {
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
    o.finish()
}

/// A `wait tick` step, as the "not a When" side of the queue parser.
fn return_tick(t: u32) -> Result<schedule::What, schedule::Step> {
    Err(schedule::Step::Tick(t))
}

/// The popularity report's total for `player`: the points popularity moves by each month.
pub(crate) fn mood(l: &Layout, player: u32) -> Option<i64> {
    report(l, player, "total")
}

/// One number of the popularity report for `player`, by its name in the `popularity` reply.
pub(crate) fn report(l: &Layout, player: u32, name: &str) -> Option<i64> {
    let s = popularity_json(l, player).ok()?;
    let key = format!("\"{name}\":");
    let at = s.find(&key)? + key.len();
    s[at..].split(|c| c == ',' || c == '}').next()?.trim().parse().ok()
}

/// The `popularity` reply for `player`. Reads only.
pub(crate) fn popularity_json(l: &Layout, player: u32) -> Result<String, String> {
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
    Ok(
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
