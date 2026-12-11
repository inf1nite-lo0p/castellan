//! Player actions as single game-thread steps that never wait.
//!
//! Each action does what the matching command does on the game thread (the same checks, then
//! queueing the game's own command) and returns at once. The direct commands in `server` run
//! one through `gamethread::run` and then wait for the game to apply it; the plan (see
//! `schedule`) runs them from the tick hook, on an exact tick.

use shc_core::addresses::{Good, Layout};
use shc_core::json::Obj;
use shc_core::protocol::{ok, Request};

use crate::mem::Ty;
use crate::server::{game_text, good_arg, local_player, offline, placement, queue, records, Placement, Record};

/// One player action, checked and ready to run.
pub enum Action {
    /// `near` > 0: if the game refuses the building at x, y, the nearest tile within that many
    /// tiles where it allows it (rings outwards, each in a fixed order), as a player who finds
    /// the spot taken puts it beside.
    Build { ty: i32, x: i32, y: i32, near: i32 },
    Delete { id: u32 },
    Tax(i32),
    Rations(i32),
    Market { side: i32, good: &'static Good, batches: i64 },
    Sleep { kind: u32, on: bool },
    /// The gap the policy keeps around the buildings it places from now (`policy gap`), as a
    /// plan step: the move `gap N` of `policy layout on`, replayed. Not the game's.
    Gap(i32),
    /// `deleteof TYPE newest|oldest|idle`: delete one of his buildings of the type's kind picked
    /// by the rule when it runs (`hands::picks`), as `delete` does.
    DeleteOf { ty: i32, which: usize },
    /// `make TYPE GOOD`: what the type's workshops make, from now (`hands::set`).
    Make { ty: i32, good: u32 },
    /// `side any|north|east|south|west`, `reach near|mid|far`: where the policy's later builds
    /// look round their anchor (`policy hands on`), as a plan step. Not the game's.
    Side(i32),
    Reach(i32),
    Command { id: i32, params: [i32; 6] },
    /// A raw command about one of the local player's buildings, named by its kind and origin
    /// tile instead of its record: record numbers are shared by every player, so they differ
    /// between games. Run time puts the record in params[0] and its stamp in params[2], the
    /// layout of delete (29) and production choice (33).
    CommandAt { kind: i64, x: i64, y: i64, id: i32, params: [i32; 6] },
    /// A raw command for another player: replaying a recorded multiplayer game offline.
    CommandAs { player: i32, id: i32, params: [i32; 6] },
    Speed(i32),
    /// No-rush like a multiplayer game's: start the game's own countdown and take every
    /// troop out of play (a no-rush start has none).
    NoRush(i32, Vec<i16>),
    /// Set what a player has coming of a good (the start's goods arrive from here): offline
    /// set-up, e.g. giving an AI the starting gold a human opponent had.
    Pending { player: u32, good: u32, value: i32 },
    /// `families off`: hovels let out no women and children, as in a multiplayer game.
    Families(bool),
    /// Stop a player's AI for the rest of the game; its town stays (an idle opponent).
    AiOff(u32),
    /// Record the town (`state` and `popularity`) at this point; plan only.
    /// `snapshot units`: also every unit, as [id, owner, kind, x, y].
    /// `snapshot detail`: also what each of the player's buildings is doing (building.rs).
    Snapshot { units: bool, buildings: bool, works: bool, detail: bool, prints: bool, workers: bool, econ: u32, nature: u8 },
    /// Save the game into a slot at the end of this tick (`schedule::Saved`); plan only.
    Save(usize),
    /// Research: write the data section to a file (det.rs).
    Dump(String),
}

/// `snapshot` options for the economy tables.
pub const ECON_OPTIONS: [&str; 7] = ["economy", "prices", "taxes", "campfire", "things", "events", "timeline"];

/// Buildings ordered in the last few ticks: (tick, x, y, size). The game puts an ordered building
/// on the map a tick or two later; until then `placement` does not see it.
static ORDERED: std::sync::Mutex<Vec<(i64, i32, i32, i32)>> = std::sync::Mutex::new(Vec::new());

fn ordered(now: i64, x: i32, y: i32, size: i32) {
    let mut o = ORDERED.lock().unwrap_or_else(|e| e.into_inner());
    o.retain(|b| (0..4).contains(&(now - b.0)));
    o.push((now, x, y, size));
}

fn just_ordered(now: i64) -> bool {
    let o = ORDERED.lock().unwrap_or_else(|e| e.into_inner());
    o.iter().any(|b| (0..2).contains(&(now - b.0)))
}

/// Whether a building of `size` at x, y could overlap one ordered within the last 4 ticks
/// (judged widely: closer than the larger of the two sizes on both axes).
pub(crate) fn taken(now: i64, x: i32, y: i32, size: i32) -> bool {
    let o = ORDERED.lock().unwrap_or_else(|e| e.into_inner());
    o.iter().any(|b| (0..4).contains(&(now - b.0)) && (b.1 - x).abs() < size.max(b.3) && (b.2 - y).abs() < size.max(b.3))
}

/// What an action did, for callers that then wait for the game to apply it.
pub enum Outcome {
    Build { player: u32, size: i32, before: Vec<Record>, x: i32, y: i32 },
    Delete { stamp: i64 },
    Tax(i64),
    Rations(i64),
    Market { player: u32, before: (i64, i64) },
    Sleep,
    Command,
    Speed(i64),
    NoRush(i64),
    Snapshot(String),
}

impl Outcome {
    /// A short JSON reply, for the plan's results.
    pub fn json(&self) -> String {
        match self {
            Outcome::Build { size, x, y, .. } => ok().int("size", *size as i64).int("x", *x as i64).int("y", *y as i64).finish(),
            Outcome::Delete { .. } | Outcome::Sleep | Outcome::Command => ok().finish(),
            Outcome::Tax(v) => ok().int("tax", *v).finish(),
            Outcome::Rations(v) => ok().int("rations", *v).finish(),
            Outcome::Market { .. } => ok().finish(),
            Outcome::Speed(v) => ok().int("speed", *v).finish(),
            Outcome::NoRush(v) => ok().int("removed", *v).finish(),
            Outcome::Snapshot(s) => s.clone(),
        }
    }
}

impl Action {
    /// Parse `req` as an action; `None` if its command is not one (or, for `sleep`, is only a
    /// question).
    pub fn parse(l: &'static Layout, req: &Request) -> Result<Option<Action>, String> {
        Ok(Some(match req.cmd {
            "build" => {
                let ty = req.int(0, "building type (hovel 54, chapel 95, church 96)")?;
                let x = req.int(1, "x (map tile)")?;
                let y = req.int(2, "y (map tile)")?;
                if !(0..=400).contains(&x) || !(0..=400).contains(&y) {
                    return Err("x and y must be map tiles, 0..=400".into());
                }
                if l.unsupported_build_types.iter().any(|&(a, b)| (a as i64..=b as i64).contains(&ty)) {
                    return Err(format!("building type {ty} needs extra parameters that are not mapped yet"));
                }
                // build TYPE X Y [near R]
                let near = match req.args.get(3) {
                    Some(&"near") => {
                        let r = req.int(4, "tiles (1..=40)")?;
                        if !(1..=40).contains(&r) {
                            return Err("near takes 1..=40 tiles".into());
                        }
                        r as i32
                    }
                    Some(o) => return Err(format!("build TYPE X Y [near R], not {o:?}")),
                    None => 0,
                };
                Action::Build { ty: ty as i32, x: x as i32, y: y as i32, near }
            }
            "delete" => {
                let id = req.int(0, "building id (from `buildings`)")?;
                let last = Ty::I32.read(l.buildings).unwrap_or(0);
                if !(1..=last.max(1) + 2000).contains(&id) {
                    return Err(format!("no building {id}"));
                }
                Action::Delete { id: id as u32 }
            }
            "tax" => {
                let level = req.int(0, "level (0..=11; 3 = no taxes)")?;
                if !(0..=11).contains(&level) {
                    return Err("tax level must be 0..=11 (0-2 bribes, 3 none, 4-11 taxes)".into());
                }
                Action::Tax(level as i32)
            }
            "rations" => {
                let level = req.int(0, "level (0 none, 1 half, 2 normal, 3 extra, 4 double)")?;
                if !(0..=4).contains(&level) {
                    return Err("rations must be 0..=4 (0 none, 1 half, 2 normal, 3 extra, 4 double)".into());
                }
                Action::Rations(level as i32)
            }
            "market" => {
                let side = match req.str(0, "buy or sell")? {
                    "buy" => 0,
                    "sell" => 1,
                    other => return Err(format!("market takes buy or sell, not {other:?}")),
                };
                let good = good_arg(l, req.str(1, "good (name or number)")?)?;
                let batches = if req.args.len() > 2 { req.int(2, "batches")? } else { 1 };
                if !(1..=100).contains(&batches) {
                    return Err("batches must be 1..=100".into());
                }
                Action::Market { side, good, batches }
            }
            "sleep" => {
                if req.args.len() < 2 {
                    return Ok(None);
                }
                let kind = req.int(0, "building kind (as `buildings` shows it)")?;
                if !(0..l.sleep_kinds as i64).contains(&kind) {
                    return Err(format!("kind must be 0..{}", l.sleep_kinds));
                }
                let on = match req.args[1] {
                    "on" => true,
                    "off" => false,
                    other => return Err(format!("sleep takes on or off, not {other:?}")),
                };
                Action::Sleep { kind: kind as u32, on }
            }
            "gap" => {
                let n = req.int(0, "gap (0, 1, 2)")?;
                if !(0..=2).contains(&n) {
                    return Err("gap must be 0, 1 or 2".into());
                }
                Action::Gap(n as i32)
            }
            "deleteof" => {
                let ty = req.int(0, "building type")? as i32;
                let w = req.str(1, "newest, oldest or idle")?;
                let which = crate::hands::WHICH.iter().position(|&x| x == w).ok_or("deleteof TYPE newest|oldest|idle|unreached")?;
                Action::DeleteOf { ty, which }
            }
            "make" => {
                let ty = req.int(0, "building type")? as i32;
                let good = good_arg(l, req.str(1, "good (name or number)")?)?;
                Action::Make { ty, good: good.id }
            }
            "side" => {
                let s = req.str(0, "any, north, east, south or west")?;
                Action::Side(crate::policy::SIDES.iter().position(|&x| x == s).ok_or("side any|north|east|south|west")? as i32)
            }
            "reach" => {
                let r = req.str(0, "near, mid or far")?;
                Action::Reach(crate::policy::REACHES.iter().position(|x| x.0 == r).ok_or("reach near|mid|far")? as i32)
            }
            "command" => {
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
                Action::Command { id: id as i32, params }
            }
            "commandat" => {
                let kind = req.int(0, "building kind (as `buildings` lists it)")?;
                let x = req.int(1, "x")?;
                let y = req.int(2, "y")?;
                let id = req.int(3, "command id")?;
                if !(0..l.command_count as i64).contains(&id) {
                    return Err(format!("command id must be 0..{}", l.command_count));
                }
                if req.args.len() > 10 {
                    return Err("at most six parameters".into());
                }
                let mut params = [0i32; 6];
                for (i, p) in params.iter_mut().enumerate().take(req.args.len() - 4) {
                    *p = req.int(i + 4, "parameter")? as i32;
                }
                Action::CommandAt { kind, x, y, id: id as i32, params }
            }
            "commandas" => {
                let player = req.int(0, "player")?;
                if !(1..=l.max_player as i64).contains(&player) {
                    return Err(format!("player must be 1..={}", l.max_player));
                }
                let id = req.int(1, "command id")?;
                if !(0..l.command_count as i64).contains(&id) {
                    return Err(format!("command id must be 0..{}", l.command_count));
                }
                if req.args.len() > 8 {
                    return Err("at most six parameters".into());
                }
                let mut params = [0i32; 6];
                for (i, p) in params.iter_mut().enumerate().take(req.args.len() - 2) {
                    *p = req.int(i + 2, "parameter")? as i32;
                }
                Action::CommandAs { player: player as i32, id: id as i32, params }
            }
            "speed" => {
                let speed = req.int(0, "speed (20..=100000)")?;
                // The game's +/- keys stop at 90; it runs above that too (more ticks per
                // second), which is for training only: real games are played at 90 or less.
                if !(20..=100000).contains(&speed) {
                    return Err("speed must be 20..=100000 (the game's own keys go 20..=90)".into());
                }
                Action::Speed(speed as i32)
            }
            "norush" => {
                let ticks = req.int(0, "ticks (24000 = 10 minutes)")?;
                if !(0..=1_000_000).contains(&ticks) {
                    return Err("norush takes 0..=1000000 ticks".into());
                }
                let mut extra = Vec::new();
                for i in 1..req.args.len() {
                    extra.push(req.int(i, "unit type")? as i16);
                }
                Action::NoRush(ticks as i32, extra)
            }
            "pending" => {
                let p = req.int(0, "player")?;
                if !(1..=l.max_player as i64).contains(&p) {
                    return Err(format!("player must be 1..={}", l.max_player));
                }
                let good = good_arg(l, req.str(1, "good")?)?;
                let value = req.int(2, "amount")?;
                if !(0..=1_000_000).contains(&value) {
                    return Err("amount must be 0..=1000000".into());
                }
                Action::Pending { player: p as u32, good: good.id, value: value as i32 }
            }
            "families" => match req.args.first() {
                Some(&"on") => Action::Families(true),
                Some(&"off") => Action::Families(false),
                _ => return Err("families takes on or off".into()),
            },
            "aioff" => {
                let p = req.int(0, "player")?;
                if !(1..=l.max_player as i64).contains(&p) {
                    return Err(format!("player must be 1..={}", l.max_player));
                }
                Action::AiOff(p as u32)
            }
            "snapshot" => {
                let (mut units, mut buildings, mut works, mut detail, mut prints, mut workers) = (false, false, false, false, false, false);
                let mut nature = 0u8; // land.rs / nature.rs: 1 map, 2 nature, 4 traffic
                let mut econ = 0u32;
                for a in &req.args {
                    if let Some(i) = ECON_OPTIONS.iter().position(|o| o == a) {
                        econ |= 1 << i;
                        continue;
                    }
                    match *a {
                        "map" => nature |= 1,
                        "nature" => nature |= 2,
                        "traffic" => nature |= 4,
                        "units" => units = true,
                        "buildings" => buildings = true,
                        "works" => works = true,
                        "detail" => detail = true,
                        "prints" => prints = true,
                        "workers" => workers = true,
                        other => return Err(format!("snapshot takes units, buildings, works, detail, prints, workers, map, nature, traffic and/or {}, not {other:?}", ECON_OPTIONS.join(", "))),
                    }
                }
                Action::Snapshot { units, buildings, works, detail, prints, workers, econ, nature }
            }
            "save" => {
                let slot = req.int(0, "slot (0..=3)")?;
                if !(0..crate::schedule::SLOTS as i64).contains(&slot) {
                    return Err(format!("slots are 0..={}", crate::schedule::SLOTS - 1));
                }
                Action::Save(slot as usize)
            }
            "dumpat" => Action::Dump(req.str(0, "tag")?.to_string()),
            _ => return Ok(None),
        }))
    }

    /// Run it: game thread only. Offline games only, like every write.
    pub fn apply(&self, l: &'static Layout) -> Result<Outcome, String> {
        offline(l)?;
        match *self {
            Action::Build { ty, x, y, near } => {
                let player = local_player(l)?;
                unsafe {
                    let afford: unsafe extern "thiscall" fn(u32, i32, i32, i32) -> i32 =
                        std::mem::transmute(l.fn_can_afford as usize);
                    let (mut x, mut y) = (x, y);
                    let now = Ty::I32.read(l.tick).unwrap_or(0);
                    // One at a time: a building ordered this tick or the one before has not been paid
                    // for yet, so the stores still show its cost. A `near` build waits its turn (the
                    // plan's lanes already place one building every two ticks).
                    if near > 0 && just_ordered(now) {
                        return Err(format!("cannot afford building type {ty} yet (another building was ordered this moment)"));
                    }
                    // A building ordered a moment ago is not on the map yet: a `near` build must
                    // not take its ground (the game would drop the second one without a word).
                    let first = match placement(l, player as i32, ty, x, y)? {
                        Placement::Allowed(size) if near > 0 && taken(now, x, y, size) => {
                            Placement::Refused { reason: 0, text: "another building was just ordered here".into() }
                        }
                        v => v,
                    };
                    let size = match first {
                        Placement::Allowed(size) => size,
                        Placement::Refused { reason, text } => {
                            // (Its cost first: looking around is for a building that can be paid for.)
                            if near > 0 && afford(l.costs, ty, player as i32, 0) == 0 {
                                return Err(format!("cannot afford building type {ty} (goods must be in your stores)"));
                            }
                            let mut found = None;
                            'rings: for r in 1..=near {
                                for dy in -r..=r {
                                    for dx in -r..=r {
                                        if dx.abs().max(dy.abs()) != r {
                                            continue;
                                        }
                                        let (nx, ny) = (x + dx, y + dy);
                                        if !(0..=400).contains(&nx) || !(0..=400).contains(&ny) {
                                            continue;
                                        }
                                        if let Placement::Allowed(size) = placement(l, player as i32, ty, nx, ny)? {
                                            if taken(now, nx, ny, size) {
                                                continue;
                                            }
                                            found = Some((nx, ny, size));
                                            break 'rings;
                                        }
                                    }
                                }
                            }
                            match found {
                                Some((nx, ny, size)) => {
                                    x = nx;
                                    y = ny;
                                    size
                                }
                                None if near > 0 => {
                                    return Err(format!("the game refuses {ty} at {x},{y} and within {near} tiles of it: {text} (reason {reason})"))
                                }
                                None => return Err(format!("the game refuses {ty} at {x},{y}: {text} (reason {reason})")),
                            }
                        }
                    };
                    if afford(l.costs, ty, player as i32, 0) == 0 {
                        return Err(format!("cannot afford building type {ty} (goods must be in your stores)"));
                    }
                    let before = records(l, Some(player));
                    let read = |a: u32| (a as usize as *const i32).read_volatile();
                    queue(
                        l,
                        l.cmd_build,
                        &[x, y, ty, size, read(l.ui_build_param5), read(l.ui_build_param6)],
                    );
                    crate::ledger::built(l);
                    ordered(now, x, y, size);
                    Ok(Outcome::Build { player, size, before, x, y })
                }
            }
            Action::Delete { id } => {
                delete_check(l, id)?;
                let rec = l.buildings + id * l.building_stride;
                let stamp = Ty::I32.read(rec + l.building.stamp).ok_or("cannot read the building")?;
                crate::ledger::deleted(l);
                queue(l, l.cmd_delete, &[id as i32, l.delete_param as i32, stamp as i32]);
                Ok(Outcome::Delete { stamp })
            }
            Action::Tax(level) => {
                let player = local_player(l)?;
                let tax = l.addr(player, l.tax).ok_or("no local player")?;
                unsafe {
                    (tax as usize as *mut i32).write_volatile(level);
                    let commit: unsafe extern "C" fn() = std::mem::transmute(l.fn_commit_tax as usize);
                    commit();
                }
                let committed = l.addr(player, l.tax_committed).ok_or("no local player")?;
                let now = Ty::I32.read(committed).ok_or("could not read the tax back")?;
                if now != level as i64 {
                    return Err(format!("the game kept tax level {now}"));
                }
                Ok(Outcome::Tax(now))
            }
            Action::Rations(level) => {
                let player = local_player(l)?;
                unsafe {
                    let set: unsafe extern "C" fn(i32) = std::mem::transmute(l.fn_set_rations as usize);
                    set(level);
                }
                let at = l.addr(player, l.rations).ok_or("no local player")?;
                let now = Ty::I32.read(at).ok_or("could not read the rations back")?;
                if now != level as i64 {
                    return Err(format!("the game kept rations at {now}"));
                }
                Ok(Outcome::Rations(now))
            }
            Action::Market { side, good, batches } => {
                let player = local_player(l)?;
                if !records(l, Some(player)).iter().any(|r| r.kind == l.market_kind as i64) {
                    return Err("you have no marketplace (build type 77)".into());
                }
                let before = crate::server::stock(l, player, good.id);
                for _ in 0..batches {
                    queue(l, l.cmd_market, &[side, good.id as i32]);
                }
                crate::ledger::traded(l, good.id);
                Ok(Outcome::Market { player, before })
            }
            Action::Sleep { kind, on } => {
                let player = local_player(l)?;
                // Refused when it runs, not when planned: a plan holding one still plays, the step
                // is refused like an unaffordable build. (The game's sleep command flips any kind's
                // flag, and on a granary that stops food reaching the people: no player can do it.)
                if takes_workers(l, kind) == Some(false) {
                    return Err(format!(
                        "kind {kind} takes no workers: the game gives it no sleep button, so a player cannot sleep or wake it"
                    ));
                }
                let flag = l.addr(player, l.sleep_flags + kind).and_then(|a| Ty::U8.read(a));
                if flag != Some(on as i64) {
                    queue(l, l.cmd_sleep, &[kind as i32]);
                }
                Ok(Outcome::Sleep)
            }
            Action::Gap(n) => {
                crate::policy::plan_gap(n);
                Ok(Outcome::Command)
            }
            Action::Side(n) => {
                crate::policy::plan_side(n);
                Ok(Outcome::Command)
            }
            Action::Reach(n) => {
                crate::policy::plan_reach(n);
                Ok(Outcome::Command)
            }
            Action::Make { ty, good } => {
                crate::hands::set(l, crate::why::kind_of(l, ty), good)?;
                Ok(Outcome::Command)
            }
            Action::DeleteOf { ty, which } => {
                let player = local_player(l)?;
                let kind = crate::why::kind_of(l, ty);
                let id = crate::hands::pick(l, player, kind, which)
                    .ok_or_else(|| format!("no {} building of type {ty}", crate::hands::WHICH[which]))?;
                Action::Delete { id }.apply(l)
            }
            Action::Command { id, params } => {
                local_player(l)?;
                // Recorded games come as raw commands: book their effects like the named actions'.
                if id as u32 == l.cmd_delete {
                    crate::ledger::deleted(l);
                } else if id as u32 == l.cmd_build {
                    crate::ledger::built(l);
                } else if id as u32 == l.cmd_market {
                    crate::ledger::traded(l, params[1] as u32);
                }
                queue(l, id as u32, &params);
                Ok(Outcome::Command)
            }
            Action::CommandAt { kind, x, y, id, mut params } => {
                let player = local_player(l)?;
                let rec = records(l, Some(player))
                    .into_iter()
                    .find(|r| r.kind == kind && r.x == x && r.y == y)
                    .ok_or_else(|| format!("no building of kind {kind} of yours at ({x}, {y})"))?;
                let at = l.buildings + rec.id * l.building_stride;
                params[0] = rec.id as i32;
                params[2] = Ty::I32.read(at + l.building.stamp).ok_or("cannot read the building")? as i32;
                if id as u32 == l.cmd_delete {
                    crate::ledger::deleted(l);
                }
                queue(l, id as u32, &params);
                Ok(Outcome::Command)
            }
            Action::CommandAs { player, id, params } => {
                // Mark the record with the player (its player field is unused offline); the
                // watch thunk retargets the acting player when the game runs it.
                crate::watch::install(l)?;
                let at = (l.command_queue + l.queue_player) as usize as *mut i32;
                unsafe {
                    let was = at.read_volatile();
                    at.write_volatile(crate::watch::AS_PLAYER | player);
                    queue(l, id as u32, &params);
                    at.write_volatile(was);
                }
                Ok(Outcome::Command)
            }
            Action::Speed(speed) => {
                unsafe { (l.speed as usize as *mut i32).write_volatile(speed) };
                Ok(Outcome::Speed(Ty::I32.read(l.speed).ok_or("could not read the speed back")?))
            }
            Action::NoRush(ticks, ref extra) => {
                unsafe {
                    (l.norush_left as usize as *mut i32).write_volatile(ticks);
                    (l.norush_total as usize as *mut i32).write_volatile(ticks);
                }
                Ok(Outcome::NoRush(crate::schedule::norush(l, extra.clone())))
            }
            Action::Pending { player, good, value } => {
                let at = l.addr(player, l.goods_pending + 4 * good).ok_or("no such player")?;
                unsafe { (at as usize as *mut i32).write_volatile(value) };
                Ok(Outcome::Command)
            }
            Action::Families(on) => {
                let site = l.families_site;
                let mut jmp = [0x90u8; 9];
                jmp[0] = 0xE9;
                jmp[1..5].copy_from_slice(&((l.families_skip as i64 - (site as i64 + 5)) as i32).to_le_bytes());
                let now = crate::mem::read(site, 9).ok_or("cannot read the game's code")?;
                let (from, to) = if on { (jmp, l.families_orig) } else { (l.families_orig, jmp) };
                if now[..] == to[..] {
                    return Ok(Outcome::Command);
                }
                if now[..] != from[..] {
                    return Err("the game's code is not what this build expects there".into());
                }
                crate::schedule::patch(site, &to)?;
                Ok(Outcome::Command)
            }
            Action::AiOff(p) => {
                if p == local_player(l)? {
                    return Err("that is you".into());
                }
                unsafe { ((l.game_lords + 4 * p) as usize as *mut i32).write_volatile(0) };
                Ok(Outcome::Command)
            }
            Action::Snapshot { units, buildings, works, detail, prints, workers, econ, nature } => {
                let player = local_player(l)?;
                let state = crate::server::state_json(l, player);
                let pop = crate::server::popularity_json(l, player)?;
                // Every player with a town (offline only, like everything here), for checking
                // replays of multiplayer games.
                let others: Vec<String> = (1..=l.max_player)
                    .filter(|&p| l.addr(p, l.field("housing").map(|f| f.offset).unwrap_or(0)).and_then(|a| Ty::I32.read(a)).unwrap_or(0) > 0)
                    .map(|p| crate::server::state_json(l, p))
                    .collect();
                let mut o = Obj::new()
                    .bool("ok", true)
                    .raw("state", &state)
                    .raw("popularity", &pop)
                    .raw("ledger", &crate::ledger::json(l))
                    .raw("players", &shc_core::json::array(others));
                if units {
                    let rows: Vec<String> = crate::server::units(l, None)
                        .iter()
                        .map(|u| format!("[{},{},{},{},{}]", u.id, u.owner, u.kind, u.x, u.y))
                        .collect();
                    o = o.raw("units", &shc_core::json::array(rows));
                }
                if buildings {
                    let rows: Vec<String> = crate::server::records(l, None)
                        .iter()
                        .filter(|r| r.owner > 0)
                        .map(|r| format!("[{},{},{},{},{},{},{},{}]", r.id, r.owner, r.kind, r.x, r.y, r.stamp, r.need, r.have))
                        .collect();
                    o = o.raw("buildings", &shc_core::json::array(rows));
                }
                if works {
                    o = o.raw("works", &crate::works::json());
                }
                if detail {
                    o = o.raw("detail", &crate::building::json(l, player));
                }
                if workers {
                    o = o.raw("workers", &crate::works::workers_json(l)).raw("legs", &crate::works::legs_json());
                }
                if prints {
                    o = o.raw("prints", &crate::prints::json());
                }
                if nature & 1 != 0 {
                    o = o.raw("map", &crate::land::json(l, player));
                }
                if nature & 2 != 0 {
                    o = o.raw("nature", &crate::nature::json(l, player));
                }
                if nature & 4 != 0 {
                    o = o.raw("traffic", &crate::nature::traffic_json());
                }
                // The army figure (army.rs), with `policy army on` only.
                if crate::policy::army_on() {
                    o = o.raw("army", &crate::army::json(&crate::army::read(l, player)));
                }
                // The wealth figure (wealth.rs), with `policy wealth on` only.
                if crate::policy::wealth_on() {
                    o = o.raw("wealth", &crate::wealth::json(&crate::wealth::read(l, player)));
                }
                // The economy tables (econ.rs, people.rs, events.rs).
                for (i, name) in ECON_OPTIONS.iter().enumerate() {
                    if econ & (1 << i) == 0 {
                        continue;
                    }
                    let v = match *name {
                        "economy" => crate::econ::json(l, player),
                        "prices" => crate::econ::prices_json(l),
                        "taxes" => crate::econ::taxes_json(),
                        "campfire" => crate::people::campfire_json(l),
                        "things" => crate::people::things_json(l, player),
                        "events" => crate::events::json(),
                        "timeline" => crate::people::timeline_json(),
                        _ => continue,
                    };
                    o = o.raw(name, &v);
                }
                Ok(Outcome::Snapshot(o.finish()))
            }
            Action::Dump(ref tag) => {
                let path = crate::det::dump(tag)?;
                Ok(Outcome::Snapshot(Obj::new().bool("ok", true).str("path", &path).finish()))
            }
            Action::Save(slot) => {
                offline(l)?;
                crate::schedule::request_save(slot)?;
                let tick = Ty::I32.read(l.tick).unwrap_or(0) as i64;
                Ok(Outcome::Snapshot(Obj::new().bool("ok", true).int("slot", slot as i64).int("tick", tick).finish()))
            }
        }
    }
}

/// Whether a building of `kind` takes workers (the game's own per-kind figure); `None` when the
/// kind is out of range or unreadable. Only these kinds have a sleep button.
/// Whether the delete tool would remove building `id` now (its own check, at the building's
/// tile): Err with the reason when not. Game thread.
pub fn delete_check(l: &Layout, id: u32) -> Result<(), String> {
    delete_check_at(l, id, None)
}

/// `delete_check`, the tool hovered at `at` (default: the record's tile).
pub fn delete_check_at(l: &Layout, id: u32, at: Option<(i32, i32)>) -> Result<(), String> {
    let last = Ty::I32.read(l.buildings).unwrap_or(0);
    if !(1..=last).contains(&(id as i64)) {
        return Err(format!("no building {id}"));
    }
    let rec = l.buildings + id * l.building_stride;
    let player = local_player(l)?;
    if Ty::I16.read(rec + l.building.owner) != Some(player as i64) {
        return Err(format!("building {id} is not yours"));
    }
    // Ask the delete tool's own check, at the building's tile: some buildings (the
    // keep and its parts) cannot be deleted, and the command does not check.
    let x = Ty::I16.read(rec + l.building.x).unwrap_or(-1) as i32;
    let y = Ty::I16.read(rec + l.building.y).unwrap_or(-1) as i32;
    let (x, y) = at.unwrap_or((x, y));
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
            Ok(r) if r == l.placement_reason_alt => unsafe {
                game_text(l, l.placement_text_alt.0, l.placement_text_alt.1)
            },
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
    Ok(())
}

pub fn takes_workers(l: &Layout, kind: u32) -> Option<bool> {
    if kind >= l.sleep_kinds {
        return None;
    }
    Ty::I32.read(l.kind_workers + kind * 4).map(|n| n > 0)
}
