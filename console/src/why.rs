//! The Why tab: why each step of a plan is there.
//!
//! The bot does not reason: a step is in a plan because a change put it there in some ancestor
//! game and the result was kept. The trainer's `python3 -m shctrain.why RUN GAME` follows every
//! step back through the run's log and writes `runs/train/RUN/why/GAME.json`; with `--worth` it
//! also plays the plan again with each step taken out, which says what the step is worth today.
//! This tab only reads that file (again whenever it changes, so a measurement in progress fills
//! in as it goes) and shows it:
//!
//! * the line of games, oldest to newest, as the score path, each game a dot (its size: how many
//!   of today's steps arrived in it; its colour, once measured: what those steps are worth today
//!   taken out together);
//! * every step of the plan, grouped by lane / timed / rules, with since which game it is there
//!   and what the plan gives without it, sortable and filterable;
//! * the chosen step's (or game's) story in words.
//!
//! Lists are worked out once per change of data, sort or filter, and drawn a screenful at a time.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Stroke};
use serde_json::Value;

use crate::data::commas;
use crate::{ACCENT, DIM, FG, RESEARCH};

// ---- what a why file says ---------------------------------------------------------------------

/// What the plan gives with a part taken out, against the plan played unchanged.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Verdict {
    Needed,
    Helps,
    NoEffect,
    Hurts,
}

impl Verdict {
    pub fn parse(s: &str) -> Option<Verdict> {
        match s {
            "needed" => Some(Verdict::Needed),
            "helps" => Some(Verdict::Helps),
            "no effect" => Some(Verdict::NoEffect),
            "hurts" => Some(Verdict::Hurts),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Needed => "needed",
            Verdict::Helps => "helps",
            Verdict::NoEffect => "no effect",
            Verdict::Hurts => "hurts",
        }
    }
    /// Fixed colours: the same in every session.
    pub fn colour(self) -> Color32 {
        match self {
            Verdict::Needed => NEEDED,
            Verdict::Helps => HELPS,
            Verdict::NoEffect => NONE,
            Verdict::Hurts => HURTS,
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            Verdict::Needed => "without it the score falls by a tenth or more (at least 1 point)",
            Verdict::Helps => "without it the score falls a little",
            Verdict::NoEffect => "without it the score is the same",
            Verdict::Hurts => "without it the score is higher",
        }
    }
    pub const ALL: [Verdict; 4] = [Verdict::Needed, Verdict::Helps, Verdict::NoEffect, Verdict::Hurts];
}

const NEEDED: Color32 = Color32::from_rgb(0x4c, 0xd4, 0x8c);
const HELPS: Color32 = Color32::from_rgb(0x6a, 0xa8, 0xff);
const NONE: Color32 = Color32::from_rgb(0x74, 0x7a, 0x86);
const HURTS: Color32 = Color32::from_rgb(0xff, 0x7a, 0x66);
const ROW_SEL: Color32 = Color32::from_rgb(0x24, 0x33, 0x52);
const ROW_HOVER: Color32 = Color32::from_rgb(0x20, 0x24, 0x2c);
const ROW_GAME: Color32 = Color32::from_rgb(0x1c, 0x25, 0x36);
const LINE: Color32 = Color32::from_rgb(0x2a, 0x2f, 0x38);
const UNMEASURED: Color32 = Color32::from_rgb(0x3a, 0x40, 0x4c);
const CARD: Color32 = Color32::from_rgb(0x16, 0x19, 0x1e);

#[derive(Clone, Debug, PartialEq)]
pub struct Worth {
    pub gold: i64,
    pub people: i64,
    pub score: f64,
    pub d_gold: i64,
    pub d_people: i64,
    pub d_score: f64,
    pub verdict: Verdict,
    pub dead: bool,
    /// What else fix() changed to keep the plan valid ("- cmd" / "+ cmd").
    pub also: Vec<String>,
}

/// A measurement, or why there is none.
#[derive(Clone, Debug, PartialEq)]
pub enum Measured {
    Not,
    Failed(String),
    Got(Worth),
}

impl Measured {
    pub fn got(&self) -> Option<&Worth> {
        if let Measured::Got(w) = self {
            Some(w)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Lane,
    Timed,
    Rule,
    Action,
}

#[derive(Clone, Debug)]
pub struct Step {
    pub n: usize,
    pub kind: Kind,
    pub lane: i64,
    pub pos: i64,
    pub tick: i64,
    pub rule: i64,
    pub text: String,
    pub origin: i64,
    pub back: i64,
    pub origin_ops: Vec<String>,
    pub before: Option<f64>,
    pub after: f64,
    pub settings_since: Option<i64>,
    pub worth: Measured,
}

impl Step {
    /// Where it is, short: "lane 0 · 12", "tick 5,788", "rule 1", "rule 1 · 3".
    pub fn place(&self) -> String {
        match self.kind {
            Kind::Lane => format!("lane {} · {}", self.lane, self.pos + 1),
            Kind::Timed => format!("tick {}", commas(self.tick)),
            Kind::Rule => format!("rule {}", self.rule),
            Kind::Action => format!("rule {} · {}", self.rule, self.pos + 1),
        }
    }
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Node {
    pub id: i64,
    pub back: i64,
    pub score: f64,
    pub gold: i64,
    pub people: i64,
    pub ops: Vec<String>,
    pub added: Option<i64>,
    pub removed: Option<i64>,
    pub end: i64,
}

impl Node {
    pub fn crossed(&self) -> bool {
        self.ops.iter().any(|o| o == "cross")
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub id: i64,
    pub steps: Vec<usize>,
    pub worth: Measured,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Baseline {
    pub gold: i64,
    pub people: i64,
    pub score: f64,
    pub logged: (i64, i64, f64),
    pub same_as_log: bool,
    pub repeats: bool,
    pub plays: Vec<(i64, i64)>,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Why {
    pub run: String,
    pub made: String,
    pub id: i64,
    pub score: f64,
    pub gold: i64,
    pub people: i64,
    pub end: i64,
    pub lineage: Vec<Node>,
    pub steps: Vec<Step>,
    pub groups: Vec<Group>,
    pub baseline: Option<Baseline>,
    /// (played, of, finished)
    pub progress: Option<(i64, i64, bool)>,
    /// Steps that arrived in each game (by game id).
    pub arrivals: HashMap<i64, usize>,
    /// The largest |score change| of any measured step (the bars' scale).
    pub scale: f64,
}

fn i(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))).unwrap_or(0)
}
fn oi(v: &Value, k: &str) -> Option<i64> {
    v.get(k).and_then(|x| x.as_i64())
}
fn f(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0)
}
fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string()
}
fn strs(v: &Value, k: &str) -> Vec<String> {
    v.get(k).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

fn measured(v: Option<&Value>) -> Measured {
    match v {
        None | Some(Value::Null) => Measured::Not,
        Some(w) if w.get("error").is_some() => Measured::Failed(s(w, "error")),
        Some(w) => match Verdict::parse(&s(w, "verdict")) {
            Some(verdict) => Measured::Got(Worth {
                gold: i(w, "gold"),
                people: i(w, "people"),
                score: f(w, "score"),
                d_gold: i(w, "d_gold"),
                d_people: i(w, "d_people"),
                d_score: f(w, "d_score"),
                verdict,
                dead: w.get("dead").and_then(|x| x.as_bool()).unwrap_or(false),
                also: strs(w, "also"),
            }),
            None => Measured::Failed("unknown verdict".into()),
        },
    }
}

/// A why file (shctrain/why.py, format 1).
pub fn parse(v: &Value) -> Result<Why, String> {
    let fmt = i(v, "format");
    if fmt != 1 {
        return Err(format!("a why file of format {fmt}: this console reads format 1"));
    }
    let game = v.get("game").ok_or("no game in the file")?;
    let lineage: Vec<Node> = v
        .get("lineage")
        .and_then(|x| x.as_array())
        .ok_or("no lineage in the file")?
        .iter()
        .map(|c| Node {
            id: i(c, "id"),
            back: i(c, "back"),
            score: f(c, "score"),
            gold: i(c, "gold"),
            people: i(c, "people"),
            ops: strs(c, "ops"),
            added: oi(c, "added"),
            removed: oi(c, "removed"),
            end: oi(c, "end").unwrap_or(24_000),
        })
        .collect();
    if lineage.is_empty() {
        return Err("the lineage is empty".into());
    }
    let mut steps = Vec::new();
    for (n, st) in v.get("steps").and_then(|x| x.as_array()).ok_or("no steps in the file")?.iter().enumerate() {
        let kind = match st.get("kind").and_then(|x| x.as_str()) {
            Some("lane") => Kind::Lane,
            Some("timed") => Kind::Timed,
            Some("rule") => Kind::Rule,
            Some("action") => Kind::Action,
            k => return Err(format!("step {n}: unknown kind {k:?}")),
        };
        steps.push(Step {
            n,
            kind,
            lane: i(st, "lane"),
            pos: i(st, "pos"),
            tick: i(st, "tick"),
            rule: i(st, "rule"),
            text: s(st, "text"),
            origin: i(st, "origin"),
            back: i(st, "back"),
            origin_ops: strs(st, "origin_ops"),
            before: st.get("before").and_then(|x| x.as_f64()),
            after: f(st, "after"),
            settings_since: oi(st, "settings_since"),
            worth: measured(st.get("worth")),
        });
    }
    let groups = v
        .get("groups")
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .map(|g| Group {
                    id: i(g, "id"),
                    steps: g.get("steps").and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64().map(|u| u as usize)).filter(|&k| k < steps.len()).collect()).unwrap_or_default(),
                    worth: measured(g.get("worth")),
                })
                .collect()
        })
        .unwrap_or_default();
    let baseline = v.get("baseline").filter(|b| !b.is_null()).map(|b| {
        let l = b.get("logged").cloned().unwrap_or(Value::Null);
        Baseline {
            gold: i(b, "gold"),
            people: i(b, "people"),
            score: f(b, "score"),
            logged: (i(&l, "gold"), i(&l, "people"), f(&l, "score")),
            same_as_log: b.get("same_as_log").and_then(|x| x.as_bool()).unwrap_or(true),
            repeats: b.get("repeats").and_then(|x| x.as_bool()).unwrap_or(true),
            plays: b.get("plays").and_then(|x| x.as_array()).map(|a| a.iter().map(|p| (p.get(0).and_then(|x| x.as_i64()).unwrap_or(0), p.get(1).and_then(|x| x.as_i64()).unwrap_or(0))).collect()).unwrap_or_default(),
        }
    });
    let progress = v.get("progress").filter(|p| !p.is_null()).map(|p| (i(p, "done"), i(p, "total"), p.get("finished").is_some_and(|x| !x.is_null())));
    let mut arrivals = HashMap::new();
    for st in &steps {
        *arrivals.entry(st.origin).or_insert(0) += 1;
    }
    let scale = steps.iter().filter_map(|s| s.worth.got()).map(|w| w.d_score.abs()).fold(0.0_f64, f64::max);
    Ok(Why {
        run: s(v, "run"),
        made: s(v, "made"),
        id: i(game, "id"),
        score: f(game, "score"),
        gold: i(game, "gold"),
        people: i(game, "people"),
        end: oi(game, "end").unwrap_or(24_000),
        lineage,
        steps,
        groups,
        baseline,
        progress,
        arrivals,
        scale,
    })
}

impl Why {
    pub fn node(&self, id: i64) -> Option<(usize, &Node)> {
        self.lineage.iter().enumerate().find(|(_, n)| n.id == id)
    }
    pub fn group(&self, id: i64) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }
    /// What the steps that arrived in a game are worth taken out together (a group of one: its step).
    pub fn group_worth(&self, id: i64) -> Option<&Worth> {
        let g = self.group(id)?;
        if g.steps.len() == 1 {
            self.steps.get(g.steps[0])?.worth.got()
        } else {
            g.worth.got()
        }
    }
    pub fn measured(&self) -> bool {
        self.baseline.is_some()
    }
    pub fn counts(&self) -> ([usize; 4], usize) {
        let mut c = [0; 4];
        let mut dead = 0;
        for w in self.steps.iter().filter_map(|s| s.worth.got()) {
            c[w.verdict as usize] += 1;
            dead += w.dead as usize;
        }
        (c, dead)
    }
    /// The other steps with the same command text.
    pub fn twins(&self, n: usize) -> Vec<usize> {
        let t = &self.steps[n].text;
        self.steps.iter().filter(|s| s.n != n && &s.text == t && s.kind == self.steps[n].kind).map(|s| s.n).collect()
    }
}

// ---- the list's order -------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    Plan,
    Worth,
    Age,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Filter {
    /// Verdicts shown (all four: everything, measured or not).
    pub verdicts: [bool; 4],
    pub dead_only: bool,
    pub only_game: Option<i64>,
    pub query: String,
}

impl Default for Filter {
    fn default() -> Self {
        Filter { verdicts: [true; 4], dead_only: false, only_game: None, query: String::new() }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Row {
    Head(String),
    Step(usize),
}

fn keeps(st: &Step, f: &Filter) -> bool {
    if let Some(g) = f.only_game {
        if st.origin != g {
            return false;
        }
    }
    if !f.query.is_empty() && !st.text.to_lowercase().contains(&f.query.to_lowercase()) {
        return false;
    }
    match st.worth.got() {
        Some(w) => f.verdicts[w.verdict as usize] && (!f.dead_only || w.dead),
        None => !f.dead_only && f.verdicts.iter().all(|&v| v),
    }
}

/// The rows of the list: in plan order with a heading per lane / the timed steps / the rules, or
/// one flat list by worth (most needed first; `desc`: the ones it is better without first) or by
/// age (oldest first; `desc`: newest first). Not measured goes last when sorted by worth.
pub fn rows(w: &Why, sort: Sort, desc: bool, f: &Filter) -> Vec<Row> {
    let kept: Vec<&Step> = w.steps.iter().filter(|s| keeps(s, f)).collect();
    let mut out = Vec::new();
    match sort {
        Sort::Plan => {
            let mut lanes: Vec<i64> = kept.iter().filter(|s| s.kind == Kind::Lane).map(|s| s.lane).collect();
            lanes.sort();
            lanes.dedup();
            for l in lanes {
                let of: Vec<&&Step> = kept.iter().filter(|s| s.kind == Kind::Lane && s.lane == l).collect();
                let all = w.steps.iter().filter(|s| s.kind == Kind::Lane && s.lane == l).count();
                out.push(Row::Head(heading(&format!("Lane {l}"), of.len(), all, "step")));
                out.extend(of.iter().map(|s| Row::Step(s.n)));
            }
            let mut timed: Vec<&&Step> = kept.iter().filter(|s| s.kind == Kind::Timed).collect();
            if !timed.is_empty() {
                timed.sort_by_key(|s| (s.tick, s.n));
                let all = w.steps.iter().filter(|s| s.kind == Kind::Timed).count();
                out.push(Row::Head(heading("At a set tick", timed.len(), all, "step")));
                out.extend(timed.iter().map(|s| Row::Step(s.n)));
            }
            let rules: Vec<&&Step> = kept.iter().filter(|s| matches!(s.kind, Kind::Rule | Kind::Action)).collect();
            if !rules.is_empty() {
                let all = w.steps.iter().filter(|s| s.kind == Kind::Rule).count();
                let shown = rules.iter().filter(|s| s.kind == Kind::Rule).count();
                out.push(Row::Head(heading("Repeating rules", shown, all, "rule")));
                out.extend(rules.iter().map(|s| Row::Step(s.n)));
            }
        }
        Sort::Worth => {
            let mut v = kept;
            v.sort_by(|a, b| {
                let ka = a.worth.got().map(|x| x.d_score);
                let kb = b.worth.got().map(|x| x.d_score);
                match (ka, kb) {
                    (Some(x), Some(y)) => {
                        let o = x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal);
                        (if desc { o.reverse() } else { o }).then(a.n.cmp(&b.n))
                    }
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => a.n.cmp(&b.n),
                }
            });
            out.extend(v.iter().map(|s| Row::Step(s.n)));
        }
        Sort::Age => {
            let mut v = kept;
            v.sort_by(|a, b| {
                let o = b.back.cmp(&a.back);
                (if desc { o.reverse() } else { o }).then(a.n.cmp(&b.n))
            });
            out.extend(v.iter().map(|s| Row::Step(s.n)));
        }
    }
    out
}

fn heading(name: &str, shown: usize, all: usize, what: &str) -> String {
    let plural = |n: usize| if n == 1 { what.to_string() } else { format!("{what}s") };
    if shown == all {
        format!("{name} · {all} {}", plural(all))
    } else {
        format!("{name} · {shown} of {all} {}", plural(all))
    }
}

/// Round score axis bounds and a step for its grid: (low, high, step).
pub fn axis(lo: f64, hi: f64) -> (f64, f64, f64) {
    let span = (hi - lo).max(1.0);
    let step = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0].into_iter().find(|s| span / s <= 6.0).unwrap_or(100.0);
    let lo = (lo / step).floor() * step;
    let hi = ((hi / step).ceil() * step).max(lo + step);
    (lo, hi, step)
}

/// A dot's radius from how many of today's steps arrived in its game.
pub fn radius(arrived: usize) -> f32 {
    if arrived == 0 {
        3.0
    } else {
        (3.5 + (arrived as f32).sqrt() * 1.35).min(11.0)
    }
}

// ---- reading the files off the interface thread -----------------------------------------------

#[derive(Clone)]
#[allow(dead_code)]
pub struct Entry {
    pub run: String,
    pub game: i64,
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
}

#[derive(Default)]
struct Shared {
    /// What is wanted (run, game) and a counter that changes with it.
    want: Option<(String, i64)>,
    want_gen: u64,
    /// The loaded file for `want`: Ok(Why), Err(no file), or Err(not readable).
    got: Option<(u64, Result<Arc<Why>, Missing>)>,
    files: Vec<Entry>,
    runs_dir: Option<PathBuf>,
    scanned: bool,
}

#[derive(Clone, Debug)]
pub enum Missing {
    NoRuns,
    NoFile(PathBuf),
    Bad(String),
}

fn scan(dir: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    let Ok(runs) = std::fs::read_dir(dir) else { return out };
    for r in runs.flatten() {
        let run = r.file_name().to_string_lossy().to_string();
        let Ok(files) = std::fs::read_dir(r.path().join("why")) else { continue };
        for f in files.flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            if let Some(id) = name.strip_suffix(".json").and_then(|s| s.parse::<i64>().ok()) {
                out.push(Entry { run: run.clone(), game: id, path: f.path(), modified: f.metadata().ok().and_then(|m| m.modified().ok()) });
            }
        }
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out
}

/// The loader: reads the wanted file when it is new or changed (every second while it is shown;
/// the list of files every 10 s).
fn spawn(shared: Arc<Mutex<Shared>>, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let dir = crate::runs::runs_dir();
        shared.lock().unwrap().runs_dir = dir.clone();
        let mut last: Option<(u64, Option<SystemTime>)> = None;
        let mut scanned_at: Option<std::time::Instant> = None;
        loop {
            if scanned_at.is_none_or(|t| t.elapsed() > Duration::from_secs(10)) {
                let files = dir.as_deref().map(scan).unwrap_or_default();
                let mut g = shared.lock().unwrap();
                g.files = files;
                g.scanned = true;
                drop(g);
                scanned_at = Some(std::time::Instant::now());
                wake();
            }
            let (want, gen) = {
                let g = shared.lock().unwrap();
                (g.want.clone(), g.want_gen)
            };
            if let Some((run, game)) = want {
                let res: Option<Result<Arc<Why>, Missing>> = match &dir {
                    None => (last.map(|l| l.0) != Some(gen)).then_some(Err(Missing::NoRuns)),
                    Some(d) => {
                        let p = d.join(&run).join("why").join(format!("{game}.json"));
                        let m = std::fs::metadata(&p).ok().and_then(|m| m.modified().ok());
                        if last == Some((gen, m)) {
                            None
                        } else {
                            last = Some((gen, m));
                            Some(match std::fs::read(&p) {
                                Err(_) => Err(Missing::NoFile(p.clone())),
                                Ok(b) => serde_json::from_slice::<Value>(&b).map_err(|e| Missing::Bad(e.to_string())).and_then(|v| parse(&v).map_err(Missing::Bad)).map(Arc::new),
                            })
                        }
                    }
                };
                if let Some(r) = res {
                    if dir.is_none() {
                        last = Some((gen, None));
                    }
                    let mut g = shared.lock().unwrap();
                    if g.want_gen == gen {
                        g.got = Some((gen, r));
                    }
                    drop(g);
                    wake();
                }
            }
            std::thread::sleep(Duration::from_millis(1000));
        }
    });
}

// ---- the tab ----------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    None,
    Step(usize),
    Game(i64),
}

pub struct WhyTab {
    shared: Arc<Mutex<Shared>>,
    started: bool,
    sort: Sort,
    desc: bool,
    filter: Filter,
    pick: Pick,
    /// Rows for (data, sort, desc, filter): worked out again only when one of them changes.
    cache: Option<(usize, Sort, bool, Filter, Arc<Vec<Row>>)>,
    scroll_to: Option<usize>,
    pids: String,
    /// Where the missing file was looked for (the empty state says so).
    looked: Option<String>,
}

impl WhyTab {
    pub fn new() -> WhyTab {
        let mut t = WhyTab {
            shared: Arc::new(Mutex::new(Shared::default())),
            started: false,
            sort: Sort::Plan,
            desc: false,
            filter: Filter::default(),
            pick: Pick::None,
            cache: None,
            scroll_to: None,
            pids: "P1 P2".into(),
            looked: None,
        };
        // (For pictures of the tab: --why RUN:GAME, --why-step N, --why-game ID, --why-sort worth|age.)
        if let Some((run, id)) = arg("--why").and_then(|w| w.rsplit_once(':').and_then(|(r, i)| Some((r.to_string(), i.parse::<i64>().ok()?)))) {
            t.want(run, id);
        }
        if let Some(n) = arg("--why-step").and_then(|n| n.parse().ok()) {
            t.pick = Pick::Step(n);
        } else if let Some(g) = arg("--why-game").and_then(|n| n.parse().ok()) {
            t.pick = Pick::Game(g);
        }
        match arg("--why-sort").as_deref() {
            Some("worth") => t.sort = Sort::Worth,
            Some("age") => t.sort = Sort::Age,
            _ => {}
        }
        if flag("--why-dead") {
            t.filter.dead_only = true;
        }
        t
    }

    /// Show the why of this game (the file is read off the interface thread).
    pub fn want(&mut self, run: String, game: i64) {
        let mut g = self.shared.lock().unwrap();
        if g.want.as_ref() == Some(&(run.clone(), game)) {
            return;
        }
        g.want = Some((run, game));
        g.want_gen += 1;
        g.got = None;
        drop(g);
        self.pick = Pick::None;
        self.filter.only_game = None;
        self.cache = None;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if !self.started {
            self.started = true;
            let ctx = ui.ctx().clone();
            spawn(self.shared.clone(), move || ctx.request_repaint());
        }
        let (want, got, files, scanned) = {
            let mut g = self.shared.lock().unwrap();
            if g.want.is_none() && g.scanned {
                // Nothing asked for: the newest why file there is.
                if let Some(e) = g.files.first().cloned() {
                    g.want = Some((e.run, e.game));
                    g.want_gen += 1;
                }
            }
            (g.want.clone(), g.got.as_ref().map(|x| x.1.clone()), g.files.clone(), g.scanned)
        };
        let area = ui.available_rect_before_wrap().shrink2(egui::vec2(14.0, 10.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::LEFT)));
        let ui = &mut child;
        self.picker(ui, want.as_ref(), &files, got.as_ref().and_then(|g| g.as_ref().ok()).cloned());
        ui.add_space(8.0);
        let Some((run, game)) = want else {
            let text = if scanned { "No game's why has been worked out yet." } else { "Looking for why files..." };
            self.empty(ui, text, None);
            return;
        };
        match got {
            None => {
                ui.label(RichText::new("Reading...").color(DIM));
            }
            Some(Err(Missing::NoRuns)) => self.empty(ui, "The trainer's runs folder was not found (start the console with --runs DIR).", None),
            Some(Err(Missing::NoFile(p))) => {
                self.looked = Some(p.display().to_string());
                self.empty(ui, &format!("Run {run}, game {}: its why has not been worked out yet.", commas(game)), Some((&run, game)));
            }
            Some(Err(Missing::Bad(e))) => self.empty(ui, &format!("The why file of run {run}, game {} could not be read: {e}", commas(game)), Some((&run, game))),
            Some(Ok(w)) => self.view(ui, &w),
        }
    }

    fn picker(&mut self, ui: &mut egui::Ui, want: Option<&(String, i64)>, files: &[Entry], w: Option<Arc<Why>>) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Why is each step in the plan?").size(20.0).strong());
            ui.add_space(12.0);
            let current = want.map(|(r, g)| format!("{r} · game {}", commas(*g))).unwrap_or_else(|| "choose a game".into());
            let mut chosen = None;
            egui::ComboBox::from_id_salt("why-pick").selected_text(current).width(240.0).show_ui(ui, |ui| {
                if files.is_empty() {
                    ui.label(RichText::new("no why files yet").color(DIM));
                }
                for e in files {
                    let on = want.is_some_and(|(r, g)| r == &e.run && *g == e.game);
                    if ui.selectable_label(on, format!("{} · game {}", e.run, commas(e.game))).clicked() {
                        chosen = Some((e.run.clone(), e.game));
                    }
                }
            });
            if let Some((r, g)) = chosen {
                self.want(r, g);
            }
            if let Some(w) = &w {
                ui.add_space(10.0);
                ui.label(RichText::new(format!("worked out {}", w.made)).color(DIM).small());
            }
        });
    }

    fn empty(&mut self, ui: &mut egui::Ui, text: &str, game: Option<(&str, i64)>) {
        let r = ui.available_rect_before_wrap();
        let card = Rect::from_center_size(r.center() - egui::vec2(0.0, r.height() * 0.12), egui::vec2(760.0_f32.min(r.width()), 260.0));
        ui.painter().rect_filled(card, 10.0_f32, CARD);
        ui.painter().rect_stroke(card, 10.0_f32, Stroke::new(1.0_f32, LINE));
        let mut c = ui.new_child(egui::UiBuilder::new().max_rect(card.shrink(24.0)).layout(egui::Layout::top_down(egui::Align::LEFT)));
        c.label(RichText::new(text).size(17.0).color(FG));
        if let Some((run, id)) = game {
            c.add_space(10.0);
            c.label(RichText::new("To work it out, in WSL in the trainer's folder (~/inf1nite-lo0p/shc):").color(DIM));
            c.add_space(6.0);
            let history = format!("python3 -m shctrain.why {run} {id}");
            self.command(&mut c, &history, "The history of every step, from the run's log: a few seconds, no game window.");
            c.add_space(8.0);
            c.horizontal(|ui| {
                ui.label(RichText::new("game windows to play in:").color(DIM).small());
                ui.add(egui::TextEdit::singleline(&mut self.pids).desired_width(120.0).font(FontId::monospace(13.0)));
            });
            let worth = format!("python3 -m shctrain.why {run} {id} --worth --pids {}", self.pids.trim());
            self.command(&mut c, &worth, "Also what each step is worth today: the plan is played once with each step taken out (about 10 s a game per window).");
            if let Some(p) = self.looked.take() {
                c.add_space(10.0);
                c.label(RichText::new(format!("The console reads {p}")).color(DIM.gamma_multiply(0.8)).small());
            }
        }
    }

    fn command(&self, ui: &mut egui::Ui, cmd: &str, about: &str) {
        ui.horizontal(|ui| {
            let r = ui.add(egui::Button::new(RichText::new("Copy").small()).min_size(egui::vec2(52.0, 22.0))).on_hover_text("Copy the command");
            if r.clicked() {
                ui.ctx().copy_text(cmd.to_string());
            }
            ui.label(RichText::new(cmd).font(FontId::monospace(13.5)).color(Color32::WHITE));
        });
        ui.label(RichText::new(about).color(DIM).small());
    }

    fn view(&mut self, ui: &mut egui::Ui, w: &Arc<Why>) {
        self.summary(ui, w);
        ui.add_space(6.0);
        self.chain(ui, w);
        ui.add_space(8.0);
        // The list on the left, the chosen step's story on the right.
        let rest = ui.available_rect_before_wrap();
        let side = 400.0_f32.min(rest.width() * 0.4);
        let list = Rect::from_min_max(rest.min, egui::pos2(rest.max.x - side - 14.0, rest.max.y));
        let detail = Rect::from_min_max(egui::pos2(rest.max.x - side, rest.min.y), rest.max);
        let mut lu = ui.new_child(egui::UiBuilder::new().max_rect(list).layout(egui::Layout::top_down(egui::Align::LEFT)));
        self.list(&mut lu, w);
        ui.painter().rect_filled(detail, 8.0_f32, CARD);
        ui.painter().rect_stroke(detail, 8.0_f32, Stroke::new(1.0_f32, LINE));
        let mut du = ui.new_child(egui::UiBuilder::new().max_rect(detail.shrink(16.0)).layout(egui::Layout::top_down(egui::Align::LEFT)));
        self.detail(&mut du, w);
        ui.allocate_rect(rest, Sense::hover());
    }

    /// The game in figures, and how the measurement went.
    fn summary(&self, ui: &mut egui::Ui, w: &Why) {
        ui.horizontal(|ui| {
            let fig = |ui: &mut egui::Ui, label: &str, value: String, c: Color32, width: f32| {
                ui.allocate_ui_with_layout(egui::vec2(width, 44.0), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    ui.set_min_width(width);
                    ui.label(RichText::new(label).color(DIM).small());
                    ui.label(RichText::new(value).color(c).size(20.0));
                });
            };
            fig(ui, "run", w.run.clone(), FG, 110.0);
            fig(ui, "game", commas(w.id), FG, 90.0);
            // (why.py scores every plan by gold and people against your game, whatever the run's own
            // score is: said when the run counts another way.)
            let own = crate::score::of_run(&w.run);
            let yours = crate::score::Scale::yours();
            let label = if own.same(&yours) { own.label.clone() } else { format!("{} (not {}'s own)", yours.label, w.run) };
            let r = ui.allocate_ui(egui::vec2(150.0, 44.0), |ui| fig(ui, &label, format!("{:.2}", w.score), crate::TRAIN, 150.0)).response;
            if !own.same(&yours) {
                r.on_hover_text(format!("The why tool counts gold and people against your game ({}). {} counts {}: {}", yours.long, w.run, own.label, own.long));
            }
            fig(ui, "gold", commas(w.gold), FG, 90.0);
            fig(ui, "people", w.people.to_string(), FG, 80.0);
            fig(ui, "generations", (w.lineage.len() - 1).to_string(), FG, 100.0);
            let steps = w.steps.iter().filter(|s| s.kind != Kind::Rule).count();
            let rules = w.steps.iter().filter(|s| s.kind == Kind::Rule).count();
            fig(ui, "steps", if rules > 0 { format!("{steps} + {rules} rules") } else { steps.to_string() }, FG, 140.0);
            ui.add_space(8.0);
            // How the measurement went, in a fixed width.
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 44.0), egui::Layout::top_down(egui::Align::LEFT), |ui| match (&w.baseline, w.progress) {
                (None, _) => {
                    ui.label(RichText::new("what each step is worth today").color(DIM).small());
                    ui.label(RichText::new(format!("not measured: python3 -m shctrain.why {} {} --worth --pids ...", w.run, w.id)).color(DIM));
                }
                (Some(b), p) => {
                    let (done, total, finished) = p.unwrap_or((0, 0, true));
                    let head = if finished { format!("measured: the plan played {} times, once with each part taken out", commas(total + 2)) } else { format!("measuring: {done} of {total} plays") };
                    ui.label(RichText::new(head).color(DIM).small());
                    ui.horizontal(|ui| {
                        if !finished {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(160.0, 8.0), Sense::hover());
                            ui.painter().rect_filled(r, 4.0_f32, LINE);
                            let k = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                            ui.painter().rect_filled(Rect::from_min_size(r.min, egui::vec2(r.width() * k, r.height())), 4.0_f32, ACCENT);
                        }
                        let base = format!("played again: {} gold, {} people, score {:.2}", commas(b.gold), b.people, b.score);
                        if b.same_as_log {
                            ui.label(RichText::new(base + " (as logged)").color(FG));
                        } else {
                            ui.label(RichText::new(base).color(RESEARCH)).on_hover_text(format!(
                                "The log has {} gold, {} people (score {:.2}) for this plan; played again it gives this. \
                                 Every figure below is against the game as it plays now.{}",
                                commas(b.logged.0),
                                b.logged.1,
                                b.logged.2,
                                if b.repeats { " Two plays of it agreed." } else { " Two plays of it differed: small differences may be noise." }
                            ));
                            ui.label(RichText::new(format!("(logged {:.2})", b.logged.2)).color(DIM));
                        }
                    });
                }
            });
        });
    }

    /// The line of games as the score path.
    fn chain(&mut self, ui: &mut egui::Ui, w: &Why) {
        let n = w.lineage.len();
        let height = 200.0;
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 8.0_f32, CARD);
        p.rect_stroke(rect, 8.0_f32, Stroke::new(1.0_f32, LINE));
        p.text(rect.min + egui::vec2(14.0, 10.0), Align2::LEFT_TOP, "The line of games that led to it", FontId::proportional(14.0), FG);
        p.text(
            rect.min + egui::vec2(260.0, 11.0),
            Align2::LEFT_TOP,
            "oldest on the left, today on the right · the score of each game · a dot's size: how many of today's steps arrived in it · a diamond: a cross with a second plan the log does not name",
            FontId::proportional(12.0),
            DIM,
        );
        let plot = Rect::from_min_max(rect.min + egui::vec2(52.0, 38.0), rect.max - egui::vec2(24.0, 40.0));
        let (lo, hi, step) = axis(w.lineage.iter().map(|c| c.score).fold(f64::MAX, f64::min), w.lineage.iter().map(|c| c.score).fold(f64::MIN, f64::max));
        let y = |s: f64| plot.max.y - ((s - lo) / (hi - lo)) as f32 * plot.height();
        let x = |k: usize| if n < 2 { plot.center().x } else { plot.min.x + k as f32 * plot.width() / (n - 1) as f32 };
        let mut t = lo;
        while t <= hi + 1e-9 {
            p.line_segment([egui::pos2(plot.min.x, y(t)), egui::pos2(plot.max.x, y(t))], Stroke::new(1.0_f32, LINE));
            p.text(egui::pos2(plot.min.x - 8.0, y(t)), Align2::RIGHT_CENTER, format!("{t:.0}"), FontId::monospace(11.0), DIM);
            t += step;
        }
        // Generations back, along the bottom.
        let every = [1usize, 2, 5, 10, 20, 50, 100, 200, 500].into_iter().find(|e| n / e <= 12).unwrap_or(1000);
        for k in 0..n {
            let back = n - 1 - k;
            if back % every == 0 {
                let label = if back == 0 { "today".to_string() } else { format!("−{back}") };
                p.text(egui::pos2(x(k), plot.max.y + 8.0), Align2::CENTER_TOP, label, FontId::monospace(11.0), DIM);
            }
        }
        p.text(egui::pos2(plot.min.x - 8.0, plot.max.y + 8.0), Align2::RIGHT_TOP, "back", FontId::proportional(11.0), DIM);
        // The chosen game and the one under the pointer.
        let chosen = match self.pick {
            Pick::Step(k) => w.steps.get(k).map(|s| s.origin),
            Pick::Game(g) => Some(g),
            Pick::None => None,
        };
        let hover = resp.hover_pos().filter(|p| rect.contains(*p)).map(|p| {
            let k = if n < 2 { 0.0 } else { ((p.x - plot.min.x) / (plot.width() / (n - 1) as f32)).round() };
            k.clamp(0.0, (n - 1) as f32) as usize
        });
        if let Some(k) = chosen.and_then(|g| w.node(g)).map(|(k, _)| k) {
            p.line_segment([egui::pos2(x(k), plot.min.y - 4.0), egui::pos2(x(k), plot.max.y)], Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.7)));
        }
        if let Some(k) = hover {
            p.line_segment([egui::pos2(x(k), plot.min.y - 4.0), egui::pos2(x(k), plot.max.y)], Stroke::new(1.0_f32, DIM.gamma_multiply(0.5)));
        }
        // Today's score, for comparing the way there.
        let today = y(w.lineage[n - 1].score);
        p.line_segment([egui::pos2(plot.min.x, today), egui::pos2(plot.max.x, today)], Stroke::new(1.0_f32, crate::TRAIN.gamma_multiply(0.25)));
        // The path: rises light, falls dimmer (a child may come from a lower town of another kind).
        let pts: Vec<Pos2> = (0..n).map(|k| egui::pos2(x(k), y(w.lineage[k].score))).collect();
        for k in 1..n {
            let up = w.lineage[k].score >= w.lineage[k - 1].score;
            p.line_segment([pts[k - 1], pts[k]], Stroke::new(if up { 2.0_f32 } else { 1.4 }, if up { Color32::from_rgb(0xc8, 0xcd, 0xd6) } else { Color32::from_rgb(0x6b, 0x71, 0x7c) }));
        }
        for (k, c) in w.lineage.iter().enumerate() {
            let arrived = w.arrivals.get(&c.id).copied().unwrap_or(0);
            let r = radius(arrived);
            let fill = if arrived == 0 {
                CARD
            } else {
                match w.group_worth(c.id) {
                    Some(gw) => gw.verdict.colour(),
                    None => UNMEASURED,
                }
            };
            let edge = if arrived == 0 { NONE } else if fill == UNMEASURED { FG } else { fill };
            if c.crossed() {
                let d = r + 1.5;
                let pt = pts[k];
                let poly = vec![pt + egui::vec2(0.0, -d), pt + egui::vec2(d, 0.0), pt + egui::vec2(0.0, d), pt + egui::vec2(-d, 0.0)];
                p.add(egui::Shape::convex_polygon(poly, fill, Stroke::new(1.5_f32, if arrived == 0 { NONE } else { Color32::WHITE.gamma_multiply(0.8) })));
            } else {
                p.circle(pts[k], r, fill, Stroke::new(1.5_f32, edge));
            }
            if chosen == Some(c.id) {
                p.circle_stroke(pts[k], r + 4.0, Stroke::new(2.0_f32, Color32::WHITE));
            } else if hover == Some(k) {
                p.circle_stroke(pts[k], r + 3.0, Stroke::new(1.5_f32, FG.gamma_multiply(0.6)));
            }
        }
        // The first and the last game by name.
        let first = &w.lineage[0];
        p.text(pts[0] + egui::vec2(0.0, -radius(w.arrivals.get(&first.id).copied().unwrap_or(0)) - 6.0), Align2::LEFT_BOTTOM, format!("game {}", commas(first.id)), FontId::proportional(11.0), DIM);
        let last = &w.lineage[n - 1];
        p.text(pts[n - 1] + egui::vec2(-4.0, -radius(w.arrivals.get(&last.id).copied().unwrap_or(0)) - 6.0), Align2::RIGHT_BOTTOM, format!("game {}  {:.2}", commas(last.id), last.score), FontId::proportional(12.0), FG);
        // Legend at the bottom right: the dot colours.
        let mut lx = rect.max.x - 16.0;
        let ly = rect.max.y - 12.0;
        let legend: Vec<(Color32, &str)> = if w.measured() {
            Verdict::ALL.iter().rev().map(|v| (v.colour(), v.label())).chain([(UNMEASURED, "not measured yet")]).filter(|(c, _)| *c != UNMEASURED || w.lineage.iter().any(|n| w.arrivals.contains_key(&n.id) && w.group_worth(n.id).is_none())).collect()
        } else {
            vec![(UNMEASURED, "today's steps arrived here")]
        };
        for (c, label) in legend {
            let g = p.layout_no_wrap(label.to_string(), FontId::proportional(11.0), DIM);
            lx -= g.size().x;
            p.galley(egui::pos2(lx, ly - g.size().y / 2.0), g, DIM);
            lx -= 10.0;
            p.circle(egui::pos2(lx, ly), 4.0, c, Stroke::new(1.0_f32, if c == UNMEASURED { FG } else { c }));
            lx -= 16.0;
        }
        if w.measured() {
            let g = p.layout_no_wrap("dot colour: its arrivals taken out together".to_string(), FontId::proportional(11.0), DIM);
            lx -= g.size().x;
            p.galley(egui::pos2(lx, ly - g.size().y / 2.0), g, DIM);
        }
        if let Some(k) = hover {
            let c = &w.lineage[k];
            let resp = resp.clone().on_hover_cursor(CursorIcon::PointingHand);
            resp.on_hover_ui_at_pointer(|ui| self.node_tip(ui, w, k, c));
        }
        if resp.clicked() {
            if let Some(k) = hover {
                let id = w.lineage[k].id;
                self.pick = if self.pick == Pick::Game(id) { Pick::None } else { Pick::Game(id) };
                if self.filter.only_game.is_some() {
                    self.filter.only_game = if let Pick::Game(g) = self.pick { Some(g) } else { None };
                }
            }
        }
    }

    fn node_tip(&self, ui: &mut egui::Ui, w: &Why, k: usize, c: &Node) {
        ui.set_max_width(380.0);
        ui.label(RichText::new(format!("game {}", commas(c.id))).strong());
        let before = if k > 0 { Some(w.lineage[k - 1].score) } else { None };
        let mut line = match before {
            Some(b) => format!("score {:.2} to {:.2}", b, c.score),
            None => format!("score {:.2} (the oldest game in the log's line)", c.score),
        };
        line += &format!(" · {} gold · {} people", commas(c.gold), c.people);
        ui.label(line);
        ui.label(RichText::new(format!("{} back", if c.back == 0 { "today: 0 generations".into() } else { format!("{} generations", c.back) })).color(DIM));
        if let (Some(a), Some(r)) = (c.added, c.removed) {
            ui.label(format!("changed from its parent: {a} parts added, {r} taken out"));
        }
        ui.label(RichText::new(format!("made by: {}", if c.ops.is_empty() { "-".into() } else { c.ops.join(", ") })).color(DIM));
        let arrived = w.arrivals.get(&c.id).copied().unwrap_or(0);
        ui.label(format!("{} of today's steps arrived here", arrived));
        if let Some(gw) = w.group_worth(c.id) {
            ui.label(RichText::new(format!("all of them taken out: score {:+.2} ({})", gw.d_score, gw.verdict.label())).color(gw.verdict.colour()));
        }
        ui.label(RichText::new("Click: show the steps that arrived here").color(DIM).small());
    }

    fn rows(&mut self, w: &Arc<Why>) -> Arc<Vec<Row>> {
        let id = Arc::as_ptr(w) as usize;
        if let Some((i, s, d, f, r)) = &self.cache {
            if *i == id && *s == self.sort && *d == self.desc && *f == self.filter {
                return r.clone();
            }
        }
        let r = Arc::new(rows(w, self.sort, self.desc, &self.filter));
        self.cache = Some((id, self.sort, self.desc, self.filter.clone(), r.clone()));
        r
    }

    fn list(&mut self, ui: &mut egui::Ui, w: &Arc<Why>) {
        // Filters: fixed widths, so nothing moves as counts change.
        let (counts, dead) = w.counts();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let all = self.filter.verdicts.iter().all(|&v| v) && !self.filter.dead_only;
            if chip(ui, all, None, "All", &format!("{:>3}", w.steps.len()), FG, 78.0).on_hover_text("Every step").clicked() {
                self.filter.verdicts = [true; 4];
                self.filter.dead_only = false;
            }
            for v in Verdict::ALL {
                let on = self.filter.verdicts[v as usize] && !all;
                let r = chip(ui, on, Some(v), v.label(), &format!("{:>3}", counts[v as usize]), v.colour(), 132.0);
                let r = r.on_hover_text(format!("Only the steps that are \"{}\": {}", v.label(), v.about()));
                if r.clicked() {
                    if all {
                        self.filter.verdicts = [false; 4];
                    }
                    self.filter.dead_only = false;
                    self.filter.verdicts[v as usize] = !self.filter.verdicts[v as usize];
                    if !self.filter.verdicts.iter().any(|&x| x) {
                        self.filter.verdicts = [true; 4];
                    }
                }
            }
            let r = chip(ui, self.filter.dead_only, None, "dead weight", &format!("{dead:>3}"), NONE, 128.0)
                .on_hover_text("Only the steps whose removal changes nothing at all: the same gold and the same people");
            if r.clicked() {
                self.filter.dead_only = !self.filter.dead_only;
                if self.filter.dead_only {
                    self.filter.verdicts = [true; 4];
                }
            }
            ui.add_space(6.0);
            egui::Frame::none().fill(CARD).stroke(Stroke::new(1.0_f32, LINE)).rounding(13.0_f32).inner_margin(egui::Margin::symmetric(10.0, 4.0)).show(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.filter.query).hint_text("find a command").desired_width(150.0).frame(false));
            });
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new("sort").color(DIM).small());
            for (s, label, again, tip) in [
                (Sort::Plan, "plan order", "plan order", "Lane by lane, then the steps at a set tick, then the rules"),
                (Sort::Worth, "most needed first", "better without first", "By what the plan loses without the step (click again: the other way round)"),
                (Sort::Age, "oldest first", "newest first", "By how many games back the step arrived (click again: the other way round)"),
            ] {
                let on = self.sort == s;
                let text = if on && self.desc { again } else { label };
                let r = chip(ui, on, None, text, "", ACCENT, 158.0).on_hover_text(tip);
                if r.clicked() {
                    if self.sort == s {
                        self.desc = !self.desc;
                    } else {
                        self.sort = s;
                        self.desc = false;
                    }
                }
            }
            ui.add_space(10.0);
            let game = match self.pick {
                Pick::Game(g) => Some(g),
                Pick::Step(k) => w.steps.get(k).map(|s| s.origin),
                Pick::None => None,
            };
            let on = self.filter.only_game.is_some();
            let label = match (self.filter.only_game, game) {
                (Some(g), _) => format!("only from game {}  ✕", commas(g)),
                (None, Some(g)) => format!("only from game {}", commas(g)),
                (None, None) => "only from the chosen game".to_string(),
            };
            let r = if on || game.is_some() {
                chip(ui, on, None, &label, "", ACCENT, 230.0).on_hover_text("Only the steps that arrived in the game chosen on the line above")
            } else {
                ui.add_sized([230.0, 26.0], egui::Label::new(RichText::new(label).color(DIM.gamma_multiply(0.6))).selectable(false))
            };
            if r.clicked() {
                self.filter.only_game = if on { None } else { game };
            }
        });
        ui.add_space(4.0);
        let rows = self.rows(w);
        // The heading row of the columns.
        let width = ui.available_width();
        let cols = Cols::new(width);
        let (hr, _) = ui.allocate_exact_size(egui::vec2(width, 20.0), Sense::hover());
        let hp = ui.painter_at(hr);
        let head = |x: f32, text: &str, right: bool| {
            let (pos, al) = if right { (egui::pos2(hr.min.x + x, hr.center().y), Align2::RIGHT_CENTER) } else { (egui::pos2(hr.min.x + x, hr.center().y), Align2::LEFT_CENTER) };
            hp.text(pos, al, text, FontId::proportional(12.0), DIM);
        };
        head(cols.verdict, "worth today", false);
        head(cols.place, "where", false);
        head(cols.cmd, "command", false);
        head(cols.since + cols.since_w, "since game", true);
        head(cols.back + cols.back_w, "back", true);
        head(cols.then, "score then", false);
        head(cols.bar, "without it: score", false);
        head(cols.gold + cols.gold_w, "gold", true);
        head(cols.people + cols.people_w, "people", true);
        ui.painter().line_segment([egui::pos2(hr.min.x, hr.max.y), egui::pos2(hr.max.x, hr.max.y)], Stroke::new(1.0_f32, LINE));
        if rows.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new("No step matches the filters.").color(DIM));
            return;
        }
        let row_h = 24.0;
        let mut scroll = egui::ScrollArea::vertical().id_salt("why-rows").auto_shrink([false, false]);
        if let Some(k) = self.scroll_to.take() {
            if let Some(at) = rows.iter().position(|r| *r == Row::Step(k)) {
                let spacing = ui.spacing().item_spacing.y;
                scroll = scroll.vertical_scroll_offset(((at as f32) * (row_h + spacing) - 120.0).max(0.0));
            }
        }
        let chosen_game = match self.pick {
            Pick::Game(g) => Some(g),
            Pick::Step(k) => w.steps.get(k).map(|s| s.origin),
            Pick::None => None,
        };
        let mut clicked = None;
        scroll.show_rows(ui, row_h, rows.len(), |ui, range| {
            for row in &rows[range] {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(width, row_h), if matches!(row, Row::Step(_)) { Sense::click() } else { Sense::hover() });
                let p = ui.painter_at(r);
                match row {
                    Row::Head(text) => {
                        p.text(egui::pos2(r.min.x + 4.0, r.max.y - 5.0), Align2::LEFT_BOTTOM, text, FontId::proportional(13.0), RESEARCH.gamma_multiply(0.95));
                        p.line_segment([egui::pos2(r.min.x, r.max.y - 1.0), egui::pos2(r.max.x, r.max.y - 1.0)], Stroke::new(1.0_f32, LINE));
                    }
                    Row::Step(k) => {
                        let st = &w.steps[*k];
                        let sel = self.pick == Pick::Step(*k);
                        let bg = if sel {
                            ROW_SEL
                        } else if chosen_game == Some(st.origin) {
                            ROW_GAME
                        } else if resp.hovered() {
                            ROW_HOVER
                        } else {
                            Color32::TRANSPARENT
                        };
                        p.rect_filled(r, 3.0_f32, bg);
                        if sel {
                            p.rect_filled(Rect::from_min_size(r.min, egui::vec2(3.0, r.height())), 1.0_f32, ACCENT);
                        }
                        draw_row(&p, r, &cols, st, w);
                        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            clicked = Some(*k);
                        }
                    }
                }
            }
        });
        if let Some(k) = clicked {
            self.pick = if self.pick == Pick::Step(k) { Pick::None } else { Pick::Step(k) };
        }
    }

    /// The chosen step's (or game's) story.
    fn detail(&mut self, ui: &mut egui::Ui, w: &Arc<Why>) {
        egui::ScrollArea::vertical().id_salt("why-detail").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            match self.pick {
                Pick::Step(k) if k < w.steps.len() => self.step_story(ui, w, k),
                Pick::Game(g) => self.game_story(ui, w, g),
                _ => {
                    ui.label(RichText::new("Choose a step in the list, or a game on the line.").color(DIM).size(15.0));
                    ui.add_space(10.0);
                    ui.label(RichText::new("The bot does not reason about a step: a step is in the plan because a change put it there in some earlier game, and that game was kept. Each step here is followed back to the game that first had it. Identical steps are told apart: each has its own history.").color(DIM));
                    if w.measured() {
                        ui.add_space(6.0);
                        ui.label(RichText::new("What a step is worth today: the plan was played again once with it taken out.").color(DIM));
                        ui.add_space(6.0);
                        for v in Verdict::ALL {
                            badge_line(ui, v, RichText::new(v.about()).color(DIM));
                        }
                        ui.label(RichText::new("Dead weight: taking it out changes nothing at all, gold and people the same.").color(DIM));
                    }
                }
            }
        });
    }

    fn step_story(&mut self, ui: &mut egui::Ui, w: &Arc<Why>, k: usize) {
        let st = &w.steps[k];
        let what = match st.kind {
            Kind::Lane => format!("Lane {}, step {} of {}", st.lane, st.pos + 1, w.steps.iter().filter(|s| s.kind == Kind::Lane && s.lane == st.lane).count()),
            Kind::Timed => format!("At tick {}", commas(st.tick)),
            Kind::Rule => format!("Repeating rule {}", st.rule),
            Kind::Action => format!("Rule {}, action {}", st.rule, st.pos + 1),
        };
        ui.label(RichText::new(what).color(DIM));
        ui.label(RichText::new(&st.text).font(FontId::monospace(14.5)).color(Color32::WHITE));
        ui.add_space(8.0);
        section(ui, "How it got here");
        let o = w.node(st.origin).map(|x| x.1);
        let then = match st.before {
            Some(b) => format!("score {:.2} to {:.2}", b, st.after),
            None => format!("score {:.2}: the oldest game in the line, so where it came from before is not in the log", st.after),
        };
        let ops = if st.origin_ops.is_empty() { "-".to_string() } else { st.origin_ops.join(", ") };
        story_line(ui, ACCENT, &format!("Arrived in game {}", commas(st.origin)), &format!("{} generations back · made by {}", st.back, ops));
        story_line(ui, DIM, &then, "");
        if o.is_some_and(|o| o.crossed()) {
            story_line(ui, DIM, "That game crossed two plans", "a step can come from the second plan, which the log does not name");
        }
        if let Some(since) = st.settings_since {
            if since != st.origin {
                story_line(ui, DIM, &format!("Its settings as they are now since game {}", commas(since)), "when / every / times");
            }
        }
        if st.back > 0 {
            story_line(ui, DIM, &format!("Kept through {} later games to game {}", st.back, commas(w.id)), "");
        }
        ui.add_space(4.0);
        if ui.add(egui::Button::new(format!("Game {}'s story", commas(st.origin))).small()).on_hover_text("Choose its game on the line above: what made it, and every step of today that arrived in it").clicked() {
            self.pick = Pick::Game(st.origin);
        }
        let twins = w.twins(k);
        if !twins.is_empty() {
            ui.add_space(6.0);
            section(ui, &format!("{} more identical step{} in the plan", twins.len(), if twins.len() == 1 { "" } else { "s" }));
            for t in twins.iter().take(12) {
                let s2 = &w.steps[*t];
                let r = ui.add(egui::Label::new(RichText::new(format!("{:<14} since game {:>6}", s2.place(), commas(s2.origin))).font(FontId::monospace(12.5)).color(FG)).selectable(false).sense(Sense::click()));
                let r = r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Choose this one");
                if r.clicked() {
                    self.pick = Pick::Step(*t);
                    self.scroll_to = Some(*t);
                }
            }
        }
        ui.add_space(8.0);
        section(ui, "What it is worth today");
        match (&st.worth, &w.baseline) {
            (_, None) => {
                ui.label(RichText::new("Not measured. With game windows: python3 -m shctrain.why RUN GAME --worth --pids ...").color(DIM));
            }
            (Measured::Not, Some(_)) => {
                ui.label(RichText::new(if st.kind == Kind::Action { "Not played on its own (its rule has one action: see the rule)." } else { "Not played yet." }).color(DIM));
            }
            (Measured::Failed(e), _) => {
                ui.label(RichText::new(format!("Could not be played: {e}")).color(HURTS));
            }
            (Measured::Got(x), Some(b)) => {
                badge_line(ui, x.verdict, RichText::new(x.verdict.about()).color(DIM));
                if x.dead {
                    ui.label(RichText::new("Dead weight: the plan gives exactly the same game without it.").color(FG));
                }
                compare(ui, "gold", b.gold, x.gold);
                compare(ui, "people", b.people, x.people);
                ui.horizontal(|ui| {
                    ui.add_sized([70.0, 18.0], egui::Label::new(RichText::new("score").color(DIM)));
                    ui.label(RichText::new(format!("{:.2} → {:.2}", b.score, x.score)).font(FontId::monospace(13.5)));
                    ui.label(RichText::new(signed(x.d_score, 2)).font(FontId::monospace(13.5)).color(delta_colour(x.d_score)));
                });
                if !x.also.is_empty() {
                    ui.label(RichText::new(format!("To keep the plan valid, taking it out also changed {} more command{}:", x.also.len(), if x.also.len() == 1 { "" } else { "s" })).color(RESEARCH));
                    for a in x.also.iter().take(8) {
                        ui.label(RichText::new(a).font(FontId::monospace(12.0)).color(DIM));
                    }
                }
                if st.kind == Kind::Rule {
                    ui.label(RichText::new("(The whole rule taken out, all its actions with it.)").color(DIM).small());
                }
            }
        }
        // The steps that came with it.
        if let Some(g) = w.group(st.origin) {
            if g.steps.len() > 1 {
                ui.add_space(8.0);
                section(ui, &format!("It arrived with {} other step{}", g.steps.len() - 1, if g.steps.len() == 2 { "" } else { "s" }));
                if let Some(gw) = g.worth.got() {
                    badge_line(ui, gw.verdict, RichText::new(format!("all {} taken out together: score {:+.2}, gold {:+}, people {:+}", g.steps.len(), gw.d_score, gw.d_gold, gw.d_people)).color(FG));
                }
                let on = self.filter.only_game == Some(st.origin);
                if ui.add(egui::SelectableLabel::new(on, format!("List only the steps from game {}", commas(st.origin)))).clicked() {
                    self.filter.only_game = if on { None } else { Some(st.origin) };
                }
            }
        }
    }

    fn game_story(&mut self, ui: &mut egui::Ui, w: &Arc<Why>, g: i64) {
        let Some((k, c)) = w.node(g) else {
            ui.label(RichText::new(format!("Game {} is not on the line.", commas(g))).color(DIM));
            return;
        };
        ui.label(RichText::new(if c.back == 0 { "Today's game".to_string() } else { format!("{} generations back", c.back) }).color(DIM));
        ui.label(RichText::new(format!("Game {}", commas(c.id))).size(18.0).strong());
        ui.add_space(4.0);
        if k > 0 {
            let b = &w.lineage[k - 1];
            ui.label(format!("score {:.2} to {:.2}  ({:+.2} on game {})", b.score, c.score, c.score - b.score, commas(b.id)));
        } else {
            ui.label(format!("score {:.2} (the oldest game of the line in the log)", c.score));
        }
        ui.label(RichText::new(format!("{} gold · {} people", commas(c.gold), c.people)).color(DIM));
        if let (Some(a), Some(r)) = (c.added, c.removed) {
            ui.label(format!("{a} parts added, {r} taken out against its parent"));
        }
        ui.add_space(6.0);
        section(ui, "Made by");
        ui.label(RichText::new(if c.ops.is_empty() { "-".to_string() } else { c.ops.join(", ") }).color(FG));
        if c.crossed() {
            ui.label(RichText::new("A cross: part of it comes from a second plan the log does not name.").color(DIM).small());
        }
        ui.add_space(6.0);
        let arrived: Vec<usize> = w.steps.iter().filter(|s| s.origin == g).map(|s| s.n).collect();
        section(ui, &format!("{} of today's steps arrived here", arrived.len()));
        if let Some(gw) = w.group_worth(g) {
            badge_line(ui, gw.verdict, RichText::new(format!("taken out together: score {:+.2}, gold {:+}, people {:+}", gw.d_score, gw.d_gold, gw.d_people)).color(FG));
        }
        for n in arrived.iter().take(40) {
            let s2 = &w.steps[*n];
            let r = ui.add(egui::Label::new(RichText::new(format!("{:<14} {}", s2.place(), s2.text)).font(FontId::monospace(12.5)).color(FG)).selectable(false).truncate().sense(Sense::click()));
            if r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Choose this step").clicked() {
                self.pick = Pick::Step(*n);
                self.scroll_to = Some(*n);
            }
        }
        if arrived.len() > 40 {
            ui.label(RichText::new(format!("and {} more", arrived.len() - 40)).color(DIM));
        }
        if !arrived.is_empty() {
            let on = self.filter.only_game == Some(g);
            if ui.add(egui::SelectableLabel::new(on, format!("List only the steps from game {}", commas(g)))).clicked() {
                self.filter.only_game = if on { None } else { Some(g) };
            }
        }
    }
}

impl Default for WhyTab {
    fn default() -> Self {
        WhyTab::new()
    }
}

/// The columns of the list, from the left: x positions and widths.
pub struct Cols {
    pub verdict: f32,
    pub place: f32,
    pub cmd: f32,
    pub cmd_w: f32,
    pub since: f32,
    pub since_w: f32,
    pub back: f32,
    pub back_w: f32,
    pub then: f32,
    pub bar: f32,
    pub bar_w: f32,
    pub gold: f32,
    pub gold_w: f32,
    pub people: f32,
    pub people_w: f32,
}

impl Cols {
    pub fn new(width: f32) -> Cols {
        let fixed = 104.0 + 96.0 + 82.0 + 46.0 + 128.0 + 150.0 + 70.0 + 62.0 + 6.0 * 9.0;
        let cmd_w = (width - fixed).max(160.0);
        let mut x = 6.0;
        let mut next = |w: f32| {
            let at = x;
            x += w + 6.0;
            at
        };
        let verdict = next(104.0);
        let place = next(96.0);
        let cmd = next(cmd_w);
        let since = next(82.0);
        let back = next(46.0);
        let then = next(128.0) + 8.0;
        let bar = next(150.0);
        let gold = next(70.0);
        let people = next(62.0);
        Cols { verdict, place, cmd, cmd_w, since, since_w: 82.0, back, back_w: 46.0, then, bar, bar_w: 150.0, gold, gold_w: 70.0, people, people_w: 62.0 }
    }
}

fn draw_row(p: &egui::Painter, r: Rect, c: &Cols, st: &Step, w: &Why) {
    let y = r.center().y;
    let at = |x: f32| egui::pos2(r.min.x + x, y);
    let mono = FontId::monospace(13.0);
    let small = FontId::proportional(12.5);
    // today
    match &st.worth {
        Measured::Got(x) => {
            let v = x.verdict;
            let pill = Rect::from_min_size(at(c.verdict) - egui::vec2(0.0, 9.0), egui::vec2(96.0, 18.0));
            p.rect_filled(pill, 9.0_f32, v.colour().gamma_multiply(0.18));
            mark(&p, pill.left_center() + egui::vec2(14.0, 0.0), v);
            p.text(pill.left_center() + egui::vec2(26.0, 0.0), Align2::LEFT_CENTER, v.label(), small.clone(), v.colour());
        }
        Measured::Failed(_) => {
            p.text(at(c.verdict + 8.0), Align2::LEFT_CENTER, "not played", small.clone(), HURTS);
        }
        Measured::Not => {
            let t = if w.measured() && st.kind == Kind::Action { "see rule" } else if w.measured() { "waiting" } else { "" };
            p.text(at(c.verdict + 8.0), Align2::LEFT_CENTER, t, small.clone(), DIM);
        }
    }
    // where
    p.text(at(c.place), Align2::LEFT_CENTER, st.place(), small.clone(), DIM);
    // command (indented under its rule)
    let indent = if st.kind == Kind::Action { 18.0 } else { 0.0 };
    let colour = if st.worth.got().is_some_and(|x| x.dead) { FG.gamma_multiply(0.55) } else { FG };
    let g = elide(p, &st.text, mono.clone(), colour, c.cmd_w - indent);
    p.galley(egui::pos2(r.min.x + c.cmd + indent, y - g.size().y / 2.0), g, colour);
    // since game, back
    p.text(at(c.since + c.since_w), Align2::RIGHT_CENTER, commas(st.origin), mono.clone(), FG);
    p.text(at(c.back + c.back_w), Align2::RIGHT_CENTER, st.back.to_string(), mono.clone(), DIM);
    // score then: before → after
    if let Some(b) = st.before {
        let up = st.after >= b;
        p.text(at(c.then), Align2::LEFT_CENTER, format!("{b:>5.1} → {:>5.1}", st.after), mono.clone(), if up { FG.gamma_multiply(0.85) } else { DIM });
    } else {
        p.text(at(c.then), Align2::LEFT_CENTER, format!("  start {:>5.1}", st.after), mono.clone(), DIM);
    }
    // without it: a bar from zero (left of the middle: the score falls without it) and the figure
    if let Some(x) = st.worth.got() {
        let bar_w = 70.0;
        let mid = r.min.x + c.bar + bar_w / 2.0;
        p.line_segment([egui::pos2(mid, y - 8.0), egui::pos2(mid, y + 8.0)], Stroke::new(1.0_f32, LINE));
        if x.d_score != 0.0 && w.scale > 0.0 {
            let len = ((x.d_score.abs() / w.scale) as f32 * (bar_w / 2.0)).max(1.5);
            let rect = if x.d_score < 0.0 { Rect::from_min_max(egui::pos2(mid - len, y - 5.0), egui::pos2(mid, y + 5.0)) } else { Rect::from_min_max(egui::pos2(mid, y - 5.0), egui::pos2(mid + len, y + 5.0)) };
            p.rect_filled(rect, 2.0_f32, x.verdict.colour());
        }
        p.text(egui::pos2(r.min.x + c.bar + c.bar_w, y), Align2::RIGHT_CENTER, signed(x.d_score, 2), mono.clone(), delta_colour(x.d_score));
        p.text(at(c.gold + c.gold_w), Align2::RIGHT_CENTER, signed_int(x.d_gold), mono.clone(), delta_colour(x.d_gold as f64));
        p.text(at(c.people + c.people_w), Align2::RIGHT_CENTER, signed_int(x.d_people), mono.clone(), delta_colour(x.d_people as f64));
    } else {
        p.text(egui::pos2(r.min.x + c.bar + c.bar_w, y), Align2::RIGHT_CENTER, "–", mono.clone(), DIM.gamma_multiply(0.6));
    }
}

/// "+1.25" / "−0.40" / "0" (a real minus sign: the same width as plus in the monospace font).
pub fn signed(v: f64, places: usize) -> String {
    if v.abs() < 0.5 * 10f64.powi(-(places as i32)) {
        return "0".into();
    }
    let t = format!("{:.*}", places, v.abs());
    format!("{}{t}", if v < 0.0 { "−" } else { "+" })
}

pub fn signed_int(v: i64) -> String {
    match v.cmp(&0) {
        std::cmp::Ordering::Equal => "0".into(),
        std::cmp::Ordering::Less => format!("−{}", commas(-v)),
        std::cmp::Ordering::Greater => format!("+{}", commas(v)),
    }
}

/// The score falls without the step (it was worth something): green-blue; rises: red; nothing: grey.
fn delta_colour(d: f64) -> Color32 {
    if d.abs() < 0.005 {
        DIM
    } else if d < 0.0 {
        FG
    } else {
        HURTS
    }
}

fn elide(p: &egui::Painter, text: &str, font: FontId, colour: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, colour);
    job.wrap = egui::text::TextWrapping { max_width: width, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    p.layout_job(job)
}

/// A mark that says the same as the colour (for whoever cannot tell the colours apart): two dots
/// needed, one dot helps, a ring no effect, a triangle pointing down hurts. Drawn, not a font glyph.
pub fn mark(p: &egui::Painter, c: Pos2, v: Verdict) {
    let col = v.colour();
    match v {
        Verdict::Needed => {
            p.circle_filled(c - egui::vec2(3.6, 0.0), 2.8, col);
            p.circle_filled(c + egui::vec2(3.6, 0.0), 2.8, col);
        }
        Verdict::Helps => {
            p.circle_filled(c, 3.2, col);
        }
        Verdict::NoEffect => {
            p.circle_stroke(c, 3.2, Stroke::new(1.3_f32, col));
        }
        Verdict::Hurts => {
            let pts = vec![c + egui::vec2(-4.2, -3.0), c + egui::vec2(4.2, -3.0), c + egui::vec2(0.0, 3.6)];
            let _ = p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
        }
    }
}

fn chip(ui: &mut egui::Ui, on: bool, v: Option<Verdict>, label: &str, count: &str, colour: Color32, width: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(width, 26.0), Sense::click());
    let p = ui.painter_at(r);
    let fill = if on { colour.gamma_multiply(0.16) } else if resp.hovered() { ROW_HOVER } else { Color32::TRANSPARENT };
    p.rect_filled(r, 13.0_f32, fill);
    p.rect_stroke(r.shrink(0.5), 13.0_f32, Stroke::new(1.2_f32, if on { colour } else { LINE }));
    let mut x = r.left() + 12.0;
    if let Some(v) = v {
        mark(&p, egui::pos2(x + 5.0, r.center().y), v);
        x += 16.0;
    }
    p.text(egui::pos2(x, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(13.0), if on { colour } else { FG.gamma_multiply(0.8) });
    p.text(r.right_center() - egui::vec2(11.0, 0.0), Align2::RIGHT_CENTER, count, FontId::monospace(12.5), DIM);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// A verdict's badge with words beside it that wrap in the room left.
fn badge_line(ui: &mut egui::Ui, v: Verdict, text: RichText) {
    ui.horizontal_top(|ui| {
        badge(ui, v);
        ui.add(egui::Label::new(text).wrap());
    });
}

fn badge(ui: &mut egui::Ui, v: Verdict) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(96.0, 20.0), Sense::hover());
    ui.painter().rect_filled(r, 10.0_f32, v.colour().gamma_multiply(0.18));
    mark(ui.painter(), r.left_center() + egui::vec2(14.0, 0.0), v);
    ui.painter().text(r.left_center() + egui::vec2(26.0, 0.0), Align2::LEFT_CENTER, v.label(), FontId::proportional(12.5), v.colour());
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.label(RichText::new(title).color(RESEARCH).size(13.5));
}

fn story_line(ui: &mut egui::Ui, dot: Color32, main: &str, sub: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 16.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 4.0, dot);
        ui.vertical(|ui| {
            ui.label(RichText::new(main).color(FG));
            if !sub.is_empty() {
                ui.label(RichText::new(sub).color(DIM).small());
            }
        });
    });
}

fn compare(ui: &mut egui::Ui, what: &str, base: i64, without: i64) {
    ui.horizontal(|ui| {
        ui.add_sized([70.0, 18.0], egui::Label::new(RichText::new(what).color(DIM)));
        ui.label(RichText::new(format!("{} → {}", commas(base), commas(without))).font(FontId::monospace(13.5)));
        ui.label(RichText::new(signed_int(without - base)).font(FontId::monospace(13.5)).color(delta_colour((without - base) as f64)));
    });
}

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|k| args.get(k + 1).cloned())
}

fn flag(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}


#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> Value {
        serde_json::json!({
            "format": 1, "run": "econ3", "made": "2026-12-09 17:00:00",
            "game": {"id": 30, "score": 20.0, "gold": 3000, "people": 60, "end": 24000, "key": "k", "size": 6, "parent": 20},
            "lineage": [
                {"id": 10, "parent": null, "back": 2, "score": 9.0, "gold": 1000, "people": 30, "ops": ["random"], "end": 24000, "added": null, "removed": null, "changed": null},
                {"id": 20, "parent": 10, "back": 1, "score": 5.0, "gold": 500, "people": 20, "ops": ["cross", "add_build"], "end": 24000, "added": 3, "removed": 1, "changed": 0},
                {"id": 30, "parent": 20, "back": 0, "score": 20.0, "gold": 3000, "people": 60, "ops": ["tweak"], "end": 24000, "added": 1, "removed": 0, "changed": 0}
            ],
            "steps": [
                {"kind": "lane", "lane": 0, "pos": 0, "n": 0, "text": "tax 2", "origin": 10, "back": 2, "origin_ops": ["random"], "before": null, "after": 9.0, "group": 10,
                 "worth": {"gold": 3000, "people": 60, "score": 20.0, "d_gold": 0, "d_people": 0, "d_score": 0.0, "verdict": "no effect", "dead": true, "also": []}},
                {"kind": "lane", "lane": 0, "pos": 1, "n": 1, "text": "tax 2", "origin": 20, "back": 1, "origin_ops": ["cross"], "before": 9.0, "after": 5.0, "group": 20,
                 "worth": {"gold": 1000, "people": 40, "score": 11.0, "d_gold": -2000, "d_people": -20, "d_score": -9.0, "verdict": "needed", "dead": false, "also": ["- wait x"]}},
                {"kind": "timed", "index": 0, "tick": 5000, "n": 2, "text": "at 5000 sell", "origin": 30, "back": 0, "origin_ops": ["tweak"], "before": 5.0, "after": 20.0, "group": 30,
                 "worth": {"gold": 3100, "people": 60, "score": 20.5, "d_gold": 100, "d_people": 0, "d_score": 0.5, "verdict": "hurts", "dead": false, "also": []}},
                {"kind": "rule", "rule": 0, "n": 3, "text": "rule #0 ...", "origin": 20, "back": 1, "origin_ops": [], "before": 9.0, "after": 5.0, "group": 20, "settings_since": 30, "worth": null},
                {"kind": "action", "rule": 0, "pos": 0, "n": 4, "text": "build 1 2 3", "origin": 20, "back": 1, "origin_ops": [], "before": 9.0, "after": 5.0, "group": 20, "worth": {"error": "window gone"}},
                {"kind": "lane", "lane": 1, "pos": 0, "n": 5, "text": "build 9 9 9", "origin": 20, "back": 1, "origin_ops": [], "before": 9.0, "after": 5.0, "group": 20,
                 "worth": {"gold": 2900, "people": 59, "score": 19.5, "d_gold": -100, "d_people": -1, "d_score": -0.5, "verdict": "helps", "dead": false, "also": []}}
            ],
            "groups": [{"id": 10, "steps": [0], "back": 2, "worth": null}, {"id": 20, "steps": [1, 3, 4, 5, 99], "back": 1, "worth": {"gold": 900, "people": 30, "score": 8.0, "d_gold": -2100, "d_people": -30, "d_score": -12.0, "verdict": "needed", "dead": false, "also": []}}, {"id": 30, "steps": [2], "back": 0, "worth": null}],
            "baseline": {"gold": 3000, "people": 60, "score": 20.0, "logged": {"gold": 3200, "people": 61, "score": 20.9}, "same_as_log": false, "plays": [[3000, 60], [3000, 60]], "repeats": true},
            "progress": {"done": 7, "total": 7, "started": "x", "finished": "y"}
        })
    }

    #[test]
    fn parses_a_why_file() {
        let w = parse(&file()).unwrap();
        assert_eq!((w.run.as_str(), w.id, w.gold, w.people), ("econ3", 30, 3000, 60));
        assert_eq!(w.lineage.len(), 3);
        assert_eq!(w.lineage[1].added, Some(3));
        assert_eq!(w.lineage[0].added, None);
        assert!(w.lineage[1].crossed() && !w.lineage[2].crossed());
        assert_eq!(w.steps.len(), 6);
        assert_eq!(w.steps[2].kind, Kind::Timed);
        assert_eq!(w.steps[2].tick, 5000);
        assert_eq!(w.steps[0].before, None);
        assert_eq!(w.steps[3].settings_since, Some(30));
        assert_eq!(w.steps[3].worth, Measured::Not);
        assert!(matches!(w.steps[4].worth, Measured::Failed(ref e) if e == "window gone"));
        let x = w.steps[1].worth.got().unwrap();
        assert_eq!((x.verdict, x.d_gold, x.also.len()), (Verdict::Needed, -2000, 1));
        assert!(w.steps[0].worth.got().unwrap().dead);
        // a group's step out of range is dropped, not trusted
        assert_eq!(w.group(20).unwrap().steps, vec![1, 3, 4, 5]);
        let b = w.baseline.as_ref().unwrap();
        assert!(!b.same_as_log && b.repeats);
        assert_eq!(b.logged, (3200, 61, 20.9));
        assert_eq!(w.progress, Some((7, 7, true)));
        assert_eq!(w.arrivals[&20], 4);
        assert_eq!(w.scale, 9.0);
        assert_eq!(w.counts(), ([1, 1, 1, 1], 1));
    }

    #[test]
    fn a_history_only_file_and_bad_files() {
        let mut v = file();
        v["baseline"] = Value::Null;
        v["progress"] = Value::Null;
        for s in v["steps"].as_array_mut().unwrap() {
            s["worth"] = Value::Null;
        }
        let w = parse(&v).unwrap();
        assert!(!w.measured());
        assert_eq!(w.scale, 0.0);
        assert_eq!(w.counts(), ([0; 4], 0));
        let mut bad = file();
        bad["format"] = serde_json::json!(2);
        assert!(parse(&bad).is_err());
        let mut bad = file();
        bad["steps"][0]["kind"] = serde_json::json!("lane?");
        assert!(parse(&bad).is_err());
        let mut bad = file();
        bad["lineage"] = serde_json::json!([]);
        assert!(parse(&bad).is_err());
    }

    #[test]
    fn group_worth_of_one_step_is_the_steps() {
        let w = parse(&file()).unwrap();
        assert_eq!(w.group_worth(10).unwrap().verdict, Verdict::NoEffect);
        assert_eq!(w.group_worth(20).unwrap().d_score, -12.0);
        assert_eq!(w.group_worth(30).unwrap().verdict, Verdict::Hurts);
        assert!(w.group_worth(99).is_none());
    }

    #[test]
    fn rows_in_plan_order_have_headings() {
        let w = parse(&file()).unwrap();
        let r = rows(&w, Sort::Plan, false, &Filter::default());
        assert_eq!(
            r,
            vec![
                Row::Head("Lane 0 · 2 steps".into()),
                Row::Step(0),
                Row::Step(1),
                Row::Head("Lane 1 · 1 step".into()),
                Row::Step(5),
                Row::Head("At a set tick · 1 step".into()),
                Row::Step(2),
                Row::Head("Repeating rules · 1 rule".into()),
                Row::Step(3),
                Row::Step(4),
            ]
        );
    }

    #[test]
    fn rows_by_worth_and_age() {
        let w = parse(&file()).unwrap();
        let ids = |r: Vec<Row>| r.into_iter().map(|x| if let Row::Step(k) = x { k as i64 } else { -1 }).collect::<Vec<_>>();
        // most needed first, the unmeasured last in plan order
        assert_eq!(ids(rows(&w, Sort::Worth, false, &Filter::default())), vec![1, 5, 0, 2, 3, 4]);
        assert_eq!(ids(rows(&w, Sort::Worth, true, &Filter::default())), vec![2, 0, 5, 1, 3, 4]);
        // oldest first; ties in plan order
        assert_eq!(ids(rows(&w, Sort::Age, false, &Filter::default())), vec![0, 1, 3, 4, 5, 2]);
        assert_eq!(ids(rows(&w, Sort::Age, true, &Filter::default())), vec![2, 1, 3, 4, 5, 0]);
    }

    #[test]
    fn filters() {
        let w = parse(&file()).unwrap();
        let ids = |f: &Filter| rows(&w, Sort::Worth, false, f).into_iter().filter_map(|x| if let Row::Step(k) = x { Some(k) } else { None }).collect::<Vec<_>>();
        let dead = Filter { dead_only: true, ..Filter::default() };
        assert_eq!(ids(&dead), vec![0]);
        let mut hurts = Filter { verdicts: [false; 4], ..Filter::default() };
        hurts.verdicts[Verdict::Hurts as usize] = true;
        assert_eq!(ids(&hurts), vec![2]);
        let game = Filter { only_game: Some(20), ..Filter::default() };
        assert_eq!(ids(&game), vec![1, 5, 3, 4]);
        let q = Filter { query: "TAX".into(), ..Filter::default() };
        assert_eq!(ids(&q), vec![1, 0]);
        // a heading counts what is shown of all
        let r = rows(&w, Sort::Plan, false, &game);
        assert_eq!(r[0], Row::Head("Lane 0 · 1 of 2 steps".into()));
    }

    #[test]
    fn twins_and_places() {
        let w = parse(&file()).unwrap();
        assert_eq!(w.twins(0), vec![1]);
        assert!(w.twins(5).is_empty());
        assert_eq!(w.steps[1].place(), "lane 0 · 2");
        assert_eq!(w.steps[2].place(), "tick 5,000");
        assert_eq!(w.steps[4].place(), "rule 0 · 1");
    }

    #[test]
    fn axis_and_figures() {
        assert_eq!(axis(5.85, 30.45), (5.0, 35.0, 5.0));
        assert_eq!(axis(10.0, 10.0), (10.0, 11.0, 1.0));
        let (lo, hi, st) = axis(0.0, 87.0);
        assert!(lo <= 0.0 && hi >= 87.0 && (hi - lo) / st <= 6.0);
        assert_eq!(signed(-1.234, 2), "−1.23");
        assert_eq!(signed(0.001, 2), "0");
        assert_eq!(signed(0.5, 2), "+0.50");
        assert_eq!(signed_int(-12345), "−12,345");
        assert_eq!(signed_int(0), "0");
        assert!(radius(0) < radius(1) && radius(1) < radius(30) && radius(10_000) <= 11.0);
    }

    #[test]
    fn columns_never_overlap() {
        for w in [500.0, 900.0, 1400.0] {
            let c = Cols::new(w);
            let xs = [c.verdict, c.place, c.cmd, c.since, c.back, c.then, c.bar, c.gold, c.people];
            assert!(xs.windows(2).all(|p| p[0] < p[1]), "{w}");
            assert!(c.cmd_w >= 160.0);
            assert!(c.place >= c.verdict + 96.0);
        }
    }
}
