//! shc-editor: edit a game's plan while it plays. A narrow window that stays beside one game
//! window and lists every step of the plan (what, on which tick). The game is held (its own pause)
//! between steps: step through them one at a time, run to a step, or go back to one (the game is
//! played again up to it, fast). Any step can be skipped, moved in time, or rewritten; a step the
//! game refuses is marked with the reason. Whatever is done in the game window with the mouse is
//! noted at its tick and becomes a step of the plan too.
//!
//!     shc-editor PLAN.json --pid N [--out DIR]
//!
//! PLAN.json is a replay file (seed, settings, steps on ticks). Saves go to DIR (default: the
//! plan's folder) as NAME-edit-N.json, replay files again. The bar we write by hand: measuring
//! only, never training.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)]

#[path = "../man.rs"]
mod man;
#[path = "../names.rs"]
mod names;
#[path = "../win.rs"]
mod win;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};
use serde_json::{json, Value};

const BG: Color32 = Color32::from_rgb(18, 20, 26);
const FG: Color32 = Color32::from_rgb(225, 228, 235);
const DIM: Color32 = Color32::from_rgb(130, 136, 150);
const ACCENT: Color32 = Color32::from_rgb(72, 120, 230);
const GOOD: Color32 = Color32::from_rgb(110, 210, 140);
const BAD: Color32 = Color32::from_rgb(240, 110, 100);
const YOURS: Color32 = Color32::from_rgb(120, 180, 255);
const GOLD: Color32 = Color32::from_rgb(240, 200, 90);

const FRAME_TICKS_AT: u32 = 0x479D58; // (ticks between two drawn frames: 11 in the game, 1000 for running fast)
/// The game's four "cursor at an edge of the screen: scroll" tests (left, right, top, bottom).
/// The game compares the cursor's place on the SCREEN, so with a window it scrolls whenever the
/// mouse is right of the game's width: on this panel. Each test's jump is made unconditional
/// (0xEB), so the map no longer scrolls by the edges; the arrow keys and the minimap still do.
const EDGE_JUMPS: [u32; 4] = [0x467BE8, 0x467BFC, 0x467C07, 0x467C1A];
const SPEED_AT: u32 = 0x00D1_9F08;
const FAST: i64 = 8000;
const YOU_WEALTH: f64 = 13017.0;
const YOU_PEOPLE: f64 = 300.0;

#[link(name = "user32")]
extern "system" {
    fn PostMessageW(h: isize, msg: u32, w: usize, l: isize) -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn SetWindowPos(h: isize, after: isize, x: i32, y: i32, w: i32, hh: i32, flags: u32) -> i32;
    fn ShowWindow(h: isize, cmd: i32) -> i32;
}

#[derive(Clone, PartialEq)]
enum Stat {
    Waiting,
    Done,
    Refused(String),
}

#[derive(Clone)]
struct Step {
    id: u64,
    tick: i64,
    cmd: String,
    yours: bool,
    skip: bool,
    /// Given to the game (it runs on its tick, or has run).
    sent: bool,
    stat: Stat,
    /// The last look ahead: why this step would be refused if the plan were played as it is.
    ahead: Option<String>,
}

#[derive(Default)]
struct Town {
    tick: i64,
    gold: i64,
    people: i64,
    housing: i64,
    popularity: i64,
    goods: i64,
}

struct St {
    steps: Vec<Step>,
    next_id: u64,
    town: Town,
    paused: bool,
    playing: bool,
    started: bool,
    busy: String,
    note: String,
    speed: i64,
    /// A step that has already been played was changed: the game no longer matches the plan
    /// from this tick on (go back to it to play the change).
    stale_from: Option<i64>,
    saved: String,
    /// A build step waiting for its place: the next building of its type put down in the game
    /// window with the mouse becomes this step (its tile and its tick).
    pick: Option<u64>,
    /// The look ahead: the whole plan as it is now, played to the end in a second game window.
    ahead: Option<Ahead>,
    ahead_busy: bool,
    /// The plan was changed since the last look ahead.
    ahead_old: bool,
    want_ahead: bool,
}

struct Ahead {
    score: f64,
    gold: i64,
    people: i64,
    goods: i64,
    refused: usize,
}

fn why_of(x: &Value) -> String {
    let w = &x["why"];
    if let Some(short) = w["short"].as_object() {
        let parts: Vec<String> = short.iter().map(|(g, n)| format!("{} {}", n, names::good(g))).collect();
        if !parts.is_empty() {
            return format!("cannot pay for it: short of {}", parts.join(", "));
        }
    }
    w["text"].as_str().or(w["code"].as_str()).or(x["error"].as_str()).unwrap_or("refused").chars().take(110).collect()
}

/// Plays `steps` (tick, command) from tick 0 to `end` in the game window `pid`, as fast as the
/// game goes, and gives the town at `end` and every step the game refused: (tick, command, why).
fn look_ahead(pid: u32, raw: &str, seed: i64, end: i64, steps: &[(i64, String)]) -> Result<(Ahead, Vec<(i64, String, String)>), String> {
    let agent = |c: &str| man::call(&format!("agent {pid} {c}"), Duration::from_secs(120));
    let mark = format!("speed {}", 95_000 + std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() % 5000) as i64);
    agent("policy off")?;
    agent("quit")?;
    agent("lobby")?;
    if agent(&format!("setup raw {raw}"))?["raw"].as_str() != Some(raw) {
        return Err("the second game window did not take the game's settings".into());
    }
    agent(&format!("seed {seed}"))?;
    agent("plan clear")?;
    let _ = agent("policy wealth on");
    let _ = agent(&format!("poke i32 {FRAME_TICKS_AT} 1000"));
    let mut lines = vec![format!("at 1 {mark}")];
    lines.extend(steps.iter().filter(|(t, _)| *t <= end).map(|(t, c)| format!("at {t} {c}")));
    lines.push(format!("at {end} snapshot"));
    lines.push(format!("at {end} speed 20"));
    for part in lines.chunks(200) {
        let cmds: Vec<String> = part.iter().map(|c| format!("agent {pid} {c}")).collect();
        let out = man::send(&cmds, Duration::from_secs(120)).ok_or("no answer from the game manager")?;
        if let Some((c, o)) = part.iter().zip(&out).find(|(_, o)| o["ok"].as_bool() != Some(true)) {
            return Err(format!("the second game window does not take {c:?}: {}", o["error"].as_str().unwrap_or("?")));
        }
    }
    agent("restart nowait")?;
    let t0 = Instant::now();
    let res = loop {
        if t0.elapsed() > Duration::from_secs(240) {
            let _ = agent("quit");
            return Err("the look ahead did not reach the end in four minutes".into());
        }
        std::thread::sleep(Duration::from_millis(400));
        let Ok(st) = agent("state") else { continue };
        if st["tick"].as_i64().unwrap_or(0) < end {
            continue;
        }
        let Ok(r) = agent("results 0 100000") else { continue };
        let list = r["results"].as_array().cloned().unwrap_or_default();
        if list.first().and_then(|x| x["cmd"].as_str()) == Some(mark.as_str()) && list.iter().any(|x| x["cmd"].as_str() == Some("snapshot") && x["tick"].as_i64() == Some(end)) {
            break list;
        }
    };
    let _ = agent(&format!("poke i32 {FRAME_TICKS_AT} 11"));
    let _ = agent("quit");
    let snap = res.iter().find(|x| x["cmd"].as_str() == Some("snapshot") && x["tick"].as_i64() == Some(end)).map(|x| x["reply"].clone()).unwrap_or(Value::Null);
    let (gold, people) = (snap["state"]["gold"].as_i64().unwrap_or(0), snap["state"]["people"].as_i64().unwrap_or(0));
    let goods = snap["wealth"]["goods"].as_f64().unwrap_or(0.0) as i64;
    let bad: Vec<(i64, String, String)> = res
        .iter()
        .filter(|x| x["ok"].as_bool() != Some(true))
        .filter_map(|x| Some((x["tick"].as_i64()?, x["cmd"].as_str()?.to_string(), why_of(x))))
        .filter(|(_, c, _)| !c.starts_with("speed") && !c.starts_with("snapshot"))
        .collect();
    Ok((Ahead { score: score(gold, goods, people), gold, people, goods, refused: bad.len() }, bad))
}

enum Cmd {
    /// Play the game again from tick 0, fast, and hold it at this tick.
    Goto(i64),
    /// Let the game run; hold it when it reaches this tick (None: until Pause).
    Play(Option<i64>),
    Pause,
    Save,
    /// Play the plan as it is now to the end in the second game window, and say what it gives.
    Ahead,
}

struct Game {
    pid: u32,
    raw: String,
    seed: i64,
    end: i64,
    base: Value,
    plan: PathBuf,
    out: PathBuf,
}

fn score(gold: i64, goods: i64, people: i64) -> f64 {
    (((gold + goods) as f64 / YOU_WEALTH) * (people as f64 / YOU_PEOPLE)).max(0.0).sqrt() * 100.0
}

fn game_id(cmd: &str) -> Option<i64> {
    Some(match cmd.split_whitespace().next()? {
        "build" => 28,
        "tax" => 34,
        "rations" => 35,
        "market" => 38,
        "sleep" => 43,
        "deleteof" | "delete" => 29,
        "make" => 33,
        _ => return None,
    })
}

struct Engine {
    g: Game,
    st: Arc<Mutex<St>>,
    rx: Receiver<Cmd>,
    wake: Box<dyn Fn() + Send>,
    target: Option<i64>,
    results_from: i64,
    seen: HashSet<i64>,
    place: HashMap<i64, (i64, i64, i64)>,
    last_slow: Instant,
    /// Steps up to this tick have had their turn (given to the game, or left behind).
    fed_to: i64,
    /// For checking the editor without a person: the state written here as it changes.
    dump: Option<PathBuf>,
    /// How many times the game was played again (each go marks its own start).
    gen: u64,
    /// A second game window, for looking ahead (--shadow PID).
    shadow: Option<u32>,
    ctx: egui::Context,
}

impl Engine {
    fn dump(&self) {
        let Some(p) = &self.dump else { return };
        let s = self.st.lock().unwrap();
        let t = &s.town;
        let v = json!({"tick": t.tick, "gold": t.gold, "people": t.people, "goods": t.goods, "score": score(t.gold, t.goods, t.people), "playing": s.playing, "paused": s.paused,
            "busy": s.busy, "note": s.note, "ahead": s.ahead.as_ref().map(|a| serde_json::json!([a.score, a.gold, a.goods, a.people, a.refused])), "ahead_busy": s.ahead_busy,
            "would_refuse": s.steps.iter().filter_map(|x| x.ahead.as_ref().map(|w| format!("{} {}: {}", x.tick, x.cmd, w))).collect::<Vec<_>>(), "saved": s.saved, "steps": s.steps.len(), "sent": s.steps.iter().filter(|x| x.sent).count(),
            "done": s.steps.iter().filter(|x| x.stat == Stat::Done).count(), "yours": s.steps.iter().filter(|x| x.yours).map(|x| format!("{} {}", x.tick, x.cmd)).collect::<Vec<_>>(),
            "refused": s.steps.iter().filter(|x| matches!(x.stat, Stat::Refused(_))).map(|x| format!("{} {}", x.tick, x.cmd)).collect::<Vec<_>>()});
        let _ = std::fs::write(p, v.to_string());
    }

    fn agent(&self, cmd: &str) -> Result<Value, String> {
        man::call(&format!("agent {} {cmd}", self.g.pid), Duration::from_secs(120))
    }

    fn tick(&self) -> Option<i64> {
        self.agent("state").ok().and_then(|s| s["tick"].as_i64())
    }

    fn hwnd(&self) -> Option<isize> {
        win::game_windows().into_iter().find(|&(p, _)| p == self.g.pid).map(|(_, h)| h)
    }

    fn say(&self, busy: &str) {
        self.st.lock().unwrap().busy = busy.to_string();
        (self.wake)();
    }

    fn moving(&self) -> bool {
        let a = self.tick();
        std::thread::sleep(Duration::from_millis(220));
        let b = self.tick();
        a != b
    }

    /// Held: the game's speed value set to 1, one tick a second. (Not the game's own pause: that
    /// one refuses building, and a game paused and resumed does not replay the same. A speed of 0
    /// the game puts back to 40.) Released by the next `speed`.
    fn hold(&self, want: bool) {
        if want {
            let _ = self.agent(&format!("poke i32 {SPEED_AT} 1"));
        }
        self.st.lock().unwrap().paused = want;
    }

    fn no_edge_scroll(&self) {
        let cmds: Vec<String> = EDGE_JUMPS.iter().map(|a| format!("agent {} poke u8 {a} 235", self.g.pid)).collect();
        let _ = man::send(&cmds, Duration::from_secs(5));
    }

    fn frames(&self, fast: bool) {
        let _ = self.agent(&format!("poke i32 {FRAME_TICKS_AT} {}", if fast { 1000 } else { 11 }));
    }

    /// Running fast from tick `from` to be slow again by tick `slow`: the game plays a whole batch
    /// of ticks between two frames and takes a new speed only at a frame, so a slow-down planned
    /// in the middle of a batch of 1,000 comes up to 1,000 ticks late. The batch is sized so that
    /// one ends just before `slow`, and the slow-down is planned inside that last batch.
    /// Returns the tick to plan `speed 20` on; None when the stretch is too short to run fast.
    fn sprint(&self, from: i64, slow: i64) -> Option<i64> {
        let span = slow - from;
        if span < 120 {
            return None;
        }
        let k = (span + 999) / 1000;
        let n = span / k;
        let _ = self.agent(&format!("poke i32 {FRAME_TICKS_AT} {n}"));
        Some(from + n * k - 2)
    }

    fn send_steps(&self, lines: &[String]) -> Result<(), String> {
        for part in lines.chunks(200) {
            let cmds: Vec<String> = part.iter().map(|c| format!("agent {} {c}", self.g.pid)).collect();
            let out = man::send(&cmds, Duration::from_secs(120)).ok_or("no answer from the game manager")?;
            for (c, o) in part.iter().zip(&out) {
                if o["ok"].as_bool() != Some(true) {
                    return Err(format!("the game does not take {c:?}: {}", o["error"].as_str().unwrap_or("?")));
                }
            }
        }
        Ok(())
    }

    /// From tick 0 again, fast, with the plan as it now is, and held at `to`.
    fn goto(&mut self, to: i64) -> Result<(), String> {
        let to = to.clamp(5, self.g.end);
        self.say(&format!("playing the game again up to tick {to}..."));
        self.target = None;
        self.agent("policy off")?;
        self.agent("quit")?;
        self.agent("lobby")?;
        if self.agent(&format!("setup raw {}", self.g.raw))?["raw"].as_str() != Some(self.g.raw.as_str()) {
            return Err("the game's settings did not load".into());
        }
        self.agent(&format!("seed {}", self.g.seed))?;
        self.agent("plan clear")?;
        let _ = self.agent("policy wealth on");
        self.agent("watch on")?;
        let _ = self.agent("watch");
        let brake = if to > 300 { self.sprint(0, to - 15) } else { None };
        let fast = brake.is_some();
        if !fast {
            self.frames(false);
        }
        // (Fast, but no faster than the game keeps up with: past that it owes ticks and runs on after the brake.)
        // (The mark: a speed no other go of this session used, see the wait below.)
        self.gen += 1;
        let mark = format!("speed {}", if fast { FAST + (self.gen % 50) as i64 } else { 20 + (self.gen % 8) as i64 });
        let mut lines = vec![format!("at 1 {mark}")];
        {
            let mut s = self.st.lock().unwrap();
            for x in s.steps.iter_mut() {
                x.stat = Stat::Waiting;
                x.sent = !x.skip && x.tick < to;
                if x.sent {
                    lines.push(format!("at {} {}", x.tick, x.cmd));
                }
            }
            s.stale_from = None;
            s.playing = false;
        }
        if let Some(b) = brake {
            lines.push(format!("at {b} speed 20"));
        }
        self.send_steps(&lines)?;
        self.results_from = 0;
        self.fed_to = to - 1;
        self.seen.clear();
        self.agent("restart nowait")?;
        self.no_edge_scroll();
        // (The restart takes a moment: until then the old game's tick is still read, and one past
        // `to` would end the wait at once, with the new game then running on unheld. The new game
        // is known by its first planned line, the speed with this go's own mark in it.)
        let t1 = Instant::now();
        while t1.elapsed() < Duration::from_secs(40) {
            let first = self.agent("results 0 1").ok().and_then(|r| r["results"][0]["cmd"].as_str().map(|c| c.to_string()));
            if first.as_deref() == Some(mark.as_str()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let t0 = Instant::now();
        loop {
            match self.tick() {
                Some(t) if t >= to => break,
                _ if t0.elapsed() > Duration::from_secs(180) => return Err("the game did not get there in three minutes".into()),
                _ => std::thread::sleep(Duration::from_millis(40)),
            }
        }
        self.hold(true);
        self.frames(false);
        self.st.lock().unwrap().started = true;
        self.read_results();
        self.read_town(true);
        Ok(())
    }

    fn read_town(&mut self, slow: bool) {
        if let Ok(s) = self.agent("state") {
            let mut st = self.st.lock().unwrap();
            let t = &mut st.town;
            t.tick = s["tick"].as_i64().unwrap_or(t.tick);
            t.gold = s["gold"].as_i64().unwrap_or(t.gold);
            t.people = s["people"].as_i64().unwrap_or(t.people);
            t.housing = s["housing"].as_i64().unwrap_or(t.housing);
            t.popularity = s["popularity"].as_i64().unwrap_or(t.popularity);
        }
        if slow {
            if let Ok(w) = self.agent("wealth") {
                self.st.lock().unwrap().town.goods = w["goods"].as_i64().unwrap_or(0);
            }
        }
    }

    /// What the plan's steps did so far.
    fn read_results(&mut self) {
        let Ok(r) = self.agent(&format!("results {} 100000", self.results_from)) else { return };
        self.results_from = r["next"].as_i64().unwrap_or(self.results_from);
        let mut s = self.st.lock().unwrap();
        for x in r["results"].as_array().into_iter().flatten() {
            let (tick, cmd) = (x["tick"].as_i64().unwrap_or(-1), x["cmd"].as_str().unwrap_or(""));
            if let Some(step) = s.steps.iter_mut().find(|p| p.sent && p.stat == Stat::Waiting && p.cmd == cmd && (p.tick - tick).abs() <= 1) {
                step.stat = if x["ok"].as_bool() == Some(true) {
                    Stat::Done
                } else {
                    let why = x["why"]["text"].as_str().or(x["why"]["code"].as_str()).or(x["error"].as_str()).unwrap_or("refused");
                    Stat::Refused(why.chars().take(90).collect())
                };
            }
        }
    }

    /// What was done in the game window by hand since the last look: new steps of the plan.
    fn read_hands(&mut self) {
        if let Ok(b) = self.agent("buildings") {
            for x in b["buildings"].as_array().into_iter().flatten() {
                if let (Some(id), Some(k), Some(px), Some(py)) = (x["id"].as_i64(), x["kind"].as_i64(), x["x"].as_i64(), x["y"].as_i64()) {
                    self.place.insert(id, (k, px, py));
                }
            }
        }
        let Ok(w) = self.agent("watch") else { return };
        let mut s = self.st.lock().unwrap();
        for c in w["commands"].as_array().into_iter().flatten() {
            let (seq, id, tick) = (c["seq"].as_i64().unwrap_or(-1), c["id"].as_i64().unwrap_or(-1), c["tick"].as_i64().unwrap_or(0));
            if c["run"].as_bool() == Some(true) || ![28, 29, 33, 34, 35, 38, 43].contains(&id) || !self.seen.insert(seq) {
                continue;
            }
            let p: Vec<i64> = c["params"].as_array().into_iter().flatten().filter_map(|v| v.as_i64()).collect();
            let at = |i: usize| p.get(i).copied().unwrap_or(0);
            let cmd = match id {
                28 => format!("build {} {} {}", at(2), at(0), at(1)),
                34 => format!("tax {}", at(0)),
                35 => format!("rations {}", at(0)),
                29 | 33 if self.place.contains_key(&at(0)) => {
                    let (k, x, y) = self.place[&at(0)];
                    format!("commandat {k} {x} {y} {id} {}", p.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" "))
                }
                _ => format!("command {id} {}", p.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ")),
            };
            // The plan's own steps pass the same way: a build of its tile and type (it may have
            // waited for its cost), anything else of its kind on its tick.
            let plans = s.steps.iter().any(|x| {
                x.sent && !x.yours && if id == 28 { x.cmd == cmd || x.cmd.starts_with(&format!("{cmd} ")) } else { game_id(&x.cmd) == Some(id) && (x.tick - tick).abs() <= 1 }
            });
            if plans {
                continue;
            }
            if id == 28 {
                let ty = at(2).to_string();
                let hit = s.pick.and_then(|want| s.steps.iter().position(|x| x.id == want && x.cmd.split_whitespace().nth(1) == Some(ty.as_str())));
                if let Some(i) = hit {
                    let x = &mut s.steps[i];
                    x.cmd = cmd;
                    x.tick = tick.max(2);
                    x.skip = false;
                    x.yours = true;
                    x.sent = true;
                    x.stat = Stat::Done;
                    s.pick = None;
                    s.note = "placed: that step now uses the tile you chose".into();
                    s.want_ahead = true;
                    s.steps.sort_by_key(|x| (x.tick, x.id));
                    continue;
                }
            }
            let nid = s.next_id;
            s.next_id += 1;
            s.steps.push(Step { id: nid, tick: tick.max(2), cmd, yours: true, skip: false, sent: true, stat: Stat::Done, ahead: None });
            s.want_ahead = true;
            s.steps.sort_by_key(|x| (x.tick, x.id));
        }
    }

    /// The steps coming up in the next moments, given to the game.
    fn feed(&mut self, now: i64, held: bool) {
        let speed = self.st.lock().unwrap().speed;
        // (At full speed the game outruns any feeding: everything up to where it stops is given at once.
        // Held, the game still creeps on, one tick a second: the plan goes with it, a few ticks ahead,
        // so no step is left behind however long the hold lasts.)
        let ahead = if held { 4 } else if speed > 1000 { 1_000_000 } else { (speed * 3).clamp(150, 4000) };
        let lines: Vec<String> = {
            let mut s = self.st.lock().unwrap();
            let lim = self.target.map_or(now + ahead, |t| (now + ahead).min(t)).max(now + 2);
            let from = self.fed_to;
            let mut moved = false;
            let out: Vec<String> = s
                .steps
                .iter_mut()
                .filter(|x| !x.sent && !x.skip && x.tick > from && x.tick <= lim)
                .map(|x| {
                    // (The clock cannot be held on an exact tick: a step it ran a few ticks past
                    // is played now, and keeps the tick it really ran on.)
                    if x.tick <= now + 1 {
                        x.tick = now + 3;
                        moved = true;
                    }
                    x.sent = true;
                    x.stat = Stat::Waiting;
                    format!("at {} {}", x.tick, x.cmd)
                })
                .collect();
            if moved {
                s.steps.sort_by_key(|x| (x.tick, x.id));
            }
            self.fed_to = self.fed_to.max(lim);
            out
        };
        if !lines.is_empty() {
            if let Err(e) = self.send_steps(&lines) {
                self.st.lock().unwrap().note = e;
            }
        }
    }

    fn play(&mut self, until: Option<i64>) {
        let (speed, now) = {
            let s = self.st.lock().unwrap();
            (s.speed, s.town.tick)
        };
        self.target = until.map(|t| t.min(self.g.end));
        self.feed(now, false);
        self.hold(false);
        // (Without a tick to stop on, a fast run still ends at the game's end.)
        let stop_at = self.target.unwrap_or(self.g.end);
        let brake = if speed > 2000 { self.sprint(now, stop_at - 15) } else { None };
        if brake.is_none() {
            self.frames(false);
        }
        let _ = self.agent(&format!("speed {}", if speed > 2000 && brake.is_none() { 90 } else { speed }));
        if let Some(b) = brake {
            let _ = self.agent(&format!("at {b} speed 20"));
        } else if speed > 90 && stop_at - 15 > now + 5 {
            let _ = self.agent(&format!("at {} speed 20", stop_at - 15));
        }
        let mut s = self.st.lock().unwrap();
        s.playing = true;
        s.busy.clear();
    }

    fn stop(&mut self) {
        self.hold(true);
        self.frames(false);
        self.target = None;
        self.st.lock().unwrap().playing = false;
        self.read_results();
        self.read_hands();
        self.read_town(true);
        self.dump();
    }

    fn save(&self) {
        let s = self.st.lock().unwrap();
        let steps: Vec<Value> = s.steps.iter().filter(|x| !x.skip).map(|x| json!({"tick": x.tick, "cmd": x.cmd})).collect();
        let all: Vec<Value> = s.steps.iter().map(|x| json!({"tick": x.tick, "cmd": x.cmd, "yours": x.yours, "skip": x.skip})).collect();
        let mut f = self.g.base.clone();
        f["steps"] = json!(steps);
        f["editor"] = json!(all);
        f["title"] = json!(format!("edited by hand from {}", self.g.plan.file_name().and_then(|n| n.to_str()).unwrap_or("a plan")));
        let stem = self.g.plan.file_stem().and_then(|n| n.to_str()).unwrap_or("plan").split("-edit-").next().unwrap_or("plan").to_string();
        let mut n = 1;
        let path = loop {
            let p = self.g.out.join(format!("{stem}-edit-{n}.json"));
            if !p.exists() {
                break p;
            }
            n += 1;
        };
        drop(s);
        let note = match std::fs::write(&path, serde_json::to_string(&f).unwrap_or_default()) {
            Ok(()) => format!("saved {}", path.display()),
            Err(e) => format!("could not save: {e}"),
        };
        let mut s = self.st.lock().unwrap();
        s.saved = path.display().to_string();
        s.note = note;
    }

    /// The look ahead, on its own thread: the editor goes on meanwhile.
    fn ahead(&mut self) {
        let Some(pid) = self.shadow else {
            self.st.lock().unwrap().note = "no second game window to look ahead in (start the editor with --shadow PID)".into();
            return;
        };
        let steps: Vec<(i64, String)> = {
            let mut s = self.st.lock().unwrap();
            if s.ahead_busy {
                s.want_ahead = true;
                return;
            }
            s.ahead_busy = true;
            s.ahead_old = false;
            s.want_ahead = false;
            s.steps.iter().filter(|x| !x.skip).map(|x| (x.tick, x.cmd.clone())).collect()
        };
        let (st, ctx, raw, seed, end) = (self.st.clone(), self.ctx.clone(), self.g.raw.clone(), self.g.seed, self.g.end);
        std::thread::spawn(move || {
            let out = look_ahead(pid, &raw, seed, end, &steps);
            let mut s = st.lock().unwrap();
            s.ahead_busy = false;
            match out {
                Ok((a, bad)) => {
                    for x in s.steps.iter_mut() {
                        x.ahead = bad.iter().find(|(t, c, _)| *c == x.cmd && (*t - x.tick).abs() <= 1).map(|(_, _, w)| w.clone());
                    }
                    s.ahead = Some(a);
                }
                Err(e) => s.note = e,
            }
            drop(s);
            ctx.request_repaint();
        });
    }

    fn run(mut self) {
        self.no_edge_scroll();
        loop {
            while let Ok(c) = self.rx.try_recv() {
                let res = match c {
                    Cmd::Goto(t) => self.goto(t),
                    Cmd::Play(u) => {
                        if !self.st.lock().unwrap().started {
                            self.goto(5).map(|_| self.play(u))
                        } else {
                            self.play(u);
                            Ok(())
                        }
                    }
                    Cmd::Pause => {
                        self.stop();
                        Ok(())
                    }
                    Cmd::Save => {
                        self.save();
                        Ok(())
                    }
                    Cmd::Ahead => {
                        self.ahead();
                        Ok(())
                    }
                };
                let mut s = self.st.lock().unwrap();
                s.busy.clear();
                if let Err(e) = res {
                    s.note = e;
                }
                drop(s);
                self.dump();
                (self.wake)();
            }
            let (playing, started) = {
                let s = self.st.lock().unwrap();
                (s.playing, s.started)
            };
            if self.shadow.is_some() && { let s = self.st.lock().unwrap(); s.want_ahead && !s.ahead_busy } {
                self.ahead();
            }
            if playing {
                let slow = self.last_slow.elapsed() > Duration::from_millis(900);
                self.read_town(slow);
                let now = self.st.lock().unwrap().town.tick;
                self.feed(now, false);
                if slow {
                    self.last_slow = Instant::now();
                    self.read_results();
                    self.read_hands();
                }
                if self.target.is_some_and(|t| now >= t) || now >= self.g.end {
                    self.stop();
                    if self.st.lock().unwrap().speed > 1000 {
                        self.st.lock().unwrap().speed = 40;
                    }
                    if now >= self.g.end {
                        self.st.lock().unwrap().note = "the game is at its end: the score above is this plan's".into();
                    }
                }
                if slow {
                    self.dump();
                }
                (self.wake)();
                std::thread::sleep(Duration::from_millis(60));
            } else {
                if started && self.last_slow.elapsed() > Duration::from_millis(500) {
                    self.last_slow = Instant::now();
                    self.read_town(true);
                    let now = self.st.lock().unwrap().town.tick;
                    if now < self.g.end {
                        self.feed(now, true);
                    }
                    self.read_results();
                    self.read_hands();
                    self.dump();
                    (self.wake)();
                }
                std::thread::sleep(Duration::from_millis(80));
            }
        }
    }
}

struct App {
    st: Arc<Mutex<St>>,
    tx: Sender<Cmd>,
    end: i64,
    pid: u32,
    sel: Option<u64>,
    only_problems: bool,
    hide_done: bool,
    follow: bool,
    find: String,
    placed: bool,
    /// Where the panel was last put (beside the game window).
    at: Option<(i32, i32)>,
    /// When the game window was last brought back onto the screen.
    fetched: Option<Instant>,
    /// His own game's score (from the plan's title), to compare a look ahead with.
    base_score: Option<f64>,
    /// A step to scroll the list to.
    show: Option<u64>,
    only_ahead: bool,
    /// The time slider while it is being dragged.
    seek: Option<f32>,
    // The new-step form.
    adding: bool,
    new_tick: i64,
    new_kind: usize,
    new_type: i64,
    new_x: i64,
    new_y: i64,
    new_near: bool,
    new_level: i64,
    new_good: String,
    new_lots: i64,
    new_raw: String,
}

const KINDS: [&str; 6] = ["Build", "Tax", "Rations", "Buy", "Sell", "Other"];

fn commas(n: i64) -> String {
    names::commas(n)
}

impl App {
    fn stat(ui: &mut egui::Ui, label: &str, value: String, c: Color32) {
        ui.vertical(|ui| {
            ui.label(RichText::new(label).color(DIM).small());
            ui.label(RichText::new(value).color(c).size(17.0).strong());
        });
        ui.add_space(8.0);
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(200));
        // Attached to the game window: always at its right edge (its left one when there is no
        // room), and it follows when the game window is moved. A game window the manager opened
        // out of sight (training keeps them off the screen) is first brought onto the screen.
        if let Some((_, h)) = win::game_windows().into_iter().find(|&(p, _)| p == self.pid) {
            let mut r = win::window_rect(h);
            let lost = win::minimised(h) || r.left < -10_000 || r.top < -10_000;
            if lost && self.fetched.map_or(true, |t| t.elapsed() > Duration::from_secs(2)) {
                self.fetched = Some(Instant::now());
                unsafe {
                    ShowWindow(h, 9);
                    SetWindowPos(h, 0, 16, 16, 0, 0, 0x0001 | 0x0004 | 0x0010);
                }
                r = win::window_rect(h);
            }
            self.placed = true;
            if r.left > -10_000 && !win::minimised(h) {
                let ppp = ctx.pixels_per_point();
                let (sw, w) = (unsafe { GetSystemMetrics(0) }, (470.0 * ppp) as i32);
                let x = if r.right + w <= sw { r.right } else if r.left - w >= 0 { r.left - w } else { sw - w };
                let at = (x, r.top.max(0));
                if self.at != Some(at) {
                    self.at = Some(at);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(at.0 as f32 / ppp, at.1 as f32 / ppp)));
                }
            }
        }
        let mut s = self.st.lock().unwrap();
        let busy = !s.busy.is_empty();
        let next = s.steps.iter().find(|x| !x.sent && !x.skip && x.tick > s.town.tick).map(|x| (x.id, x.tick));
        let sel_tick = self.sel.and_then(|id| s.steps.iter().find(|x| x.id == id)).map(|x| x.tick);

        egui::TopBottomPanel::top("town").frame(egui::Frame::none().fill(BG).inner_margin(8.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let t = &s.town;
                Self::stat(ui, "tick", format!("{} / {}", commas(t.tick), commas(self.end)), FG);
                Self::stat(ui, "gold", commas(t.gold), GOLD);
                Self::stat(ui, "people", format!("{} / {}", t.people, t.housing), FG);
                Self::stat(ui, "goods", commas(t.goods), FG);
                Self::stat(ui, "score now", format!("{:.2}", score(t.gold, t.goods, t.people)), GOOD);
            });
            // Time: drag to any moment; on release the game is played again, fast, up to it.
            ui.horizontal(|ui| {
                let mut v = self.seek.unwrap_or(s.town.tick as f32);
                ui.spacing_mut().slider_width = (ui.available_width() - 130.0).max(120.0);
                let r = ui.add_enabled(!busy, egui::Slider::new(&mut v, 0.0..=self.end as f32).show_value(false));
                if r.dragged() || r.changed() {
                    self.seek = Some(v);
                }
                let min = |t: f32| format!("{}:{:02}", (t / 2400.0) as i64, ((t % 2400.0) / 40.0) as i64);
                ui.label(RichText::new(match self.seek {
                    Some(t) => format!("go to {} (tick {})", min(t), commas(t as i64)),
                    None => format!("{} of {}", min(s.town.tick as f32), min(self.end as f32)),
                }).color(if self.seek.is_some() { GOLD } else { DIM }).small());
                if self.seek.is_some() && !r.dragged() && !ui.input(|i| i.pointer.any_down()) {
                    let t = self.seek.take().unwrap_or(0.0) as i64;
                    let _ = self.tx.send(Cmd::Goto(t));
                }
            }).response.on_hover_text("Drag to a moment of the game: forwards or back. The game is played again from the start, fast, with the plan as it is now, and held there");
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if s.playing {
                    if ui.add_enabled(!busy, egui::Button::new(RichText::new("  ⏸ Hold  ").strong().color(Color32::WHITE)).fill(ACCENT)).on_hover_text("Holds the game where it is (one tick a second, so you can still build with the mouse)").clicked() {
                        let _ = self.tx.send(Cmd::Pause);
                    }
                } else if ui.add_enabled(!busy, egui::Button::new(RichText::new("  ▶ Play  ").strong().color(Color32::WHITE)).fill(ACCENT)).on_hover_text("Lets the game run, his steps on their ticks, until you hold it. Build with the mouse while it runs: it is noted").clicked() {
                    let _ = self.tx.send(Cmd::Play(None));
                }
                if ui.add_enabled(!busy && !s.playing && next.is_some(), egui::Button::new("Next step ▸")).on_hover_text("Runs the game to the next step, plays it, and holds").clicked() {
                    if let Some((_, t)) = next {
                        let _ = self.tx.send(Cmd::Play(Some(t + 4)));
                    }
                }
                if ui.add_enabled(!busy && !s.playing && sel_tick.is_some_and(|t| t - 25 > s.town.tick), egui::Button::new("Run to selected")).on_hover_text("Runs the game to just before the selected step, and holds").clicked() {
                    let _ = self.tx.send(Cmd::Play(sel_tick.map(|t| t - 25)));
                }
                if ui.add_enabled(!busy && sel_tick.is_some(), egui::Button::new("⟲ Back to selected")).on_hover_text("Plays the game again from the start, fast, with the plan as it is now, and holds just before the selected step").clicked() {
                    let _ = self.tx.send(Cmd::Goto(sel_tick.unwrap_or(5) - 25));
                }
                if ui.add_enabled(!busy && !s.playing, egui::Button::new("To the end ⏭")).on_hover_text("Runs the rest of the plan at full speed and shows its score").clicked() {
                    s.speed = FAST;
                    let _ = self.tx.send(Cmd::Play(Some(self.end)));
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("speed").color(DIM));
                for v in [20, 40, 90, 300, 1000] {
                    if ui.selectable_label(s.speed == v, v.to_string()).clicked() {
                        s.speed = v;
                    }
                }
                ui.separator();
                if ui.button("Save").on_hover_text("Writes the plan as it is now to a new file (skipped steps left out)").clicked() {
                    let _ = self.tx.send(Cmd::Save);
                }
                ui.checkbox(&mut self.follow, "follow");
            });
            if busy {
                ui.label(RichText::new(&s.busy).color(GOLD));
            } else if !s.started {
                ui.label(RichText::new("Press Play or Next step to start the game. Between steps it is held (one tick a second), and you can build with the mouse meanwhile.").color(DIM));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(!s.ahead_busy, egui::Button::new("Look ahead")).on_hover_text("Plays the plan as it is now to the end in a second game window (about 15 seconds) and says what it gives: the score, and every step the game would refuse and why. Your game here is not touched.").clicked() {
                    let _ = self.tx.send(Cmd::Ahead);
                }
                if s.ahead_busy {
                    ui.label(RichText::new("playing the plan to the end in the second window...").color(GOLD).small());
                } else if let Some(a) = &s.ahead {
                    let c = if s.ahead_old { DIM } else { FG };
                    ui.label(RichText::new(format!("this plan ends on {:.2} ({} gold, {} goods, {} people)", a.score, commas(a.gold), commas(a.goods), a.people)).color(c));
                    if let Some(b) = self.base_score {
                        let d = a.score - b;
                        ui.label(RichText::new(format!("{d:+.2} against his own {b:.2}")).color(if s.ahead_old { DIM } else if d >= 0.0 { GOOD } else { BAD }));
                    }
                    if s.ahead_old {
                        ui.label(RichText::new("(before your last change: look ahead again)").color(GOLD).small());
                    }
                }
            });
            let will: Vec<(u64, i64, String, String)> = s.steps.iter().filter(|x| !x.skip).filter_map(|x| x.ahead.as_ref().map(|w| (x.id, x.tick, names::describe(&x.cmd).1, w.clone()))).collect();
            if !will.is_empty() && !s.ahead_busy {
                ui.label(RichText::new(format!("{} steps would be refused. Skip one, move it later, or free what it lacks:", will.len())).color(BAD).small());
                for (id, tick, what, why) in will.iter().take(6) {
                    if ui.selectable_label(self.sel == Some(*id), RichText::new(format!("{:>6}  {what}: {why}", commas(*tick))).color(BAD).small().monospace()).clicked() {
                        self.sel = Some(*id);
                        self.find.clear();
                        self.show = Some(*id);
                    }
                }
                if will.len() > 6 {
                    ui.label(RichText::new(format!("and {} more: tick \"will be refused\" below to list them", will.len() - 6)).color(DIM).small());
                }
            }
            if !busy && s.started && s.paused && !s.playing && s.town.tick < self.end {
                ui.label(RichText::new("Held: the game moves one tick a second (it cannot be stopped fully), and the plan's steps still run on their ticks.").color(GOLD).small());
            }
            if let Some(t) = s.stale_from {
                ui.label(RichText::new(format!("A step that was already played was changed (tick {}): select it and press Back to selected to play the change.", commas(t))).color(GOLD));
            }
            if !s.note.is_empty() {
                ui.label(RichText::new(&s.note).color(DIM).small());
            }
        });

        // The selected step: what it is, and how to change it.
        egui::TopBottomPanel::bottom("edit").frame(egui::Frame::none().fill(BG).inner_margin(8.0)).show(ctx, |ui| {
            let now = s.town.tick;
            let mut stale: Option<i64> = None;
            let mut delete = false;
            let mut resort = false;
            let mut copy: Option<(i64, String)> = None;
            let mut pick: Option<(u64, i64)> = None;
            let mut changed = false;
            // A new step, written here: what, and on which tick.
            ui.horizontal_wrapped(|ui| {
                if ui.button(if self.adding { "✕ New step" } else { "＋ New step" }).on_hover_text("Writes a new step into the plan (a building is easier placed with the mouse in the game: it is noted)").clicked() {
                    self.adding = !self.adding;
                    self.new_tick = sel_tick.map_or(now + 50, |t| t + 10).clamp(2, self.end - 1);
                }
                if self.adding {
                    ui.label(RichText::new("tick").color(DIM));
                    ui.add(egui::DragValue::new(&mut self.new_tick).speed(5.0).range(2..=self.end - 1));
                    egui::ComboBox::from_id_salt("kind").selected_text(KINDS[self.new_kind]).width(80.0).show_ui(ui, |ui| {
                        for (i, k) in KINDS.iter().enumerate() {
                            ui.selectable_value(&mut self.new_kind, i, *k);
                        }
                    });
                    let cmd = match self.new_kind {
                        0 => {
                            egui::ComboBox::from_id_salt("type").selected_text(names::building(self.new_type)).width(150.0).height(400.0).show_ui(ui, |ui| {
                                for (t, name) in names::building_types() {
                                    ui.selectable_value(&mut self.new_type, t, name);
                                }
                            });
                            ui.label(RichText::new("x").color(DIM));
                            ui.add(egui::DragValue::new(&mut self.new_x).range(0..=399));
                            ui.label(RichText::new("y").color(DIM));
                            ui.add(egui::DragValue::new(&mut self.new_y).range(0..=399));
                            ui.checkbox(&mut self.new_near, "or nearest free tile");
                            format!("build {} {} {}{}", self.new_type, self.new_x, self.new_y, if self.new_near { " near 12" } else { "" })
                        }
                        1 | 2 => {
                            let max = if self.new_kind == 1 { 11 } else { 4 };
                            self.new_level = self.new_level.clamp(0, max);
                            ui.label(RichText::new("level").color(DIM));
                            ui.add(egui::DragValue::new(&mut self.new_level).range(0..=max));
                            format!("{} {}", if self.new_kind == 1 { "tax" } else { "rations" }, self.new_level)
                        }
                        3 | 4 => {
                            egui::ComboBox::from_id_salt("good").selected_text(names::good(&self.new_good)).width(100.0).height(400.0).show_ui(ui, |ui| {
                                for g in names::good_names() {
                                    ui.selectable_value(&mut self.new_good, g.to_string(), names::good(g));
                                }
                            });
                            ui.label(RichText::new("batches of 5").color(DIM));
                            ui.add(egui::DragValue::new(&mut self.new_lots).range(1..=200));
                            format!("market {} {} {}", if self.new_kind == 3 { "buy" } else { "sell" }, self.new_good, self.new_lots)
                        }
                        _ => {
                            ui.add(egui::TextEdit::singleline(&mut self.new_raw).hint_text("as the game reads it: sleep 27 on, deleteof 54 oldest...").desired_width(220.0).font(egui::TextStyle::Monospace));
                            self.new_raw.trim().to_string()
                        }
                    };
                    if ui.add_enabled(!cmd.is_empty(), egui::Button::new(RichText::new("Add").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                        copy = Some((self.new_tick, cmd));
                    }
                }
            });
            if self.adding {
                ui.separator();
            }
            match self.sel.and_then(|id| s.steps.iter_mut().find(|x| x.id == id)) {
                None => {
                    ui.label(RichText::new("Click a step to change it. Double-click a step to go to just before it.").color(DIM));
                }
                Some(x) => {
                    let before = (x.tick, x.cmd.clone(), x.skip);
                    let played = x.sent && x.tick <= now;
                    ui.label(RichText::new(names::describe(&x.cmd).1).color(if x.yours { YOURS } else { FG }).strong());
                    if let Stat::Refused(why) = &x.stat {
                        ui.label(RichText::new(format!("The game refused it: {why}")).color(BAD));
                    } else if let Some(why) = &x.ahead {
                        ui.label(RichText::new(format!("Looking ahead, the game would refuse it: {why}")).color(BAD));
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(if x.skip { "Put back" } else { "Skip" }).on_hover_text("Leaves this step out of the plan (to do it yourself with the mouse, or not at all)").clicked() {
                            x.skip = !x.skip;
                        }
                        ui.label(RichText::new("tick").color(DIM));
                        ui.add(egui::DragValue::new(&mut x.tick).speed(5.0).range(2..=self.end - 1));
                        for d in [-500, -50, 50, 500] {
                            if ui.small_button(format!("{d:+}")).clicked() {
                                x.tick = (x.tick + d).clamp(2, self.end - 1);
                            }
                        }
                        let w: Vec<String> = x.cmd.split_whitespace().map(|p| p.to_string()).collect();
                        if w.first().map(|p| p.as_str()) == Some("build") && w.len() >= 4 {
                            if ui.add(egui::Button::new(RichText::new("Place it with the mouse").color(Color32::WHITE)).fill(ACCENT))
                                .on_hover_text("Plays the game again up to just before this step and holds it there, without this building. Put the building down yourself in the game window: this step takes that tile.")
                                .clicked()
                            {
                                x.skip = true;
                                pick = Some((x.id, x.tick));
                            }
                            let (mut bx, mut by): (i64, i64) = (w[2].parse().unwrap_or(0), w[3].parse().unwrap_or(0));
                            ui.label(RichText::new("x").color(DIM));
                            let cx = ui.add(egui::DragValue::new(&mut bx).range(0..=399)).changed();
                            ui.label(RichText::new("y").color(DIM));
                            let cy = ui.add(egui::DragValue::new(&mut by).range(0..=399)).changed();
                            if cx || cy {
                                let mut v = w.clone();
                                v[2] = bx.to_string();
                                v[3] = by.to_string();
                                x.cmd = v.join(" ");
                            }
                            let w: Vec<String> = x.cmd.split_whitespace().map(|p| p.to_string()).collect();
                            let near = w.len() >= 6 && w[4] == "near";
                            if ui.button(if near { "Exact tile only" } else { "Or the nearest free tile" }).on_hover_text("Lets the game put it on the nearest tile it allows, within 12 tiles, when its own tile is taken").clicked() {
                                x.cmd = if near { w[..4].join(" ") } else { format!("{} near 12", w[..4].join(" ")) };
                            }
                        }
                        if matches!(w.first().map(|p| p.as_str()), Some("tax") | Some("rations")) && w.len() >= 2 {
                            let mut v: i64 = w[1].parse().unwrap_or(0);
                            let max = if w[0] == "tax" { 11 } else { 4 };
                            ui.label(RichText::new("level").color(DIM));
                            if ui.add(egui::DragValue::new(&mut v).range(0..=max)).changed() {
                                x.cmd = format!("{} {v}", w[0]);
                            }
                        }
                        if ui.button("Duplicate").on_hover_text("A copy of this step 50 ticks later, to change").clicked() {
                            copy = Some((x.tick + 50, x.cmd.clone()));
                        }
                        if ui.button(RichText::new("Delete").color(BAD)).on_hover_text("Takes this step out of the plan for good (Skip keeps it in the list)").clicked() {
                            delete = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("as the game reads it").color(DIM).small());
                        ui.add(egui::TextEdit::singleline(&mut x.cmd).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace));
                    });
                    if before != (x.tick, x.cmd.clone(), x.skip) {
                        changed = true;
                        resort = before.0 != x.tick;
                        if played || (x.sent && !x.skip) || (x.tick <= now) {
                            stale = Some(before.0.min(x.tick));
                        }
                        if !played && x.sent {
                            // (Given to the game but not yet run: it runs as it was; the change needs a replay.)
                        } else if !x.sent {
                            x.stat = Stat::Waiting;
                        }
                    }
                }
            }
            if let Some((id, tick)) = pick {
                s.pick = Some(id);
                s.note = "put the building down in the game window: this step will take that tile".into();
                s.busy = "playing the game again up to that step...".into();
                let _ = self.tx.send(Cmd::Goto((tick - 25).max(5)));
            }
            let copy_made = copy.is_some();
            if let Some((tick, cmd)) = copy {
                let id = s.next_id;
                s.next_id += 1;
                s.steps.push(Step { id, tick, cmd, yours: true, skip: false, sent: false, stat: Stat::Waiting, ahead: None });
                self.sel = Some(id);
                resort = true;
                if tick <= now + 1 {
                    stale = Some(tick);
                }
            }
            if delete {
                if let Some(id) = self.sel.take() {
                    if let Some(i) = s.steps.iter().position(|x| x.id == id) {
                        if s.steps[i].sent {
                            stale = Some(s.steps[i].tick);
                        }
                        s.steps.remove(i);
                    }
                }
            }
            if changed || delete || copy_made {
                s.ahead_old = true;
            }
            if resort {
                s.steps.sort_by_key(|x| (x.tick, x.id));
            }
            if let Some(t) = stale {
                s.stale_from = Some(s.stale_from.map_or(t, |o| o.min(t)));
            }
        });

        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG).inner_margin(8.0)).show(ctx, |ui| {
            let (n_all, n_bad, n_yours, n_skip) = (
                s.steps.len(),
                s.steps.iter().filter(|x| matches!(x.stat, Stat::Refused(_))).count(),
                s.steps.iter().filter(|x| x.yours).count(),
                s.steps.iter().filter(|x| x.skip).count(),
            );
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{n_all} steps")).color(DIM));
                ui.label(RichText::new(format!("{n_yours} yours")).color(YOURS));
                ui.label(RichText::new(format!("{n_skip} skipped")).color(DIM));
                ui.checkbox(&mut self.only_problems, RichText::new(format!("only refused ({n_bad})")).color(if n_bad > 0 { BAD } else { DIM }));
                ui.checkbox(&mut self.hide_done, "hide played");
                ui.checkbox(&mut self.only_ahead, "will be refused");
                ui.add(egui::TextEdit::singleline(&mut self.find).hint_text("find: granary, tax, 174,340...").desired_width(150.0));
            });
            ui.separator();
            let find = self.find.to_lowercase();
            let now = s.town.tick;
            let rows: Vec<&Step> = s
                .steps
                .iter()
                .filter(|x| x.tick > 1)
                .filter(|x| !self.only_problems || matches!(x.stat, Stat::Refused(_)))
                .filter(|x| !self.only_ahead || x.ahead.is_some())
                .filter(|x| !self.hide_done || !(x.sent && x.tick <= now) || matches!(x.stat, Stat::Refused(_)))
                .filter(|x| find.is_empty() || names::describe(&x.cmd).1.to_lowercase().contains(&find) || x.cmd.contains(&find))
                .collect();
            let row_h = 22.0;
            let mut click: Option<u64> = None;
            let mut jump: Option<(u64, i64)> = None;
            let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
            if let Some(i) = self.show.take().and_then(|id| rows.iter().position(|x| x.id == id)) {
                area = area.vertical_scroll_offset((i as f32 - 4.0).max(0.0) * (row_h + ui.spacing().item_spacing.y));
            } else if self.follow && s.playing {
                if let Some(i) = rows.iter().position(|x| x.tick >= now) {
                    area = area.vertical_scroll_offset((i as f32 - 4.0).max(0.0) * (row_h + ui.spacing().item_spacing.y));
                }
            }
            area.show_rows(ui, row_h, rows.len(), |ui, range| {
                for x in &rows[range] {
                    let is_next = next.is_some_and(|(id, _)| id == x.id);
                    let played = x.sent && x.tick <= now;
                    let (mark, mc) = match (&x.stat, x.skip, played) {
                        (_, true, _) => ("–", DIM),
                        (Stat::Refused(_), _, _) => ("✖", BAD),
                        (Stat::Done, _, _) => ("✔", GOOD),
                        _ if x.ahead.is_some() => ("!", BAD),
                        (_, _, true) => ("·", DIM),
                        _ if is_next => ("▸", ACCENT),
                        _ => (" ", DIM),
                    };
                    let what = names::describe(&x.cmd).1;
                    let c = if x.skip {
                        DIM.gamma_multiply(0.6)
                    } else if matches!(x.stat, Stat::Refused(_)) {
                        BAD
                    } else if x.yours {
                        YOURS
                    } else if played {
                        DIM
                    } else {
                        FG
                    };
                    let mut text = RichText::new(format!("{:>6}  {}{}", commas(x.tick), if x.yours { "you: " } else { "" }, what)).color(c).monospace();
                    if x.skip {
                        text = text.strikethrough();
                    }
                    ui.horizontal(|ui| {
                        ui.set_height(row_h);
                        ui.label(RichText::new(mark).color(mc).strong().monospace());
                        let r = ui.selectable_label(self.sel == Some(x.id), text);
                        if r.double_clicked() {
                            jump = Some((x.id, x.tick));
                        } else if r.clicked() {
                            click = Some(x.id);
                        }
                        if let Stat::Refused(why) = &x.stat {
                            r.on_hover_text(format!("The game refused it: {why}"));
                        } else if let Some(why) = &x.ahead {
                            r.on_hover_text(format!("Looking ahead, the game would refuse it: {why}"));
                        }
                    });
                }
            });
            if let Some(id) = click {
                if let Some(w) = s.steps.iter().find(|x| x.id == id).map(|x| x.cmd.split_whitespace().map(|p| p.to_string()).collect::<Vec<_>>()) {
                    if w.first().map(|p| p.as_str()) == Some("build") && w.len() >= 4 {
                        self.new_x = w[2].parse().unwrap_or(self.new_x);
                        self.new_y = w[3].parse().unwrap_or(self.new_y);
                    }
                }
                self.sel = if self.sel == Some(id) { None } else { Some(id) };
            }
            if let Some((id, tick)) = jump {
                self.sel = Some(id);
                if !busy {
                    s.busy = "going to that step...".into();
                    let _ = self.tx.send(Cmd::Goto((tick - 25).max(5)));
                }
            }
        });
    }
}

fn arg(name: &str) -> Option<String> {
    let a: Vec<String> = std::env::args().collect();
    a.iter().position(|x| x == name).and_then(|i| a.get(i + 1).cloned())
}

fn main() -> eframe::Result<()> {
    let plan = PathBuf::from(std::env::args().nth(1).unwrap_or_default());
    let base: Value = std::fs::read_to_string(&plan).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
    let pid: u32 = arg("--pid").and_then(|p| p.parse().ok()).unwrap_or(0);
    let out = arg("--out").map(PathBuf::from).unwrap_or_else(|| plan.parent().map(|p| p.to_path_buf()).unwrap_or_default());
    let mut steps: Vec<Step> = Vec::new();
    // (A file this editor saved carries every step, the skipped ones too.)
    let list = if base["editor"].is_array() { &base["editor"] } else { &base["steps"] };
    for (i, s) in list.as_array().into_iter().flatten().enumerate() {
        steps.push(Step {
            id: i as u64,
            tick: s["tick"].as_i64().unwrap_or(1),
            cmd: s["cmd"].as_str().unwrap_or("").to_string(),
            yours: s["yours"].as_bool().unwrap_or(false),
            skip: s["skip"].as_bool().unwrap_or(false),
            sent: false,
            stat: Stat::Waiting,
            ahead: None,
        });
    }
    let note = if base.is_null() {
        format!("could not read the plan {}", plan.display())
    } else if pid == 0 {
        "no game window given (--pid N)".to_string()
    } else {
        String::new()
    };
    let end = base["end"]["tick"].as_i64().unwrap_or(24_000);
    // His plan names exact tiles, chosen for his own town. Once you change anything, the town differs
    // (other buildings in the way, a tree not yet cut), so each of his builds may also go on the
    // nearest tile the game allows when its own is taken: a granary further, as it must touch
    // another. Where its own tile is free nothing changes: his unedited game plays the same.
    // (--exact: tiles as written.)
    if !std::env::args().any(|a| a == "--exact") {
        for x in steps.iter_mut().filter(|x| x.tick > 50) {
            let w: Vec<&str> = x.cmd.split_whitespace().collect();
            if w.len() == 4 && w[0] == "build" {
                x.cmd = format!("{} near {}", x.cmd, if w[1] == "80" { 30 } else { 12 });
            }
        }
    }
    let st = Arc::new(Mutex::new(St {
        next_id: steps.len() as u64,
        steps,
        town: Town::default(),
        paused: false,
        playing: false,
        started: false,
        busy: String::new(),
        note,
        speed: 40,
        stale_from: None,
        saved: String::new(),
        pick: None,
        ahead: None,
        ahead_busy: false,
        ahead_old: false,
        // (With a second window, the plan as opened is looked ahead at once.)
        want_ahead: true,
    }));
    let (tx, rx) = channel();
    let game = Game {
        pid,
        raw: base["raw"].as_str().unwrap_or("").to_string(),
        seed: base["seed"].as_i64().unwrap_or(0),
        end,
        base: base.clone(),
        plan: plan.clone(),
        out,
    };
    let base_score: Option<f64> = base["title"].as_str().and_then(|t| t.split("score ").nth(1)).and_then(|t| t.split(' ').next()).and_then(|t| t.parse().ok());
    let title = format!("Plan editor: {}", plan.file_name().and_then(|n| n.to_str()).unwrap_or("plan"));
    let viewport = egui::ViewportBuilder::default().with_title(title).with_inner_size([470.0, 900.0]).with_min_inner_size([380.0, 400.0]).with_always_on_top();
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    let st2 = st.clone();
    eframe::run_native(
        "shc-editor",
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            let mut v = egui::Visuals::dark();
            v.panel_fill = BG;
            v.override_text_color = Some(FG);
            cc.egui_ctx.set_visuals(v);
            let engine = Engine {
                g: game,
                st: st2.clone(),
                rx,
                wake: Box::new(move || ctx.request_repaint()),
                target: None,
                results_from: 0,
                seen: HashSet::new(),
                place: HashMap::new(),
                last_slow: Instant::now(),
                fed_to: 0,
                dump: arg("--dump").map(PathBuf::from),
                // (Not from 0: the game may still hold the results of an earlier session's go.)
                shadow: arg("--shadow").and_then(|p| p.parse().ok()),
                ctx: cc.egui_ctx.clone(),
                gen: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
            };
            // (For checking without a person: --goto T, --play-to T, --skip-tick T.)
            if let Some(t) = arg("--skip-tick").and_then(|t| t.parse::<i64>().ok()) {
                for x in st2.lock().unwrap().steps.iter_mut().filter(|x| x.tick == t) {
                    x.skip = true;
                }
            }
            if let Some(t) = arg("--goto").and_then(|t| t.parse().ok()) {
                let _ = tx.send(Cmd::Goto(t));
            }
            if let Some(t) = arg("--play-to").and_then(|t| t.parse().ok()) {
                if let Some(v) = arg("--speed").and_then(|t| t.parse().ok()) {
                    st2.lock().unwrap().speed = v;
                }
                let _ = tx.send(Cmd::Play(Some(t)));
            }
            if pid != 0 {
                std::thread::spawn(move || engine.run());
            }
            Ok(Box::new(App { st: st2, tx, end, pid, sel: None, only_problems: false, hide_done: false, follow: true, find: String::new(), placed: false, at: None, fetched: None, base_score, show: None, only_ahead: false, seek: None, adding: false, new_tick: 100, new_kind: 0, new_type: 54, new_x: 200, new_y: 320, new_near: true, new_level: 4, new_good: "wood".into(), new_lots: 1, new_raw: String::new() }))
        }),
    )
}
