//! What the wall shows, gathered off the interface thread: the games' state (from the manager),
//! the replay files, and playing a replay in a game window of its own.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::man;

pub const END: i64 = 24_000;
const HUMAN_GOLD: f64 = 13_017.0;
/// People past this add nothing to the score: from there only gold counts (the human had 304).
const PEOPLE_ENOUGH: f64 = 300.0;
const TAX: [&str; 12] = ["bribe 3", "bribe 2", "bribe 1", "none", "1", "2", "3", "4", "5", "6", "7", "8"];
const RATIONS: [&str; 5] = ["none", "half", "normal", "extra", "double"];
/// Whether a cursor at the window's edge scrolls the map: two bytes of the game's code (1.1).
const EDGE_AT: u32 = 0x467BE8;
const EDGE_ON: (i64, i64) = (0x7F, 0x06);
const EDGE_OFF: (i64, i64) = (0xEB, 0x38);

/// The trainer's score: gold as a share of the human reference game's and people as a share of
/// 300, multiplied; 100 is the human's game.
pub fn score(gold: i64, people: i64) -> f64 {
    100.0 * ((gold.max(0) as f64 / HUMAN_GOLD) * ((people.max(0) as f64).min(PEOPLE_ENOUGH) / PEOPLE_ENOUGH)).sqrt()
}

pub fn commas(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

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
    pub score: f64,
}

#[derive(Clone)]
pub struct Replay {
    pub path: PathBuf,
    pub file: String,
    pub title: String,
    pub gold: i64,
    pub people: i64,
    pub score: f64,
    pub modified: SystemTime,
    /// "record" (a milestone the trainer kept), "best" (its latest best), "human" or "other".
    pub kind: &'static str,
}

#[derive(Default, Clone)]
pub struct Shared {
    pub manager_up: bool,
    pub cams: HashMap<u32, Cam>,
    pub roles: HashMap<u32, String>,
    pub replays: Vec<Replay>,
    pub replay_pid: Option<u32>,
    pub replay_note: String,
    pub busy: bool,
}

pub type Handle = Arc<Mutex<Shared>>;

pub fn replays_dir() -> PathBuf {
    if let Ok(p) = std::env::var("SHC_REPLAYS") {
        return p.into();
    }
    let mut at = std::env::current_exe().ok();
    while let Some(p) = at {
        if p.join("replays").is_dir() {
            return p.join("replays");
        }
        at = p.parent().map(|p| p.to_path_buf());
    }
    "replays".into()
}

fn read_replay(path: &PathBuf, modified: SystemTime) -> Option<Replay> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let file = path.file_name()?.to_string_lossy().to_string();
    let (gold, people) = (v["end"]["gold"].as_i64().unwrap_or(0), v["end"]["people"].as_i64().unwrap_or(0));
    let kind = if file.starts_with("bot-") {
        "best"
    } else if file.starts_with("play") {
        "human"
    } else if file.contains("-g") {
        "record"
    } else {
        "other"
    };
    Some(Replay {
        title: v["title"].as_str().map(str::to_string).unwrap_or_else(|| file.trim_end_matches(".json").to_string()),
        path: path.clone(),
        file,
        gold,
        people,
        score: score(gold, people),
        modified,
        kind,
    })
}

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
    c.score = score(c.gold, c.people);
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
        let dir = replays_dir();
        let mut seen: HashMap<PathBuf, (SystemTime, Option<Replay>)> = HashMap::new();
        let mut edge_done: HashMap<u32, (i64, i64)> = HashMap::new();
        let mut round = 0u32;
        loop {
            // The replay files (only the changed ones are read again).
            if round % 3 == 0 {
                let mut list = Vec::new();
                if let Ok(rd) = std::fs::read_dir(&dir) {
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.extension().and_then(|x| x.to_str()) != Some("json") {
                            continue;
                        }
                        let Ok(m) = e.metadata().and_then(|m| m.modified()) else { continue };
                        let fresh = seen.get(&p).is_none_or(|(t, _)| *t != m);
                        if fresh {
                            seen.insert(p.clone(), (m, read_replay(&p, m)));
                        }
                        if let Some((_, Some(r))) = seen.get(&p) {
                            list.push(r.clone());
                        }
                    }
                }
                shared.lock().unwrap().replays = list;
            }
            round += 1;
            // The games.
            let roles = man::roles();
            let up = man::up();
            let mut cams = HashMap::new();
            if let Some(g) = man::send(&["games".to_string()], Duration::from_secs(8)).and_then(|mut v| v.pop()) {
                let games: Vec<Value> = g["games"].as_array().cloned().unwrap_or_default();
                let live: Vec<&Value> = games.iter().filter(|g| g["running"].as_bool() == Some(true)).collect();
                let mut cmds = Vec::new();
                for g in &live {
                    let p = g["pid"].as_i64().unwrap_or(0);
                    cmds.extend([format!("agent {p} state"), format!("agent {p} popularity"), format!("agent {p} peek i32 0xD64384")]);
                }
                let rs = if cmds.is_empty() { Vec::new() } else { man::send(&cmds, Duration::from_secs(12)).unwrap_or_default() };
                for (i, g) in live.iter().enumerate() {
                    let pid = g["pid"].as_i64().unwrap_or(0) as u32;
                    cams.insert(pid, cam_of(g, rs.get(3 * i), rs.get(3 * i + 1), rs.get(3 * i + 2)));
                }
                // Edge scrolling, in the games the wall shows (never in a replay's own window).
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
            // A replay window an earlier wall opened is this wall's to stop; marks of windows that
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

/// Put edge scrolling back on in every game (the wall is closing).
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
pub fn play(shared: Handle, path: PathBuf, speed: i64, wake: impl Fn() + Send + 'static, front: impl Fn(u32) + Send + 'static) {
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
            let r: Value = serde_json::from_str(&std::fs::read_to_string(&path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let raw = r["raw"].as_str().ok_or("the replay has no game settings")?;
            let games = man::call("games", Duration::from_secs(15))?;
            let alive: Vec<u32> = games["games"].as_array().map(|a| a.iter().filter_map(|g| g["pid"].as_u64().map(|p| p as u32)).collect()).unwrap_or_default();
            let mut pid = shared.lock().unwrap().replay_pid.filter(|p| alive.contains(p));
            if pid.is_none() {
                say(&shared, "opening a game window for the replay...");
                wake();
                let out = man::call("launch 1", long)?;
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
            let title = r["title"].as_str().unwrap_or("replay");
            man::set_role(pid, Some(&format!("replay {}", title.chars().take(60).collect::<String>())));
            say(&shared, "setting up the game...");
            wake();
            let agent = |cmd: &str| man::call(&format!("agent {pid} {cmd}"), Duration::from_secs(180));
            agent("quit")?;
            agent("lobby")?;
            if agent(&format!("setup raw {raw}"))?["raw"].as_str() != Some(raw) {
                return Err("the replay's game settings did not load".into());
            }
            agent(&format!("seed {}", r["seed"].as_i64().unwrap_or(0)))?;
            agent("plan clear")?;
            let end = r["end"]["tick"].as_i64().unwrap_or(END);
            let mut plan = vec![format!("at 1 speed {speed}")];
            for s in r["steps"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
                plan.push(format!("at {} {}", s["tick"].as_i64().unwrap_or(0), s["cmd"].as_str().unwrap_or("")));
            }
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
                "playing in its own window (game {pid}) at speed {speed}; it should end with {} gold, {} people",
                commas(r["end"]["gold"].as_i64().unwrap_or(0)),
                r["end"]["people"].as_i64().unwrap_or(0)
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
