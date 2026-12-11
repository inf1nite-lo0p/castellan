//! A game told in words: what the plan did and when, the town at checkpoints, the goods and the
//! buildings, read from whichever record of the game there is:
//!
//! * a replay file (`replays/*.json`, format 1: the steps that ran, the town at checkpoints);
//! * a game from a training run's log (`runs/train/NAME/games.jsonl`: the plan itself, the tick
//!   each lane step ran on, the steps the game refused, and in newer runs the goods ledger and
//!   what each building's workers did);
//! * a benchmark record (`runs/bot/*.json`: every command with the game's reply, and the town at
//!   the scoring ticks).
//!
//! A log game with a saved replay gets both (`merge`). Older records lack the newer parts: the
//! story says what is missing instead of guessing it.

use crate::local::RunFile;
use serde_json::Value;

use crate::names::{self, commas, describe, Act, MONTH};

pub const END: i64 = 24_000;
/// Ticks a lane step could wait before the agent of econ1 and econ2 dropped it (schedule.rs
/// PATIENCE); a wait that ended just past it gave up, it did not come true. Agents from
/// e12b3a6 on hold a wait until it is true.
const PATIENCE: i64 = 4000;
/// The trainer's lanes (genome.LANES): a plan's lanes past this are not played.
const LANES: usize = 8;
/// The game rules every benchmark game starts with (bench.RULES), when no replay of the run says.
const RULES: [&str; 2] = ["norush 24000", "families off"];
/// The trainer's ledger columns (diagnose.LEDGER_COLS).
pub const LEDGER_COLS: [&str; 7] = ["start", "made", "bought", "sold", "built", "used", "refunded"];
/// The trainer's works columns (diagnose.WORKS_COLS), in the order the log keeps them.
const WORKS_COLS: [&str; 14] =
    ["kind", "x", "y", "looks", "walking", "waiting", "tiles", "delivered", "trips", "first", "last", "good", "taken", "input"];

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Ran,
    /// The game refused it; the reason when the record has one.
    Failed(Option<String>),
    /// Its lane never got to it. `first`: the step that held the lane up (the rest wait behind it).
    NotReached { first: bool },
    /// The record does not say whether it worked (a timed step in a log without a replay).
    Unknown,
}

#[derive(Clone, Debug)]
pub struct Event {
    /// When it ran (a wait: when it came true).
    pub tick: Option<i64>,
    /// A wait: when its turn came.
    pub from: Option<i64>,
    /// The plan's lane, or None for a step on an exact tick (or a recorded game's command).
    pub lane: Option<usize>,
    pub act: Act,
    pub text: String,
    pub cmd: String,
    pub status: Status,
}

#[derive(Clone, Debug, Default)]
pub struct Check {
    pub tick: i64,
    pub gold: Option<i64>,
    pub people: Option<i64>,
    pub housing: Option<i64>,
    pub work_speed: Option<i64>,
    /// Popularity and its factors, when recorded.
    pub popularity: Vec<(String, i64)>,
    /// Goods in store (non-zero), when recorded.
    pub stock: Vec<(String, i64)>,
}

#[derive(Clone, Debug)]
pub struct Ledger {
    pub good: String,
    /// LEDGER_COLS.
    pub v: [i64; 7],
}

#[derive(Clone, Debug, Default)]
pub struct Works {
    pub kind: i64,
    pub x: i64,
    pub y: i64,
    pub looks: i64,
    pub walking: i64,
    pub waiting: i64,
    pub delivered: i64,
    pub trips: i64,
    pub first: i64,
    pub last: i64,
    pub good: String,
    pub taken: i64,
    pub input: String,
}

impl Works {
    /// Share of the samples that found its workers walking / waiting.
    pub fn walking_share(&self) -> Option<f64> {
        (self.looks > 0).then(|| self.walking as f64 / self.looks as f64)
    }
    pub fn waiting_share(&self) -> Option<f64> {
        (self.looks > 0).then(|| self.waiting as f64 / self.looks as f64)
    }
}

/// What it takes to play the game again in a game window.
#[derive(Clone, Debug)]
pub struct Play {
    pub title: String,
    pub raw: String,
    pub seed: i64,
    pub end: i64,
    pub gold: i64,
    pub people: i64,
    /// Plan commands for the agent (`at T ...`, `queue #L ...`, `rule ...`), in order.
    pub cmds: Vec<String>,
    /// How faithful a play is: "the recorded steps" or "the plan (lanes), not a recorded trace".
    pub from: &'static str,
}

#[derive(Clone, Debug, Default)]
pub struct Story {
    /// The game's tax table from the record ([level, popularity, gold per 10 people]), when it has one.
    pub taxes: Option<Vec<[i64; 3]>>,
    /// What each tax setting brought in (rl.taxed): [tick it was set, level, gold, counts]; the
    /// first row is the stretch before his first tax move. Empty: the game's log does not have it.
    pub taxed: Vec<[i64; 4]>,
    pub title: String,
    pub source: String,
    pub run: Option<String>,
    pub game: Option<i64>,
    pub gold: i64,
    pub people: i64,
    pub peak: Option<i64>,
    pub end_tick: i64,
    pub stock: Vec<(String, i64)>,
    pub events: Vec<Event>,
    pub rules: Vec<String>,
    pub checks: Vec<Check>,
    /// Every recorded town reading (tick, gold, people), for the curve.
    pub curve: Vec<[i64; 3]>,
    pub ledger: Vec<Ledger>,
    pub works: Vec<Works>,
    pub facts: Vec<(String, String)>,
    pub notes: Vec<String>,
    /// The plan as written (lanes, timed steps, rules), one line each.
    pub plan: Vec<String>,
    pub play: Option<Play>,
    pub parent: Option<i64>,
    /// The scale its run counts by (your game's, for a game of no run).
    pub scale: std::sync::Arc<crate::score::Scale>,
    /// Its score on that scale: its log line's own (None: not known).
    pub score: Option<f64>,
    /// The run's parts of it, in the run's order: (label, value).
    pub parts: Vec<(String, String)>,
    /// A practice game (a branch of one of his games): `parent` is the game it was played from.
    pub practice: bool,
    /// A practice game's forced move, the move he had drawn there, and the tick (all in words).
    pub forced: Option<(String, String, Option<i64>)>,
}

fn i(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))
}

fn s(v: &Value) -> String {
    match v {
        Value::String(t) => t.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn stock_of(v: &Value) -> Vec<(String, i64)> {
    let mut out: Vec<(String, i64)> = v
        .as_object()
        .map(|m| m.iter().filter_map(|(k, n)| i(n).filter(|n| *n != 0 && k != "gold").map(|n| (k.clone(), n))).collect())
        .unwrap_or_default();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

/// A plan step as the agent's command (genome.command).
pub fn step_command(step: &Value) -> Option<String> {
    let a = step.as_array()?;
    let n = |k: usize| a.get(k).map(s).unwrap_or_default();
    Some(match a.first()?.as_str()? {
        "build" => format!("build {} {} {}", n(1), n(2), n(3)),
        "tax" => format!("tax {}", n(1)),
        "rations" => format!("rations {}", n(1)),
        "market" => format!("market {} {} {}", n(1), n(2), n(3)),
        "sleep" => {
            let on = a.get(2).is_some_and(|v| v.as_bool().unwrap_or(false) || i(v).unwrap_or(0) != 0);
            format!("sleep {} {}", n(1), if on { "on" } else { "off" })
        }
        // His newer moves (genome.command): the placement settings change nothing in a replay (a
        // build carries the tile it took) but are sent as he made them; a delete and a workshop's
        // product do change the town.
        "gap" => format!("gap {}", n(1)),
        "side" | "reach" => format!("{} {}", n(0), n(1)),
        "deleteof" => format!("deleteof {} {}", n(1), n(2)),
        "make" => format!("make {} {}", n(1), n(2)),
        "delete" => format!("commandat {} {} {} 29 0 50 0", n(1), n(2), n(3)),
        "choose" => format!("commandat {} {} {} 33 0 {} 0", n(1), n(2), n(3), n(4)),
        "wait" if a.len() > 3 => format!("wait {} {} {}", n(1), n(3), n(2)),
        "wait" => format!("wait {} {}", n(1), n(2)),
        _ => return None,
    })
}

/// A plan rule as the agent's command (genome.rule_command).
fn rule_command(k: usize, rule: &Value) -> String {
    let w = rule["when"].as_array().cloned().unwrap_or_default();
    let part = |j: usize| w.get(j).map(s).unwrap_or_default();
    let when = if w.len() > 2 && !part(2).is_empty() { format!("{} {} {}", part(0), part(2), part(1)) } else { format!("{} {}", part(0), part(1)) };
    let times = i(&rule["times"]).map(|t| format!(" times {t}")).unwrap_or_default();
    let every = i(&rule["every"]).unwrap_or(0);
    let doing: Vec<String> = rule["do"].as_array().map(|d| d.iter().filter_map(step_command).collect()).unwrap_or_default();
    format!("rule #{k} every {every}{times} when {when} do {}", doing.join(" ; "))
}

/// A plan rule in words.
fn rule_text(rule: &Value) -> String {
    let w = rule["when"].as_array().cloned().unwrap_or_default();
    let what = w.first().map(s).unwrap_or_default();
    let n = w.get(1).and_then(i).unwrap_or(0);
    let mode = w.get(2).map(s).unwrap_or_default();
    let cond = names::wait_text(&what, n, &mode);
    let cond = cond.strip_prefix("until ").unwrap_or(&cond);
    let every = i(&rule["every"]).unwrap_or(0);
    let times = i(&rule["times"]).map(|t| format!(", at most {t} times")).unwrap_or_default();
    let doing: Vec<String> = rule["do"].as_array().map(|d| d.iter().filter_map(step_command).map(|c| describe(&c).1).collect()).unwrap_or_default();
    format!("Whenever {cond} (at most every {} ticks{times}): {}", commas(every), doing.join("; "))
}

/// The plan as agent commands, as the trainer sends them (genome.commands).
pub fn genome_commands(genome: &Value) -> Vec<String> {
    let mut out = vec!["at 1 tax 3".to_string()];
    for (k, lane) in genome["lanes"].as_array().map(|l| l.as_slice()).unwrap_or(&[]).iter().take(LANES).enumerate() {
        for st in lane.as_array().map(|l| l.as_slice()).unwrap_or(&[]) {
            if let Some(c) = step_command(st) {
                out.push(format!("queue #{k} {c}"));
            }
        }
    }
    let mut timed: Vec<(i64, &Value)> = genome["timed"].as_array().map(|t| t.iter().filter_map(|e| Some((i(&e[0])?, &e[1]))).collect()).unwrap_or_default();
    timed.sort_by_key(|t| t.0);
    for (t, st) in timed {
        if st[0].as_str() == Some("wait") {
            continue;
        }
        if let Some(c) = step_command(st) {
            out.push(format!("at {t} {c}"));
        }
    }
    for (k, r) in genome["rules"].as_array().map(|r| r.as_slice()).unwrap_or(&[]).iter().enumerate() {
        out.push(rule_command(k, r));
    }
    out
}

fn event(tick: Option<i64>, lane: Option<usize>, cmd: &str, status: Status) -> Event {
    let (act, text) = describe(cmd);
    Event { tick, from: None, lane, act, text, cmd: cmd.to_string(), status }
}

fn sort_events(events: &mut [Event]) {
    // Ran steps by tick (lane order within a tick), then the ones never reached, lane by lane.
    events.sort_by_key(|e| (e.tick.is_none(), e.tick.unwrap_or(0), e.lane.map(|l| l as i64).unwrap_or(-1)));
}

/// Readings at most every 2,400 ticks from a dense curve (a human game records the town often).
fn sparse(curve: &[[i64; 3]]) -> Vec<Check> {
    let mut out: Vec<Check> = Vec::new();
    let mut next = 0;
    for (k, p) in curve.iter().enumerate() {
        if p[0] >= next || k + 1 == curve.len() {
            if out.last().is_some_and(|c| c.tick == p[0]) {
                continue;
            }
            out.push(Check { tick: p[0], gold: Some(p[1]), people: Some(p[2]), ..Default::default() });
            next = (p[0] / 2400 + 1) * 2400;
        }
    }
    out
}

/// A replay file (format 1).
pub fn from_replay(v: &Value, source: &str) -> Story {
    let mut st = Story { source: source.to_string(), ..Default::default() };
    st.title = v["title"].as_str().map(str::to_string).unwrap_or_else(|| stem(source));
    st.gold = i(&v["end"]["gold"]).unwrap_or(0);
    st.people = i(&v["end"]["people"]).unwrap_or(0);
    st.end_tick = i(&v["end"]["tick"]).unwrap_or(END);
    st.stock = stock_of(&v["end"]["stock"]);
    let steps: Vec<(i64, String)> = v["steps"].as_array().map(|a| a.iter().map(|x| (i(&x["tick"]).unwrap_or(0), s(&x["cmd"]))).collect()).unwrap_or_default();
    st.events = steps.iter().map(|(t, c)| event(Some(*t), None, c, Status::Ran)).collect();
    sort_events(&mut st.events);
    st.curve = v["town"].as_array().map(|a| a.iter().filter_map(|p| Some([i(&p[0])?, i(&p[1])?, i(&p[2])?])).collect()).unwrap_or_default();
    st.checks = sparse(&st.curve);
    if let Some(last) = st.checks.last_mut() {
        if last.tick == st.end_tick && st.stock.iter().any(|_| true) {
            last.stock = st.stock.clone();
        }
    }
    st.peak = st.curve.iter().map(|p| p[2]).max();
    st.plan = steps.iter().map(|(t, c)| format!("at {t} {c}")).collect();
    st.notes.push("From a replay file: it keeps the steps that ran and the town's gold and people; failed steps, waits and lanes are not in it.".into());
    if let Some(raw) = v["raw"].as_str() {
        st.play = Some(Play {
            title: st.title.clone(),
            raw: raw.to_string(),
            seed: i(&v["seed"]).unwrap_or(0),
            end: st.end_tick,
            gold: st.gold,
            people: st.people,
            cmds: st.plan.clone(),
            from: "the recorded steps",
        });
    }
    st
}

/// A benchmark record (runs/bot/*.json): every command with the game's reply.
pub fn from_bench(v: &Value, source: &str) -> Story {
    let mut st = Story { source: source.to_string(), title: stem(source), ..Default::default() };
    st.gold = i(&v["score"][0]).unwrap_or(0);
    st.people = i(&v["score"][1]).unwrap_or(0);
    let plan: Vec<(i64, String)> = v["plan"].as_array().map(|a| a.iter().map(|x| (i(&x["tick"]).unwrap_or(0), s(&x["cmd"]))).collect()).unwrap_or_default();
    let results: Vec<&Value> = v["results"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let mut used = vec![false; results.len()];
    let mut from_k = 0usize;
    for (t, c) in &plan {
        // The result of this plan step: the next unused one with the same command, at or after its tick.
        let found = (from_k..results.len()).chain(0..from_k).find(|&k| !used[k] && s(&results[k]["cmd"]) == *c && i(&results[k]["tick"]).unwrap_or(0) >= *t);
        match found {
            Some(k) => {
                used[k] = true;
                from_k = k + 1;
                let r = results[k];
                let status = if r["ok"].as_bool() == Some(true) {
                    Status::Ran
                } else {
                    let why = r["error"].as_str().or_else(|| r["reply"]["error"].as_str()).map(str::to_string);
                    Status::Failed(why)
                };
                st.events.push(event(i(&r["tick"]), None, c, status));
            }
            None if matches!(describe(c).0, Act::Setup) => st.events.push(event(Some(*t), None, c, Status::Ran)),
            None => st.events.push(event(None, None, c, Status::NotReached { first: false })),
        }
    }
    sort_events(&mut st.events);
    let mut checks: Vec<(String, &Value)> = v["checks"].as_object().map(|m| m.iter().map(|(k, c)| (k.clone(), c)).collect()).unwrap_or_default();
    checks.sort_by_key(|c| i(&c.1["tick"]).unwrap_or(0));
    for (name, c) in &checks {
        let mut pop = Vec::new();
        for k in ["popularity", "fear"] {
            if let Some(n) = i(&c[k]) {
                pop.push((k.to_string(), n));
            }
        }
        st.checks.push(Check {
            tick: i(&c["tick"]).unwrap_or(0),
            gold: i(&c["gold"]),
            people: i(&c["people"]),
            housing: i(&c["housing"]),
            work_speed: i(&c["work_speed"]),
            popularity: pop,
            stock: stock_of(&c["stock"]),
        });
        if name == "no_rush" {
            st.end_tick = i(&c["tick"]).unwrap_or(END);
            st.stock = stock_of(&c["stock"]);
        }
    }
    if st.end_tick == 0 {
        st.end_tick = END;
    }
    st.curve = st.checks.iter().filter_map(|c| Some([c.tick, c.gold?, c.people?])).collect();
    st.plan = plan.iter().map(|(t, c)| format!("at {t} {c}")).collect();
    let names: Vec<String> = checks.iter().map(|(n, c)| format!("{n} (tick {})", commas(i(&c["tick"]).unwrap_or(0)))).collect();
    st.facts.push(("scored at".into(), names.join(", ")));
    if let Some(f) = i(&v["failed"]) {
        st.facts.push(("failed steps".into(), f.to_string()));
    }
    if let Some(secs) = v["seconds"].as_f64() {
        st.facts.push(("played in".into(), format!("{secs:.1} s")));
    }
    st.notes.push("From a benchmark record: every command with the game's reply, and the town only at the scoring ticks.".into());
    let raw = v["setup"]["raw"].as_str().or_else(|| v["raw"].as_str());
    if let Some(raw) = raw {
        st.play = Some(Play {
            title: st.title.clone(),
            raw: raw.to_string(),
            seed: i(&v["seed"]).unwrap_or(0),
            end: st.end_tick,
            gold: st.gold,
            people: st.people,
            cmds: st.plan.clone(),
            from: "the recorded commands",
        });
    }
    st
}

/// The settings a run's games were played with (from any of its replays): raw, seed, and its
/// game rules (the setup steps at tick 1).
#[derive(Clone, Debug)]
pub struct Setup {
    pub raw: String,
    pub seed: i64,
    pub rules: Vec<String>,
}

impl Setup {
    pub fn of_replay(v: &Value) -> Option<Setup> {
        let raw = v["raw"].as_str()?.to_string();
        let rules: Vec<String> = v["steps"]
            .as_array()
            .map(|a| a.iter().filter(|x| i(&x["tick"]) == Some(1)).map(|x| s(&x["cmd"])).filter(|c| matches!(describe(c).0, Act::Setup)).collect())
            .unwrap_or_default();
        Some(Setup { raw, seed: i(&v["seed"]).unwrap_or(0), rules })
    }
}

/// One game of a training run's log (a games.jsonl line, or best.json).
pub fn from_log(e: &Value, run: &str, setup: Option<&Setup>) -> Story {
    from_log_on(e, run, setup, crate::score::of_run(run))
}

/// `from_log`, on a given scale.
pub fn from_log_on(e: &Value, run: &str, setup: Option<&Setup>, scale: std::sync::Arc<crate::score::Scale>) -> Story {
    let id = i(&e["id"]);
    let mut st = Story { run: Some(run.to_string()), game: id, source: format!("{run}/games.jsonl"), ..Default::default() };
    st.score = scale.line_score(e);
    st.parts = scale.parts_of(e);
    st.scale = scale;
    let sc = e["score"].as_array().cloned().unwrap_or_default();
    // [score, gold, people], or [gold, people] in older logs.
    st.gold = sc.get(sc.len().saturating_sub(2)).and_then(i).unwrap_or(0);
    st.people = sc.last().and_then(i).unwrap_or(0);
    st.end_tick = END;
    st.title = format!("{run} game {}", id.map(commas).unwrap_or_else(|| "?".into()));
    let sum = &e["summary"];
    st.peak = i(&sum["peak"]);
    st.stock = stock_of(&sum["stock"]);
    st.parent = i(&e["parent"]).or_else(|| i(&e["branch"]["of"]));
    let genome = &e["genome"];
    let diag = &e["diag"];
    let rows = |v: &Value| -> Vec<[i64; 4]> { v.as_array().map(|a| a.iter().filter_map(|r| Some([i(&r[0])?, i(&r[1])?, i(&r[2])?, i(&r[3])?])).collect()).unwrap_or_default() };
    st.taxed = rows(&e["taxed"]);
    if st.taxed.is_empty() {
        // Games played before the log had it: the run's taxed.jsonl (rl.py `taxed NAME`), one {"id", "taxed"} a line.
        if let (Some(id), Some(root)) = (i(&e["id"]), crate::runs::runs_dir()) {
            if let Ok(text) = std::fs::read_to_string(root.join(run).join(RunFile::Taxed.name())) {
                let key = format!("{{\"id\": {id},");
                if let Some(v) = text.lines().find(|l| l.starts_with(&key)).and_then(|l| serde_json::from_str::<Value>(l).ok()) {
                    st.taxed = rows(&v["taxed"]);
                }
            }
        }
    }

    // The lanes: each step with the tick it ran on (a wait: the tick it came true).
    let ticks = &diag["ticks"];
    let have_ticks = ticks.is_object();
    let lanes = genome["lanes"].as_array().cloned().unwrap_or_default();
    let mut refused: Vec<(usize, String, bool)> =
        e["refused"].as_array().map(|a| a.iter().filter_map(|r| Some((i(&r[0])? as usize, s(&r[1]), false))).collect()).unwrap_or_default();
    for (li, lane) in lanes.iter().take(LANES).enumerate() {
        let tks: Vec<i64> = ticks[li.to_string()].as_array().map(|a| a.iter().filter_map(i).collect()).unwrap_or_default();
        for (k, step) in lane.as_array().map(|l| l.as_slice()).unwrap_or(&[]).iter().enumerate() {
            let Some(cmd) = step_command(step) else { continue };
            let mut ev = if !have_ticks {
                event(None, Some(li), &cmd, Status::Unknown)
            } else if k < tks.len() {
                let mut status = Status::Ran;
                if let Some(r) = refused.iter_mut().find(|r| !r.2 && r.0 == li && r.1 == cmd) {
                    r.2 = true;
                    status = Status::Failed(None);
                }
                event(Some(tks[k]), Some(li), &cmd, status)
            } else {
                event(None, Some(li), &cmd, Status::NotReached { first: k == tks.len() })
            };
            if ev.act == Act::Wait && ev.tick.is_some() {
                let from = if k == 0 { 0 } else { tks[k - 1] };
                ev.from = Some(from);
                let waited = ev.tick.unwrap_or(0) - from;
                if (PATIENCE + 1..=PATIENCE + 3).contains(&waited) {
                    ev.status = Status::Failed(Some(format!("gave up after {} ticks (the agent then dropped a step after {})", commas(waited), commas(PATIENCE))));
                }
            }
            st.events.push(ev);
        }
    }
    // Refusals the lanes did not account for (an older log's lanes) still show.
    for (li, cmd, done) in &refused {
        if !done {
            st.events.push(event(None, Some(*li), cmd, Status::Failed(None)));
        }
    }
    // Steps on exact ticks. A learning run's game lists the moves the game accepted (rl.what_it_did:
    // it has "decisions"), so they ran; of an older plan's the log does not say (a saved replay
    // does: `merge`).
    let ran = if e["decisions"].is_number() { Status::Ran } else { Status::Unknown };
    let mut timed: Vec<(i64, &Value)> = genome["timed"].as_array().map(|t| t.iter().filter_map(|x| Some((i(&x[0])?, &x[1]))).collect()).unwrap_or_default();
    timed.sort_by_key(|t| t.0);
    for (t, step) in timed {
        if step[0].as_str() == Some("wait") {
            continue;
        }
        if let Some(cmd) = step_command(step) {
            st.events.push(event(Some(t), None, &cmd, ran.clone()));
        }
    }
    sort_events(&mut st.events);
    st.rules = genome["rules"].as_array().map(|r| r.iter().map(rule_text).collect()).unwrap_or_default();

    // The town at its checkpoints (gold, people, housing; work speed when kept).
    let mut cks: Vec<(i64, &Value)> = sum["checks"].as_object().map(|m| m.iter().filter_map(|(k, c)| Some((k.parse().ok()?, c))).collect()).unwrap_or_default();
    cks.sort_by_key(|c| c.0);
    let speed: Vec<Option<i64>> = diag["speed"].as_array().map(|a| a.iter().map(i).collect()).unwrap_or_default();
    for (k, (t, c)) in cks.iter().enumerate() {
        st.checks.push(Check { tick: *t, gold: i(&c[0]), people: i(&c[1]), housing: i(&c[2]), work_speed: speed.get(k).copied().flatten(), ..Default::default() });
    }
    if let Some(last) = st.checks.last_mut() {
        if last.tick == END {
            last.stock = st.stock.clone();
        }
    }
    st.curve = st.checks.iter().filter_map(|c| Some([c.tick, c.gold?, c.people?])).collect();

    // The game's accounts at the end, in runs that keep them.
    if let Some(m) = diag["ledger"].as_object() {
        for (good, v) in m {
            let mut row = [0i64; 7];
            for (k, n) in v.as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().take(7).enumerate() {
                row[k] = i(n).unwrap_or(0);
            }
            st.ledger.push(Ledger { good: good.clone(), v: row });
        }
        st.ledger.sort_by(|a, b| (b.v[1] + b.v[2] + b.v[3]).cmp(&(a.v[1] + a.v[2] + a.v[3])).then(a.good.cmp(&b.good)));
    }
    st.works = works_rows(&diag["works"]);

    // A practice game: one of his games played again with one decision forced.
    let b = &e["branch"];
    if b.is_object() {
        st.practice = true;
        st.title = format!("{run} practice game {}", id.map(commas).unwrap_or_else(|| "?".into()));
        let k = i(&b["k"]).map(|k| format!("decision {}", k + 1)).unwrap_or_else(|| "a decision".into());
        let tick = i(&b["tick"]).map(|t| format!(" (tick {})", commas(t))).unwrap_or_default();
        let forced = names::policy_move(&s(&b["action"]));
        let drawn = names::policy_move(&s(&b["drawn"]));
        st.forced = Some((forced.clone(), drawn.clone(), i(&b["tick"])));
        let how = if b["not_possible"].as_bool() == Some(true) {
            "the forced move was not possible (no tile): not learned from"
        } else if b["forced"].as_bool() == Some(true) {
            "forced as asked: learned from after that decision"
        } else {
            "not forced as asked: not learned from"
        };
        st.notes.insert(0, format!(
            "A practice game, not his own play (not in the run's averages, best or score charts): game {} played again up to its {k}{tick}, where the move was forced to \"{forced}\" (he had drawn \"{drawn}\"); {how}.",
            i(&b["of"]).map(commas).unwrap_or_else(|| "?".into())
        ));
    }

    // About the game.
    let practice = st.practice;
    let mut fact = |k: &str, v: String| st.facts.push((k.to_string(), v));
    if b.is_object() {
        fact("practice", format!("from game {}, {}: forced {}, drawn {}", i(&b["of"]).map(commas).unwrap_or_else(|| "?".into()), i(&b["k"]).map(|k| format!("decision {}{}", k + 1, i(&b["tick"]).map(|t| format!(" at tick {}", commas(t))).unwrap_or_default())).unwrap_or_default(), s(&b["action"]), s(&b["drawn"])));
    }
    if let Some(p) = st.parent.filter(|_| !practice) {
        fact("changed from", format!("game {}", commas(p)));
    }
    if let Some(ops) = e["ops"].as_array() {
        fact("changes", ops.iter().map(s).collect::<Vec<_>>().join(", "));
    }
    if let Some(n) = i(&sum["steps"]) {
        fact("steps that ran", commas(n));
    }
    if let Some(n) = i(&sum["failed"]) {
        fact("refused by the game", commas(n));
    }
    if let Some(n) = i(&sum["kinds"]) {
        fact("kinds of building", n.to_string());
    }
    if let Some(c) = e["cell"].as_array() {
        fact("archive cell", c.iter().map(s).collect::<Vec<_>>().join(", "));
    }
    if let Some(secs) = sum["secs"].as_f64() {
        let pid = i(&sum["pid"]).map(|p| format!(" in game window {p}")).unwrap_or_default();
        fact("played", format!("in {secs:.1} s{pid}"));
    }
    if e["what"].is_string() {
        fact("opening", format!("{} (the kinds built most in the first {} ticks)", crate::openings::opening(&e["genome"]["timed"]), commas(crate::openings::UNTIL)));
    }
    if let Some(t) = e["t"].as_f64() {
        fact("logged", format!("{} into the session", hours(t)));
    }
    if e["twice"].as_bool() == Some(true) {
        fact("played twice", "yes (the lower result is kept)".into());
    }

    // What this log entry lacks.
    if !have_ticks {
        st.notes.push("This log entry has no step ticks: the plan is shown in lane order, without times.".into());
    }
    if diag["ledger"].is_null() {
        st.notes.push("No goods ledger: games logged before the agent kept one (run econ3 and later have it).".into());
    }
    if diag["works"].is_null() {
        st.notes.push("No record of what each building's workers did: games logged before it was kept (econ3 and later).".into());
    }
    st.notes.push("The log keeps which lane steps the game refused, not why; steps on exact ticks show as ran only when a saved replay confirms them.".into());

    let mut plan = Vec::new();
    for (li, lane) in lanes.iter().enumerate() {
        plan.push(format!("lane {li}{}:", if li >= LANES { " (not played: past the 8 lanes)" } else { "" }));
        for step in lane.as_array().map(|l| l.as_slice()).unwrap_or(&[]) {
            if let Some(c) = step_command(step) {
                plan.push(format!("  {c:<34} {}", describe(&c).1));
            }
        }
    }
    let cmds = genome_commands(genome);
    let timed: Vec<&String> = cmds.iter().filter(|c| c.starts_with("at ") && *c != "at 1 tax 3").collect();
    if !timed.is_empty() {
        plan.push("on exact ticks:".into());
        for c in timed {
            plan.push(format!("  {c:<34} {}", describe(c).1));
        }
    }
    for c in cmds.iter().filter(|c| c.starts_with("rule ")) {
        plan.push(c.clone());
    }
    st.plan = plan;
    if let Some(setup) = setup {
        let rules: Vec<String> = if setup.rules.is_empty() { RULES.iter().map(|r| r.to_string()).collect() } else { setup.rules.clone() };
        let mut all: Vec<String> = rules.iter().map(|r| format!("at 1 {r}")).collect();
        all.extend(cmds);
        st.play = Some(Play { title: st.title.clone(), raw: setup.raw.clone(), seed: setup.seed, end: END, gold: st.gold, people: st.people, cmds: all, from: "the plan (lanes), not a recorded trace" });
    }
    st
}

/// The works table from a diag's compact form (diagnose.works_rows).
/// What the tax setting made on `tick` brought in, in words (None: the log does not have it).
/// The game counts the people four times a month; a setting changed again before a count brings
/// nothing.
pub fn taxed_line(taxed: &[[i64; 4]], tick: i64, end: i64) -> Option<String> {
    let k = taxed.iter().position(|r| r[0] == tick && tick > 0)?;
    let [_, _, gold, counts] = taxed[k];
    let until = taxed.get(k + 1).map(|r| r[0]).unwrap_or(if end > tick { end } else { END });
    let lasted = format!("in force {} ticks", commas(until - tick));
    Some(match (counts, gold) {
        (0, _) => format!("brought no gold: changed again before the next count of the people ({lasted})"),
        (n, g) if g < 0 => format!("paid out about {} gold over {n} count{} ({lasted})", commas(-g), if n == 1 { "" } else { "s" }),
        (n, g) => format!("brought about {} gold over {n} count{} ({lasted})", commas(g), if n == 1 { "" } else { "s" }),
    })
}

pub fn works_rows(w: &Value) -> Vec<Works> {
    let goods: Vec<String> = w["goods"].as_array().map(|a| a.iter().map(s).collect()).unwrap_or_default();
    let name = |n: i64| if n > 0 { goods.get(n as usize - 1).cloned().unwrap_or_default() } else { String::new() };
    let mut out = Vec::new();
    for row in w["rows"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let v: Vec<i64> = row.as_array().map(|a| a.iter().map(|x| i(x).unwrap_or(0)).collect()).unwrap_or_default();
        let at = |c: &str| WORKS_COLS.iter().position(|k| *k == c).and_then(|k| v.get(k).copied()).unwrap_or(0);
        if at("kind") == 0 {
            continue; // no building of ours
        }
        out.push(Works {
            kind: at("kind"),
            x: at("x"),
            y: at("y"),
            looks: at("looks"),
            walking: at("walking"),
            waiting: at("waiting"),
            delivered: at("delivered"),
            trips: at("trips"),
            first: at("first"),
            last: at("last"),
            good: name(at("good")),
            taken: at("taken"),
            input: name(at("input")),
        });
    }
    out
}

/// A log game and its saved replay together: the log's plan and lanes, with the replay confirming
/// which steps on exact ticks ran, and its fuller stores at the end.
pub fn merge(mut log: Story, replay: &Story) -> Story {
    let mut ran: Vec<(i64, &str, bool)> = replay.events.iter().filter_map(|e| Some((e.tick?, e.cmd.as_str(), false))).collect();
    for ev in log.events.iter_mut().filter(|e| e.lane.is_none() && e.status == Status::Unknown) {
        let t = ev.tick.unwrap_or(-1);
        if let Some(r) = ran.iter_mut().find(|r| !r.2 && r.1 == ev.cmd && (r.0 - t).abs() <= 2) {
            r.2 = true;
            ev.status = Status::Ran;
        } else {
            ev.status = Status::Failed(None);
        }
    }
    if !replay.stock.is_empty() {
        log.stock = replay.stock.clone();
    }
    if log.play.is_none() || replay.play.is_some() {
        log.play = replay.play.clone().map(|mut p| {
            p.title = replay.title.clone();
            p
        });
    }
    log.title = replay.title.clone();
    log.source = format!("{} + {}", log.source, replay.source);
    log.notes.retain(|n| !n.starts_with("The log keeps"));
    log.notes.push("The log keeps which lane steps the game refused, not why; a saved replay confirms the steps on exact ticks.".into());
    log
}

fn stem(source: &str) -> String {
    let f = source.rsplit(['/', '\\']).next().unwrap_or(source);
    f.trim_end_matches(".json").to_string()
}

fn hours(secs: f64) -> String {
    let m = (secs / 60.0).round() as i64;
    if m < 60 {
        format!("{m} min")
    } else {
        format!("{} h {:02} min", m / 60, m % 60)
    }
}

/// "tick 4,005 (month 6)".
pub fn when(tick: i64) -> String {
    format!("{} (month {})", commas(tick), tick / MONTH + 1)
}

impl Story {
    /// Its score and its parts in a line: "32.24 score (you = 100): 59 gold, 98 people".
    pub fn result(&self) -> String {
        let parts = self.parts.iter().map(|(l, v)| format!("{v} {l}")).collect::<Vec<_>>().join(", ");
        let parts = if parts.is_empty() { format!("{} gold, {} people", commas(self.gold), self.people) } else { parts };
        match self.score {
            Some(v) => format!("{} {}: {parts}", self.scale.fmt(v), self.scale.label),
            None => format!("{} not known: {parts}", self.scale.label),
        }
    }

    pub fn failed(&self) -> usize {
        self.events.iter().filter(|e| matches!(e.status, Status::Failed(_))).count()
    }

    pub fn not_reached(&self) -> usize {
        self.events.iter().filter(|e| matches!(e.status, Status::NotReached { .. })).count()
    }

    /// Buildings placed (steps that ran), by name, most first.
    pub fn built(&self) -> Vec<(String, usize)> {
        let mut m: Vec<(String, usize)> = Vec::new();
        for e in self.events.iter().filter(|e| e.act == Act::Build && e.status == Status::Ran) {
            let name = e.text.split(" at ").next().unwrap_or("").to_string();
            match m.iter_mut().find(|x| x.0 == name) {
                Some(x) => x.1 += 1,
                None => m.push((name, 1)),
            }
        }
        m.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        m
    }

    /// The whole story as plain text (the "Copy as text" button, and the --story check).
    pub fn to_text(&self) -> String {
        let mut o = String::new();
        let mut line = |t: String| {
            o.push_str(&t);
            o.push('\n');
        };
        line(self.title.clone());
        line(format!("source: {}", self.source));
        line(format!(
            "result: {} at tick {}{}",
            self.result(),
            commas(self.end_tick),
            self.peak.map(|p| format!(" (largest town on the way {p})")).unwrap_or_default()
        ));
        if !self.stock.is_empty() {
            line(format!("in store at the end: {}", self.stock.iter().map(|(g, n)| format!("{} {}", commas(*n), names::good(g))).collect::<Vec<_>>().join(", ")));
        }
        for (k, v) in &self.facts {
            line(format!("{k}: {v}"));
        }
        line(String::new());
        line(format!("TIMELINE ({} steps, {} refused, {} never reached)", self.events.len(), self.failed(), self.not_reached()));
        for e in &self.events {
            line(format!("  {}", event_line(e)));
        }
        if !self.rules.is_empty() {
            line(String::new());
            line("RULES".into());
            for r in &self.rules {
                line(format!("  {r}"));
            }
        }
        line(String::new());
        line("TOWN AT CHECKPOINTS".into());
        line(format!("  {:>8} {:>6} {:>8} {:>7} {:>8} {:>6}  {}", "tick", "month", "gold", "people", "housing", "speed", "popularity / stores"));
        for c in &self.checks {
            let opt = |v: Option<i64>| v.map(commas).unwrap_or_else(|| "-".into());
            let mut extra: Vec<String> = c.popularity.iter().map(|(k, v)| format!("{k} {v}")).collect();
            extra.extend(c.stock.iter().map(|(g, n)| format!("{} {}", names::good(g), commas(*n))));
            line(format!(
                "  {:>8} {:>6} {:>8} {:>7} {:>8} {:>6}  {}",
                commas(c.tick),
                c.tick / MONTH + 1,
                opt(c.gold),
                opt(c.people),
                opt(c.housing),
                opt(c.work_speed),
                extra.join(", ")
            ));
        }
        if !self.ledger.is_empty() {
            line(String::new());
            line("GOODS LEDGER".into());
            line(format!("  {:<14}{}", "good", LEDGER_COLS.iter().map(|c| format!("{c:>9}")).collect::<String>()));
            for l in &self.ledger {
                line(format!("  {:<14}{}", names::good(&l.good), l.v.iter().map(|n| format!("{:>9}", commas(*n))).collect::<String>()));
            }
        }
        if !self.works.is_empty() {
            line(String::new());
            line("BUILDINGS (what their workers did)".into());
            line(format!("  {:<24} {:>8} {:<12} {:>9} {:>6} {:>9} {:>9} {:>8} {:>8}", "building", "at", "good", "delivered", "trips", "first", "last", "walking", "waiting"));
            for w in &self.works {
                let pct = |v: Option<f64>| v.map(|v| format!("{:.0}%", v * 100.0)).unwrap_or_else(|| "-".into());
                line(format!(
                    "  {:<24} {:>8} {:<12} {:>9} {:>6} {:>9} {:>9} {:>8} {:>8}",
                    names::kind(w.kind),
                    format!("{},{}", w.x, w.y),
                    names::good(&w.good),
                    commas(w.delivered),
                    commas(w.trips),
                    if w.first > 0 { commas(w.first) } else { "-".into() },
                    if w.last > 0 { commas(w.last) } else { "-".into() },
                    pct(w.walking_share()),
                    pct(w.waiting_share())
                ));
            }
        }
        if !self.notes.is_empty() {
            line(String::new());
            for n in &self.notes {
                line(format!("note: {n}"));
            }
        }
        o
    }
}

/// A refusal in plain words, from the trainer's frames record: the structured reason (`whys`:
/// short goods with the cost, or the game's placement message) when there is one, else the
/// agent's error text. "refused: not enough wood (needs 20, had 3)".
pub fn reason(why: Option<&Value>, err: &str) -> String {
    let clean = |t: &str| -> String {
        let mut t = t.trim().to_string();
        if let Some(k) = t.find(" (reason ") {
            t.truncate(k);
        }
        t = t.replace(" (the game gives no message)", "").replace("adjacent to", "next to");
        let t = t.trim_end_matches('.').trim().to_string();
        let mut c = t.chars();
        match c.next() {
            Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
            None => t,
        }
    };
    let text = match why.and_then(|w| w["code"].as_str()) {
        Some("cannot_afford") => {
            let w = why.unwrap_or(&Value::Null);
            let mut parts = Vec::new();
            if let Some(short) = w["short"].as_object() {
                for (good, n) in short {
                    let short = n.as_i64().unwrap_or(0);
                    match w["cost"][good].as_i64() {
                        Some(cost) => parts.push(format!("not enough {good} (needs {}, had {})", commas(cost), commas((cost - short).max(0)))),
                        None => parts.push(format!("not enough {good} ({} short)", commas(short))),
                    }
                }
            }
            if parts.is_empty() {
                "not enough goods in the stores to pay for it".to_string()
            } else {
                parts.join("; ")
            }
        }
        Some("placement") => clean(why.and_then(|w| w["text"].as_str()).unwrap_or("the game refuses the spot")),
        Some("no_marketplace") => "no marketplace".to_string(),
        Some("no_building") => match err.rsplit_once(" at ") {
            Some((_, at)) => format!("no such building of ours at {}", at.trim_matches(|c| c == '(' || c == ')')),
            None => "the building it acts on is not there".to_string(),
        },
        _ => {
            if err.starts_with("cannot afford") {
                "not enough goods in the stores to pay for it".to_string()
            } else if err.starts_with("you have no marketplace") {
                "no marketplace".to_string()
            } else if let Some((_, rest)) = err.split_once(": ").filter(|_| err.starts_with("the game refuses")) {
                clean(rest)
            } else if err.trim().is_empty() {
                return "refused by the game".to_string();
            } else {
                clean(err)
            }
        }
    };
    format!("refused: {text}")
}

/// The reasons of a log game's refused steps, from its frames record (frames.jsonl.gz): each
/// refused step gets the game's reason, and a step on an exact tick whose result the log does not
/// say gets it from the trace. A step with no record keeps "refused by the game".
pub fn add_reasons(st: &mut Story, frames: &Value) {
    let t = &frames["once"]["taxes"];
    if t["columns"].as_str() == Some("level popularity gold_per_10_people") {
        let rows: Vec<[i64; 3]> = t["levels"].as_array().map(|a| a.iter().filter_map(|r| Some([i(&r[0])?, i(&r[1])?, i(&r[2])?])).collect()).unwrap_or_default();
        if !rows.is_empty() {
            st.taxes = Some(rows);
        }
    }
    // Every checkpoint's stores and popularity are in the frames record (the log has the end only).
    for c in st.checks.iter_mut() {
        let f = &frames["checks"][c.tick.to_string()];
        if let Some(m) = f["stock"].as_object() {
            let mut v: Vec<(String, i64)> = m.iter().filter(|(g, _)| g.as_str() != "gold").filter_map(|(g, n)| Some((g.clone(), n.as_i64()?))).filter(|(_, n)| *n != 0).collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            c.stock = v;
        }
        if let (true, Some(m)) = (c.popularity.is_empty(), f["popularity"].as_object()) {
            c.popularity = ["food", "tax", "crowding", "fear", "religion", "ale"].iter().filter_map(|k| Some((k.to_string(), m.get(*k)?.as_i64()?))).collect();
        }
    }
    let Some(trace) = frames["trace"].as_array() else { return };
    let whys: Vec<(i64, String, &Value)> = frames["whys"].as_array().map(|a| a.iter().filter_map(|w| Some((i(&w[0])?, s(&w[1]), &w[2]))).collect()).unwrap_or_default();
    // [tick, cmd, ok, lane, error]
    let mut rows: Vec<(i64, String, bool, Option<usize>, String, bool)> = trace
        .iter()
        .filter_map(|t| Some((i(&t[0])?, s(&t[1]), t[2].as_bool()?, t[3].as_u64().map(|l| l as usize), s(&t[4]), false)))
        .collect();
    let same = |a: &str, b: &str| a == b || a.strip_prefix(b).is_some_and(|r| r.starts_with(" near "));
    for ev in st.events.iter_mut() {
        let lane_step = ev.lane.is_some();
        let wanted = match (&ev.status, lane_step) {
            (Status::Failed(None), _) => true,
            (Status::Unknown, false) => true,
            _ => false,
        };
        if !wanted {
            continue;
        }
        // (a lane's steps: in order; a step on a tick: at its tick, or later when it waited for its cost)
        let near = |t: i64| lane_step || ev.tick.is_none_or(|e| (e - t).abs() <= 2 || t > e);
        let hit = rows.iter_mut().find(|r| !r.5 && r.3 == ev.lane && same(&r.1, &ev.cmd) && near(r.0) && (ev.status != Status::Failed(None) || !r.2));
        let Some(r) = hit else { continue };
        r.5 = true;
        if r.2 {
            ev.status = Status::Ran;
        } else {
            let w = whys.iter().find(|w| w.0 == r.0 && w.1 == r.1).map(|w| w.2);
            ev.status = Status::Failed(Some(reason(w, &r.4)));
        }
    }
}

/// One timeline line: "  4,005  lane 2  waited 4,001 ticks  Wait until people is at least 144".
pub fn event_line(e: &Event) -> String {
    let tick = e.tick.map(commas).unwrap_or_else(|| "-".into());
    let lane = e.lane.map(|l| format!("lane {l}")).unwrap_or_else(|| "at tick".into());
    let status = match &e.status {
        Status::Ran => String::new(),
        Status::Failed(Some(why)) => match why.strip_prefix("refused: ") {
            Some(r) => format!("  [REFUSED: {r}]"),
            None => format!("  [FAILED: {why}]"),
        },
        Status::Failed(None) => "  [REFUSED]".into(),
        Status::NotReached { first: true } => "  [NEVER RAN: held its lane up]".into(),
        Status::NotReached { first: false } => "  [never ran]".into(),
        Status::Unknown => "  [not known if it worked]".into(),
    };
    let waited = match (e.from, e.tick) {
        (Some(f), Some(t)) if e.act == Act::Wait && e.status == Status::Ran => format!("  (came true after {} ticks)", commas(t - f)),
        _ => String::new(),
    };
    format!("{tick:>8}  {lane:<7}  {}{waited}{status}", e.text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn refusals_in_plain_words() {
        let w = json!({"code": "cannot_afford", "kind": 22, "cost": {"wood": 20, "gold": 100}, "short": {"wood": 8}});
        assert_eq!(reason(Some(&w), "cannot afford building type 92"), "refused: not enough wood (needs 20, had 12)");
        let w = json!({"code": "placement", "reason": 7, "text": "Needs to be placed adjacent to the granary."});
        assert_eq!(reason(Some(&w), ""), "refused: needs to be placed next to the granary");
        let w = json!({"code": "placement", "reason": 0, "text": "the ground is taken or unsuitable here (the game gives no message)"});
        assert_eq!(reason(Some(&w), ""), "refused: the ground is taken or unsuitable here");
        assert_eq!(reason(Some(&json!({"code": "no_marketplace"})), ""), "refused: no marketplace");
        assert_eq!(reason(Some(&json!({"code": "no_building"})), "no building of kind 65 of yours at (308, 260)"), "refused: no such building of ours at 308, 260");
        // no structured reason: the agent's own text, cleaned
        assert_eq!(reason(None, "the game refuses 97 at 152,219: the ground is taken or unsuitable here (the game gives no message) (reason 0)"), "refused: the ground is taken or unsuitable here");
        assert_eq!(reason(None, "you have no marketplace (build type 77)"), "refused: no marketplace");
        assert_eq!(reason(None, "no allowed ground within 40 tiles"), "refused: no allowed ground within 40 tiles");
        assert_eq!(reason(None, ""), "refused by the game");
    }

    #[test]
    fn reasons_from_the_frames_record() {
        let mut st = Story::default();
        st.events.push(event(Some(100), Some(1), "build 97 152 219", Status::Failed(None)));
        st.events.push(event(Some(150), Some(1), "build 97 152 219", Status::Failed(None)));
        st.events.push(event(Some(3296), None, "build 70 181 41", Status::Unknown));
        st.events.push(event(Some(5000), None, "tax 2", Status::Unknown));
        st.events.push(event(Some(9000), None, "tax 4", Status::Unknown));
        st.events.push(event(Some(200), Some(0), "rations 2", Status::Ran));
        st.checks.push(Check { tick: 2400, gold: Some(2319), people: Some(34), housing: None, work_speed: None, popularity: vec![], stock: vec![] });
        let frames = json!({
            "checks": {"2400": {"stock": {"wood": 52, "hops": 0, "bread": 191, "gold": 2319}, "popularity": {"food": 0, "tax": -12, "crowding": 0, "fear": 0, "religion": 1, "ale": 0}}},
            "trace": [[100, "build 97 152 219", false, 1, "the game refuses 97 at 152,219: the ground is taken or unsuitable here (reason 0)"],
                      [150, "build 97 152 219", false, 1, "cannot afford building type 97"],
                      [200, "rations 2", true, 0, null],
                      [5000, "tax 2", true, null, null],
                      [7296, "build 70 181 41", false, null, "cannot afford building type 70"]],
            "whys": [[150, "build 97 152 219", {"code": "cannot_afford", "cost": {"stone": 50}, "short": {"stone": 50}}],
                     [7296, "build 70 181 41", {"code": "cannot_afford", "cost": {"wood": 15}, "short": {"wood": 15}}]]
        });
        add_reasons(&mut st, &frames);
        let got: Vec<&Status> = st.events.iter().map(|e| &e.status).collect();
        assert_eq!(got[0], &Status::Failed(Some("refused: the ground is taken or unsuitable here".into())));
        assert_eq!(got[1], &Status::Failed(Some("refused: not enough stone (needs 50, had 0)".into())));
        assert_eq!(got[2], &Status::Failed(Some("refused: not enough wood (needs 15, had 0)".into())));
        assert_eq!(got[3], &Status::Ran);
        assert_eq!(st.checks[0].stock, vec![("bread".to_string(), 191), ("wood".to_string(), 52)]);
        assert_eq!(st.checks[0].popularity[1], ("tax".to_string(), -12));
        assert_eq!(got[4], &Status::Unknown); // not in the trace: still not known
        assert_eq!(got[5], &Status::Ran);
        assert!(event_line(&st.events[1]).ends_with("[REFUSED: not enough stone (needs 50, had 0)]"));
        // a record with no trace changes nothing
        let mut again = st.clone();
        add_reasons(&mut again, &json!({}));
        assert_eq!(again.events.len(), st.events.len());
    }

    fn log_entry() -> Value {
        // The shape of a games.jsonl line (search.record), with a diag as diagnose.diagnose writes it.
        json!({
            "id": 41, "parent": 7, "ops": ["aim_jobs", "add_same_near"], "key": "x",
            "score": [30.02, 5866, 60], "cell": [9, 14],
            "summary": {"gold": 5866, "people": 60, "failed": 1, "steps": 6, "secs": 3.8, "pid": 11744,
                        "checks": {"2400": [2954, 34, 34], "24000": [5866, 60, 66]},
                        "stock": {"wood": 144, "gold": 5866, "bows": 6}, "kinds": 3, "peak": 60, "goods": 2},
            "refused": [[1, "build 73 224 351"]],
            "genome": {"lanes": [[["build", 80, 166, 257], ["wait", "people", 144], ["tax", 4]],
                                 [["build", 73, 224, 351], ["build", 54, 1, 2], ["market", "sell", "iron", 10]]],
                       "timed": [[900, ["market", "buy", "meat", 2]], [500, ["sleep", 7, 1]], [50, ["wait", "tick", 3]]],
                       "rules": [{"when": ["people", 20, "below"], "every": 200, "times": 3, "do": [["tax", 3]]}]},
            "t": 1094.9,
            "diag": {"hints": [], "blocked": [[1, 2]], "ticks": {"0": [3, 3005, 3006], "1": [4, 20]},
                     "speed": [100, 110],
                     "ledger": {"wood": [100, 300, 0, 0, 120, 0], "iron": [0, 40, 0, 30]},
                     "works": {"goods": ["wood", "iron"], "rows": [[3, 10, 20, 50, 20, 10, 5, 30, 31, 820, 23000, 1], [0, 1, 1], [5, 30, 40, 10]]}}
        })
    }

    #[test]
    fn a_practice_game_says_where_it_came_from() {
        let e = json!({"id": 9, "round": 3, "score": [12.0, 100, 40], "what": "round 3 · 2 moves", "ops": ["branch"], "parent": null,
            "genome": {"lanes": [], "timed": [[5, ["build", 54, 1, 1]]]},
            "branch": {"of": 4, "k": 17, "tick": 1700, "a": 3, "action": "build 54 #1", "drawn": "nothing", "reseed": 5, "forced": true, "not_possible": false}});
        let st = from_log_on(&e, "r", None, std::sync::Arc::new(crate::score::Scale::yours()));
        assert!(st.practice && st.title == "r practice game 9" && st.parent == Some(4));
        assert_eq!(st.forced.as_ref().map(|f| (f.0.as_str(), f.1.as_str(), f.2)), Some((names::policy_move("build 54 #1").as_str(), "do nothing", Some(1700))));
        assert_eq!(names::policy_move("build 55 near stockpile"), format!("build a {} near the stockpile", names::building(55)));
        assert!(names::policy_move("gap 2").starts_with("spacing"));
        assert!(st.notes[0].contains("game 4 played again up to its decision 18 (tick 1,700)") && st.notes[0].contains("\"build a Hovel\"") && st.notes[0].contains("learned from"), "{}", st.notes[0]);
        assert!(st.facts.iter().any(|(k, v)| k == "practice" && v.contains("from game 4")));
        assert!(!st.facts.iter().any(|(k, _)| k == "changed from"));
        assert!(st.to_text().contains("practice"));
    }

    #[test]
    fn a_log_game_in_words() {
        let setup = Setup { raw: "0a00".into(), seed: 99, rules: vec!["norush 24000".into(), "families off".into()] };
        let st = from_log(&log_entry(), "econ3", Some(&setup));
        assert_eq!((st.gold, st.people, st.peak, st.parent), (5866, 60, Some(60), Some(7)));
        let find = |text: &str| st.events.iter().find(|e| e.text == text).unwrap_or_else(|| panic!("no event {text:?} in {:#?}", st.events));
        // Lane 0: the granary at 3, the wait came true at 3,005 (its turn came at 3), tax at 3,006.
        assert_eq!(find("Granary at 166,257").tick, Some(3));
        let w = find("Wait until people is at least 144");
        assert_eq!((w.tick, w.from, w.lane, &w.status), (Some(3005), Some(3), Some(0), &Status::Ran));
        // Lane 1: the dairy farm was refused, the hovel ran, the sale never ran (it held the lane).
        assert_eq!(find("Dairy Farm at 224,351").status, Status::Failed(None));
        assert_eq!(find("Hovel at 1,2").status, Status::Ran);
        assert_eq!(find("Sell 50 iron (10 batches of 5)").status, Status::NotReached { first: true });
        // Timed steps: in tick order, not known to have worked; the timed wait is left out (as the trainer does).
        assert_eq!(find("Put to sleep: every Hunter's Post").status, Status::Unknown);
        assert!(st.events.iter().all(|e| e.act != Act::Wait || e.lane.is_some()));
        let ticks: Vec<i64> = st.events.iter().filter_map(|e| e.tick).collect();
        assert!(ticks.windows(2).all(|w| w[0] <= w[1]), "{ticks:?}");
        assert!(st.events.last().unwrap().tick.is_none());
        assert_eq!(st.rules.len(), 1);
        assert!(st.rules[0].contains("people is below 20") && st.rules[0].contains("at most 3 times"), "{}", st.rules[0]);
        // Checkpoints with work speed, the end with its stores.
        assert_eq!(st.checks.len(), 2);
        assert_eq!((st.checks[1].tick, st.checks[1].housing, st.checks[1].work_speed), (24000, Some(66), Some(110)));
        assert_eq!(st.checks[1].stock, vec![("wood".to_string(), 144), ("bows".to_string(), 6)]);
        // The ledger (trailing zeros dropped in the log) and the works table (kind 0 rows dropped).
        let wood = st.ledger.iter().find(|l| l.good == "wood").unwrap();
        assert_eq!(wood.v, [100, 300, 0, 0, 120, 0, 0]);
        assert_eq!(st.ledger.iter().find(|l| l.good == "iron").unwrap().v[3], 30);
        assert_eq!(st.works.len(), 2);
        let w0 = &st.works[0];
        assert_eq!((w0.kind, w0.x, w0.y, w0.delivered, w0.trips, w0.first, w0.good.as_str(), w0.input.as_str()), (3, 10, 20, 30, 31, 820, "wood", ""));
        assert_eq!(w0.walking_share(), Some(0.4));
        assert_eq!(st.works[1].good, "");
        // Playing it: the setup rules first, then the plan as the trainer sends it.
        let p = st.play.as_ref().unwrap();
        assert_eq!(&p.cmds[..3], &["at 1 norush 24000", "at 1 families off", "at 1 tax 3"]);
        assert!(p.cmds.contains(&"queue #1 market sell iron 10".to_string()));
        assert!(p.cmds.contains(&"at 500 sleep 7 on".to_string()));
        assert_eq!(p.cmds.last().unwrap(), "rule #0 every 200 times 3 when people below 20 do tax 3");
        let text = st.to_text();
        assert!(text.contains("GOODS LEDGER") && text.contains("BUILDINGS") && text.contains("NEVER RAN"), "{text}");
    }

    #[test]
    fn an_old_log_game_shows_what_it_has() {
        let e = json!({"id": 0, "parent": null, "ops": ["random"], "score": [2900, 4], "cell": [2, 2],
            "summary": {"gold": 2900, "people": 4, "failed": 1, "steps": 4, "checks": {"2400": [2900, 10, 10]}},
            "refused": [[0, "market buy swords 5"]],
            "genome": {"lanes": [[["market", "buy", "swords", 5], ["build", 74, 178, 287]]], "timed": []},
            "diag": {"hints": []}});
        let st = from_log(&e, "econ1", None);
        assert_eq!((st.gold, st.people), (2900, 4));
        assert!(st.play.is_none());
        assert!(st.events.iter().any(|e| e.text.starts_with("Buy 25 swords") && e.status == Status::Unknown));
        assert!(st.ledger.is_empty() && st.works.is_empty());
        assert!(st.notes.iter().any(|n| n.contains("no step ticks")));
        assert!(st.notes.iter().any(|n| n.contains("No goods ledger")));
    }

    #[test]
    fn a_replay_file_and_the_merge() {
        let r = json!({"format": 1, "title": "econ3 game 41: best score", "raw": "0a00", "seed": 5,
            "end": {"tick": 24000, "gold": 5866, "people": 60, "stock": {"wood": 144, "gold": 5866, "flour": 0, "bows": 6}},
            "steps": [{"tick": 1, "cmd": "norush 24000"}, {"tick": 1, "cmd": "families off"}, {"tick": 3, "cmd": "build 80 166 257"},
                      {"tick": 500, "cmd": "sleep 7 on"}],
            "town": [[2400, 2954, 34], [24000, 5866, 60]]});
        let rp = from_replay(&r, "C:/replays/econ3-g00041.json");
        assert_eq!(rp.events.len(), 4);
        assert_eq!(rp.checks.len(), 2);
        assert_eq!(rp.setup_rules(), vec!["norush 24000", "families off"]);
        // A wait that ended just past the old agents' patience gave up.
        let mut e = log_entry();
        e["diag"]["ticks"]["0"] = json!([3, 4005, 4006]);
        e["diag"]["ticks"]["0"][1] = json!(4004);
        let w = from_log(&e, "econ2", None).events.into_iter().find(|e| e.act == Act::Wait).unwrap();
        assert!(matches!(w.status, Status::Failed(Some(ref why)) if why.starts_with("gave up after 4,001")), "{:?}", w.status);
        let p = rp.play.as_ref().unwrap();
        assert_eq!(p.cmds[2], "at 3 build 80 166 257");
        let st = merge(from_log(&log_entry(), "econ3", None), &rp);
        let find = |text: &str| st.events.iter().find(|e| e.text == text).unwrap().status.clone();
        assert_eq!(find("Put to sleep: every Hunter's Post"), Status::Ran);
        assert_eq!(find("Buy 10 meat (2 batches of 5)"), Status::Failed(None));
        assert_eq!(st.title, "econ3 game 41: best score");
        assert!(st.play.is_some());
    }

    #[test]
    fn a_dense_town_is_thinned_for_the_table() {
        let curve: Vec<[i64; 3]> = (0..1000).map(|k| [k * 25, k, k / 10]).collect();
        let c = sparse(&curve);
        assert_eq!(c.first().unwrap().tick, 0);
        assert_eq!(c.last().unwrap().tick, 24975);
        assert!(c.len() <= 12, "{}", c.len());
    }

    #[test]
    fn a_bench_record_with_replies() {
        let b = json!({"score": [2351, 4], "checks": {"no_rush": {"tick": 24000, "gold": 2351, "people": 4, "popularity": 50, "fear": 0, "work_speed": 100, "stock": {"wood": 96, "gold": 2351}}},
            "plan": [{"tick": 1, "cmd": "norush 24000"}, {"tick": 50, "cmd": "build 80 190 318"}, {"tick": 300, "cmd": "build 54 210 320"}, {"tick": 900, "cmd": "tax 5"}],
            "results": [{"tick": 50, "cmd": "build 80 190 318", "ok": true}, {"tick": 300, "cmd": "build 54 210 320", "ok": false, "error": "the game refuses 54 at 210,320: no room"}],
            "failed": 1, "seconds": 4.2, "setup": {"raw": "0a"}, "seed": 1181});
        let st = from_bench(&b, "runs/bot/test-2351g.json");
        assert_eq!(st.title, "test-2351g");
        let failed: Vec<&Event> = st.events.iter().filter(|e| matches!(e.status, Status::Failed(_))).collect();
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].status, Status::Failed(Some("the game refuses 54 at 210,320: no room".into())));
        assert!(st.events.iter().any(|e| e.cmd == "tax 5" && e.status == Status::NotReached { first: false }));
        assert_eq!(st.checks[0].popularity, vec![("popularity".to_string(), 50), ("fear".to_string(), 0)]);
        assert_eq!(st.play.as_ref().unwrap().seed, 1181);
    }
}

#[cfg(test)]
impl Story {
    /// The setup steps at tick 1 (a replay's game rules).
    pub fn setup_rules(&self) -> Vec<String> {
        self.events.iter().filter(|e| e.tick == Some(1) && e.act == Act::Setup).map(|e| e.cmd.clone()).collect()
    }
}
