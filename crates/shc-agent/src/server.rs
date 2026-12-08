//! The pipe server: one client at a time, one JSON line per request line.

use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::FromRawHandle;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::null_mut;

use shc_core::addresses::Layout;
use shc_core::json::{array, string};
use shc_core::protocol::{error, ok, Request};
use shc_core::{win, PIPE_NAME};

use crate::gamethread;
use crate::log;
use crate::mem::{self, Area, Candidates, Filter, Store, Ty};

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
    let name = win::wide(PIPE_NAME);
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
            l.block(player)
                .ok_or_else(|| format!("player must be 1..={}", l.max_player))?;
            let mut o = ok()
                .int("player", player as i64)
                .bool("local", local_player(l).ok() == Some(player));
            for (name, at) in [("year", l.year), ("month", l.month), ("speed", l.speed)] {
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
                .raw("undelivered", &goods(l.goods_undelivered));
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
            // Walls, gates and a few others use extra menu state; refuse them until mapped.
            if ty == 0x65 || (0x8C..=0x93).contains(&ty) {
                return Err(format!(
                    "building type {ty} needs extra parameters that are not mapped yet"
                ));
            }
            offline(l)?;
            let size = gamethread::run(move || -> Result<i64, String> {
                offline(l)?;
                unsafe {
                    let size_of: unsafe extern "thiscall" fn(u32, i32) -> i32 =
                        std::mem::transmute(l.fn_building_size as usize);
                    let size = size_of(l.map, ty as i32);
                    if size < 0 {
                        return Err(format!("building type {ty} cannot be placed"));
                    }
                    // Ask the game's own rules first, so a refusal comes back with its reason
                    // instead of a command that silently does nothing.
                    let player = local_player(l)? as i32;
                    let check: unsafe extern "thiscall" fn(u32, i32, i32, i32, i32, i32) =
                        std::mem::transmute(l.fn_check_placement as usize);
                    check(l.map, player, x as i32, y as i32, ty as i32, size);
                    let blocked = Ty::I32.read(l.map + l.placement_blocked).unwrap_or(1);
                    if blocked != 0 {
                        let reason = Ty::I32.read(l.map + l.placement_blocked + 4).unwrap_or(-1);
                        return Err(format!(
                            "the game refuses {ty} at {x},{y} (blocked {blocked}, reason {reason})"
                        ));
                    }
                    let afford: unsafe extern "thiscall" fn(u32, i32, i32, i32) -> i32 =
                        std::mem::transmute(l.fn_can_afford as usize);
                    if afford(l.costs, ty as i32, player, 0) == 0 {
                        return Err(format!("cannot afford building type {ty}"));
                    }
                    let p = l.command_params as usize as *mut i32;
                    let param = |i: usize, v: i32| p.add(i).write_volatile(v);
                    let read = |a: u32| (a as usize as *const i32).read_volatile();
                    param(0, x as i32);
                    param(1, y as i32);
                    param(2, ty as i32);
                    param(3, size);
                    param(4, read(l.ui_build_param5));
                    param(5, read(l.ui_build_param6));
                    let queue: unsafe extern "thiscall" fn(u32, i32) = std::mem::transmute(l.fn_queue_command as usize);
                    queue(l.command_queue, l.cmd_build as i32);
                    Ok(size as i64)
                }
            })??;
            // The game runs the command on its next update and applies its own rules (cost,
            // territory, free ground); check `buildings` to see whether it was placed.
            done(
                ok().bool("queued", true)
                    .int("type", ty)
                    .int("x", x)
                    .int("y", y)
                    .int("size", size)
                    .finish(),
            )
        }
        "check" => {
            let l = layout()?;
            let ty = req.int(0, "building type")? as i32;
            let x = req.int(1, "x")? as i32;
            let y = req.int(2, "y")? as i32;
            let (size, flags) = gamethread::run(move || -> Result<(i32, Vec<i64>), String> {
                let player = local_player(l)? as i32;
                unsafe {
                    let size_of: unsafe extern "thiscall" fn(u32, i32) -> i32 =
                        std::mem::transmute(l.fn_building_size as usize);
                    let size = size_of(l.map, ty);
                    if size < 0 {
                        return Err(format!("building type {ty} cannot be placed"));
                    }
                    let check: unsafe extern "thiscall" fn(u32, i32, i32, i32, i32, i32) =
                        std::mem::transmute(l.fn_check_placement as usize);
                    check(l.map, player, x, y, ty, size);
                    let flags = (0..6)
                        .map(|i| Ty::I32.read(l.map + l.placement_blocked + 4 * i).unwrap_or(-1))
                        .collect();
                    Ok((size, flags))
                }
            })??;
            let blocked = flags[0] != 0;
            done(
                ok().bool("can_build", !blocked)
                    .int("size", size as i64)
                    .raw("flags", &array(flags.iter().map(|v| v.to_string())))
                    .finish(),
            )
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
            let last = Ty::I32.read(l.buildings).ok_or("cannot read the building table")?;
            let mut rows = Vec::new();
            for i in 1..=last.clamp(0, 10_000) as u32 {
                let rec = l.buildings + i * l.building_stride;
                let word = |off: u32| Ty::I16.read(rec + off).unwrap_or(-1);
                let owner = word(0xEA);
                if want.is_some_and(|w| w != owner) {
                    continue;
                }
                rows.push(format!(
                    "{{\"id\":{i},\"owner\":{owner},\"kind\":{},\"x\":{},\"y\":{}}}",
                    word(0xE6),
                    word(0x102),
                    word(0x104)
                ));
            }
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
            done(ok().str("map", &name).finish())
        }
        "speed" => {
            let l = layout()?;
            let speed = req.int(0, "speed (20..=90)")?;
            if !(20..=90).contains(&speed) {
                return Err("speed must be 20..=90 (the game's own limits)".into());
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
        "unload" => {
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
    "build TYPE X Y                place a building through the game's own build command (offline only)",
    "check TYPE X Y                ask the game whether TYPE can be placed at X Y (its own rules)",
    "afford TYPE                   ask the game whether you can pay for TYPE now",
    "types                         placeable building types and their sizes: [type, size]",
    "buildings [PLAYER]            list building records: id, owner, kind, x, y",
    "restart                       start the current map again with the same settings (offline only)",
    "speed N                       set the game speed, 20..=90 (offline only)",
    "rations LEVEL                 set rations: 0 none, 1 half, 2 normal, 3 extra, 4 double (offline only)",
    "tax LEVEL                     set your tax: 0-2 bribes, 3 none, 4-11 taxes (offline only)",
    "read ADDR LEN                 raw bytes as hex",
    "peek TYPE ADDR...             values (TYPE: i32 i16 u16 u8)",
    "scan NAME TYPE VALUE [static|all]   start a value search",
    "keep NAME VALUE|changed|same|up|down   narrow it",
    "list NAME                     show candidates",
    "forget NAME",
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
