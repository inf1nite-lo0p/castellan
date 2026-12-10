//! What the console shows of the games, gathered off the interface thread (from the manager), and
//! playing a replay in a game window of its own.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

use crate::man;
use crate::names::{RATIONS, TAX};
use crate::score::Scale;
use crate::story::Play;

pub const END: i64 = 24_000;
/// Whether a cursor at the window's edge scrolls the map: two bytes of the game's code (1.1).
const EDGE_AT: u32 = 0x467BE8;
const EDGE_ON: (i64, i64) = (0x7F, 0x06);
const EDGE_OFF: (i64, i64) = (0xEB, 0x38);

/// The run a game window plays for, from its role ("training RUN"); None: no run's.
pub fn run_of_role(role: Option<&String>) -> Option<&str> {
    role.filter(|r| r.starts_with("training ")).and_then(|r| r.split_whitespace().nth(1))
}

/// A live game's score on its scale: the one place a score is worked out while a game is played.
/// `answers`: the agent's answers to the scale's live commands, by command. Err: why there is none
/// yet (the tile then shows the parts and says the score comes at the end).
pub fn live_score(scale: &Scale, c: &Cam, answers: &HashMap<String, Value>) -> Result<f64, String> {
    scale.live_score(&|k| match k {
        "gold" => Some(c.gold as f64),
        "people" => Some(c.people as f64),
        "housing" => Some(c.housing as f64),
        "tick" => Some(c.tick as f64),
        _ => {
            let (cmd, path) = k.split_once('.')?;
            let a = answers.get(cmd).filter(|a| a["ok"].as_bool() == Some(true))?;
            crate::score::at(a, path)?.as_f64()
        }
    })
}

pub use crate::names::commas;

#[derive(Clone, Default)]
pub struct Cam {
    pub core: i64,
    /// Playing a game now (else `note` says where it is).
    pub playing: bool,
    pub note: String,
    pub tick: i64,
    pub gold: i64,
    pub people: i64,
    pub housing: i64,
    pub popularity: Option<(i64, i64)>,
    pub detail: String,
    /// Its score on its run's scale (your game's for a window of no run), when it can be worked out
    /// while playing; else `score_note` says why.
    pub score: Option<f64>,
    pub score_note: String,
    pub scale: Arc<Scale>,
}

#[derive(Default, Clone)]
pub struct Shared {
    pub manager_up: bool,
    pub cams: HashMap<u32, Cam>,
    pub roles: HashMap<u32, String>,
    pub replay_pid: Option<u32>,
    pub replay_note: String,
    pub busy: bool,
}

pub type Handle = Arc<Mutex<Shared>>;

fn cam_of(g: &Value, state: Option<&Value>, pop: Option<&Value>, peek: Option<&Value>) -> Cam {
    let mut c = Cam { core: g["core"].as_i64().unwrap_or(-1), ..Default::default() };
    fn ok(v: Option<&Value>) -> Option<&Value> {
        v.filter(|v| v["ok"].as_bool() == Some(true))
    }
    let in_game = g["game_mode"].as_i64() == Some(3) && g["at_menu"].as_bool() != Some(true) && g["screen"].as_i64() == Some(14);
    let Some(s) = ok(state).filter(|_| in_game) else {
        c.note = match g["screen"].as_i64() {
            Some(41) => "main menu".into(),
            Some(29) => "end of game".into(),
            _ => "between games".into(),
        };
        return c;
    };
    c.playing = true;
    c.tick = s["tick"].as_i64().unwrap_or(0);
    c.gold = s["gold"].as_i64().unwrap_or(0);
    c.people = s["people"].as_i64().unwrap_or(0);
    c.housing = s["housing"].as_i64().unwrap_or(0);
    if let (Some(p), Some(k)) = (ok(pop), ok(peek)) {
        c.popularity = Some((k["values"][0].as_i64().unwrap_or(0) / 100, p["total"].as_i64().unwrap_or(0)));
    }
    let st = &s["stock"];
    let n = |k: &str| st[k].as_i64().unwrap_or(0);
    let tax = s["tax"].as_i64().unwrap_or(3);
    let rations = s["rations"].as_i64().unwrap_or(-1);
    let mut d = vec![
        format!("tax {}", TAX.get(tax as usize).copied().unwrap_or("?")),
        format!("rations {}", RATIONS.get(rations as usize).copied().unwrap_or("?")),
        format!("food {}", n("bread") + n("cheese") + n("meat") + n("apples")),
        format!("wood {}", n("wood")),
        format!("stone {}", n("stone")),
    ];
    for k in ["iron", "pitch", "wheat", "flour", "hops", "ale"] {
        if n(k) > 0 {
            d.push(format!("{k} {}", n(k)));
        }
    }
    if let Some(p) = ok(pop) {
        let (good, bad) = (p["good_things"].as_i64().unwrap_or(0), p["bad_things"].as_i64().unwrap_or(0));
        if good > 0 || bad > 0 {
            d.push(format!("good/bad things {good}/{bad}"));
        }
    }
    c.detail = d.join("   ");
    c
}

/// Keep `shared` up to date until the program ends. `edge_off`: no edge scrolling in the games.
pub fn poll(shared: Handle, edge_off: Arc<AtomicBool>, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let mut edge_done: HashMap<u32, (i64, i64)> = HashMap::new();
        loop {
            // The games.
            let roles = man::roles();
            let up = man::up();
            let mut cams = HashMap::new();
            if let Some(g) = man::send(&["games".to_string()], Duration::from_secs(8)).and_then(|mut v| v.pop()) {
                let games: Vec<Value> = g["games"].as_array().cloned().unwrap_or_default();
                let live: Vec<&Value> = games.iter().filter(|g| g["running"].as_bool() == Some(true)).collect();
                let mut cmds = Vec::new();
                // Each game: state, popularity, a peek, then the commands its run's live score reads.
                let mut asks: Vec<(usize, Arc<Scale>, Vec<String>)> = Vec::new();
                for g in &live {
                    let p = g["pid"].as_i64().unwrap_or(0);
                    let scale = crate::score::of_run(run_of_role(roles.get(&(p as u32))).unwrap_or(""));
                    let extra: Vec<String> = scale.live.as_ref().map(|l| l.cmds.clone()).unwrap_or_default();
                    asks.push((cmds.len(), scale, extra.clone()));
                    cmds.extend([format!("agent {p} state"), format!("agent {p} popularity"), format!("agent {p} peek i32 0xD64384")]);
                    cmds.extend(extra.iter().map(|c| format!("agent {p} {c}")));
                }
                let rs = if cmds.is_empty() { Vec::new() } else { man::send(&cmds, Duration::from_secs(12)).unwrap_or_default() };
                for (g, (at, scale, extra)) in live.iter().zip(asks) {
                    let pid = g["pid"].as_i64().unwrap_or(0) as u32;
                    let mut cam = cam_of(g, rs.get(at), rs.get(at + 1), rs.get(at + 2));
                    let answers: HashMap<String, Value> = extra.iter().enumerate().filter_map(|(k, c)| Some((c.clone(), rs.get(at + 3 + k)?.clone()))).collect();
                    if cam.playing {
                        match live_score(&scale, &cam, &answers) {
                            Ok(v) => cam.score = Some(v),
                            Err(why) => cam.score_note = why,
                        }
                    }
                    cam.scale = scale;
                    cams.insert(pid, cam);
                }
                // Edge scrolling, in the games the console shows (never in a replay's own window).
                let want = if edge_off.load(Ordering::Relaxed) { EDGE_OFF } else { EDGE_ON };
                edge_done.retain(|p, _| cams.contains_key(p));
                for &pid in cams.keys() {
                    if roles.get(&pid).is_some_and(|r| r.starts_with("replay")) || edge_done.get(&pid) == Some(&want) {
                        continue;
                    }
                    if let Ok(r) = man::call(&format!("agent {pid} peek u8 {EDGE_AT} {}", EDGE_AT + 1), Duration::from_secs(3)) {
                        let now = (r["values"][0].as_i64().unwrap_or(-1), r["values"][1].as_i64().unwrap_or(-1));
                        if now == want {
                            edge_done.insert(pid, want);
                        } else if now == EDGE_ON || now == EDGE_OFF {
                            // Only ever swap the two known byte pairs.
                            let _ = man::send(
                                &[format!("agent {pid} poke u8 {EDGE_AT} {}", want.0), format!("agent {pid} poke u8 {} {}", EDGE_AT + 1, want.1)],
                                Duration::from_secs(3),
                            );
                        }
                    }
                }
            }
            // A replay window an earlier console opened is this console's to stop; marks of windows that
            // are gone are cleared.
            if !cams.is_empty() {
                for (pid, role) in &roles {
                    if role.starts_with("replay") && !cams.contains_key(pid) && shared.lock().unwrap().replay_pid != Some(*pid) {
                        man::set_role(*pid, None);
                    }
                }
                let mut s = shared.lock().unwrap();
                if s.replay_pid.is_none() && !s.busy {
                    s.replay_pid = roles.iter().find(|(p, r)| r.starts_with("replay") && cams.contains_key(p)).map(|(p, _)| *p);
                }
            }
            {
                let mut s = shared.lock().unwrap();
                s.manager_up = up;
                s.cams = cams;
                s.roles = roles;
            }
            wake();
            std::thread::sleep(Duration::from_millis(1000));
        }
    });
}

/// Put edge scrolling back on in every game (the console is closing).
pub fn restore_edges(shared: &Handle) {
    let pids: Vec<u32> = shared.lock().unwrap().cams.keys().copied().collect();
    let cmds: Vec<String> = pids
        .iter()
        .flat_map(|p| [format!("agent {p} poke u8 {EDGE_AT} {}", EDGE_ON.0), format!("agent {p} poke u8 {} {}", EDGE_AT + 1, EDGE_ON.1)])
        .collect();
    if !cmds.is_empty() {
        let _ = man::send(&cmds, Duration::from_secs(3));
    }
}

fn say(shared: &Handle, text: impl Into<String>) {
    shared.lock().unwrap().replay_note = text.into();
}

/// Play a replay in a game window of its own (opened here, closed by `stop`), at `speed`.
pub fn play(shared: Handle, r: Play, speed: i64, wake: impl Fn() + Send + 'static, front: impl Fn(u32) + Send + 'static) {
    {
        let mut s = shared.lock().unwrap();
        if s.busy {
            return;
        }
        s.busy = true;
        s.replay_note = "reading the replay...".into();
    }
    std::thread::spawn(move || {
        let run = || -> Result<String, String> {
            let long = Duration::from_secs(240);
            let raw = r.raw.as_str();
            let games = man::call("games", Duration::from_secs(15))?;
            let alive: Vec<u32> = games["games"].as_array().map(|a| a.iter().filter_map(|g| g["pid"].as_u64().map(|p| p as u32)).collect()).unwrap_or_default();
            let mut pid = shared.lock().unwrap().replay_pid.filter(|p| alive.contains(p));
            if pid.is_none() {
                say(&shared, "opening a game window for the replay...");
                wake();
                let out = man::call("launch 1 watch", long)?;
                let new = &out["launched"][0];
                let p = new["pid"].as_u64().ok_or("the manager did not say which game it opened")? as u32;
                shared.lock().unwrap().replay_pid = Some(p);
                if new["menu"].as_bool() != Some(true) {
                    let _ = man::call(&format!("kill {p}"), Duration::from_secs(60));
                    shared.lock().unwrap().replay_pid = None;
                    return Err("the new game window did not reach the main menu; try again".into());
                }
                pid = Some(p);
            }
            let pid = pid.expect("set above");
            let title = r.title.as_str();
            man::set_role(pid, Some(&format!("replay {}", title.chars().take(60).collect::<String>())));
            say(&shared, "setting up the game...");
            wake();
            let agent = |cmd: &str| man::call(&format!("agent {pid} {cmd}"), Duration::from_secs(180));
            agent("quit")?;
            agent("lobby")?;
            if agent(&format!("setup raw {raw}"))?["raw"].as_str() != Some(raw) {
                return Err("the replay's game settings did not load".into());
            }
            agent(&format!("seed {}", r.seed))?;
            agent("plan clear")?;
            let end = r.end;
            let mut plan = vec![format!("at 1 speed {speed}")];
            plan.extend(r.cmds.iter().cloned());
            plan.push(format!("at {end} snapshot"));
            plan.push(format!("at {} speed 20", end + 1));
            for part in plan.chunks(200) {
                let cmds: Vec<String> = part.iter().map(|c| format!("agent {pid} {c}")).collect();
                let out = man::send(&cmds, Duration::from_secs(180)).ok_or("no answer from the game manager")?;
                for (c, o) in part.iter().zip(&out) {
                    if o["ok"].as_bool() != Some(true) {
                        return Err(format!("cannot plan {c:?}: {}", o["error"].as_str().unwrap_or("?")));
                    }
                }
            }
            // The window is the user's to look around in: edge scrolling on, the game's own frame rate.
            let _ = man::send(
                &[format!("agent {pid} poke u8 {EDGE_AT} {}", EDGE_ON.0), format!("agent {pid} poke u8 {} {}", EDGE_AT + 1, EDGE_ON.1)],
                Duration::from_secs(5),
            );
            agent("restart nowait")?;
            front(pid);
            Ok(format!(
                "playing in its own window (game {pid}) at speed {speed}, from {}; it should end with {} gold, {} people",
                r.from,
                commas(r.gold),
                r.people
            ))
        };
        let note = run().unwrap_or_else(|e| format!("could not play: {e}"));
        {
            let mut s = shared.lock().unwrap();
            s.replay_note = note;
            s.busy = false;
        }
        wake();
    });
}

/// Close the replay's window.
pub fn stop(shared: Handle, wake: impl Fn() + Send + 'static) {
    let Some(pid) = shared.lock().unwrap().replay_pid.take() else { return };
    say(&shared, "stopped: the replay's window is closed");
    std::thread::spawn(move || {
        man::set_role(pid, None);
        let _ = man::call(&format!("kill {pid}"), Duration::from_secs(60));
        wake();
    });
}
