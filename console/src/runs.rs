//! Every record of a game the console can show, gathered off the interface thread: the saved replays
//! (the repo's `replays` folder and the benchmark records in the trainer's `runs/bot`), and every
//! game of every training run (`runs/train/NAME/games.jsonl`).
//!
//! A run's log is large (econ2's is 600 MB), so it is never loaded whole: it is read once, line
//! by line, into a small index (where each game's line is, and its figures), kept on disk so the
//! next start only reads what the trainer appended since. One game's line is read when it is
//! opened. Nothing here writes anywhere but the console's own index folder.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::names::commas;
use crate::score::{self, Scale};
use crate::story::{self, Setup, Story};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    /// A run's latest best (bot-NAME.json).
    Best,
    /// A milestone the trainer kept (NAME-gNNNNN.json, or a log game listed in milestones.jsonl).
    Milestone,
    /// Any other game of a run's log.
    Game,
    /// A recorded human game.
    Human,
    /// A benchmark record (runs/bot).
    Bench,
    Other,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Best => "best",
            Kind::Milestone => "milestone",
            Kind::Game => "game",
            Kind::Human => "human",
            Kind::Bench => "bench",
            Kind::Other => "file",
        }
    }
}

/// A saved file: a replay, or a benchmark record.
#[derive(Clone, Debug)]
pub struct FileRow {
    pub path: PathBuf,
    pub title: String,
    pub kind: Kind,
    pub run: String,
    pub game: Option<i64>,
    pub gold: i64,
    pub people: i64,
    pub peak: Option<i64>,
    /// Its game's score on its run's scale: the run's log line's own once the index has the game,
    /// until then the score the trainer wrote in the title, else the run's rule from gold and people.
    pub score: Option<f64>,
    pub modified: SystemTime,
}

/// One game of a run's log, as the index keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct GameRow {
    pub id: i64,
    pub off: u64,
    pub len: u32,
    pub score: f32,
    pub gold: i32,
    pub people: i32,
    pub peak: i32,
    pub failed: i32,
    pub parent: i32,
    pub ops: Box<str>,
    /// Steps the plan ran (summary.steps; -1: not logged).
    pub steps: i32,
    /// The ticks by which half and 90% of the game's lane steps had run (diag.ticks; -1: not logged).
    pub act: [i32; 2],
    /// Gold and people at each checkpoint (ticks 2,400, 4,800 ... 24,000; -1: not logged).
    pub checks: [[i32; 2]; CHECKS],
    /// The run's parts beyond gold and people (`Scale::extra_parts`), as text ("-": not in the line).
    pub extra: Box<[Box<str>]>,
    /// A game a network played: its opening (openings.rs; "" for a plan search's game).
    pub opening: Box<str>,
    /// A practice game (a "branch" line: one of his games played again with one decision forced):
    /// not his own play, so never in a run's average, best or score charts. Its `parent`: the game
    /// it was played from.
    pub practice: bool,
}

/// Checkpoints in a game (summary.checks): every 2,400 ticks of 24,000.
pub const CHECKS: usize = 10;
pub const CHECK_TICKS: i64 = 2400;

impl GameRow {
    /// A line that did not read: kept so it is not read again.
    fn blank(off: u64, len: u32) -> GameRow {
        GameRow { id: -1, off, len, score: 0.0, gold: 0, people: 0, peak: 0, failed: 0, parent: -1, ops: "".into(), steps: -1, act: [-1; 2], checks: [[-1; 2]; CHECKS], extra: Box::new([]), opening: "".into(), practice: false }
    }
}

/// The tick by which `pct` % of the steps had run: the smallest tick with at least that share
/// at or before it. `ticks` sorted.
pub fn tick_share(ticks: &[i64], pct: usize) -> i64 {
    if ticks.is_empty() {
        return -1;
    }
    ticks[(ticks.len() * pct).div_ceil(100).max(1) - 1]
}

/// diag.ticks ({lane: [tick each step ran]}) -> the ticks of half and 90% of all its steps.
fn act_of(diag: &Value) -> [i32; 2] {
    let Some(lanes) = diag["ticks"].as_object() else { return [-1; 2] };
    let mut all: Vec<i64> = lanes.values().filter_map(|v| v.as_array()).flatten().filter_map(|t| t.as_i64()).collect();
    all.sort_unstable();
    [tick_share(&all, 50) as i32, tick_share(&all, 90) as i32]
}

/// summary.checks ({"2400": [gold, people, housing], ...}) -> gold and people at each checkpoint.
fn checks_of(sum: &Value) -> [[i32; 2]; CHECKS] {
    let mut out = [[-1; 2]; CHECKS];
    if let Some(m) = sum["checks"].as_object() {
        for (t, v) in m {
            let Ok(t) = t.parse::<i64>() else { continue };
            if t % CHECK_TICKS != 0 || t < CHECK_TICKS || t > CHECK_TICKS * CHECKS as i64 {
                continue;
            }
            let (Some(g), Some(p)) = (v[0].as_f64(), v[1].as_f64()) else { continue };
            out[(t / CHECK_TICKS - 1) as usize] = [g as i32, p as i32];
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct Milestone {
    pub why: String,
    pub replay: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Run {
    pub name: String,
    pub dir: PathBuf,
    pub games: Arc<Vec<GameRow>>,
    /// Bytes of games.jsonl, and how far the index has read.
    pub bytes: u64,
    pub indexed: u64,
    pub modified: Option<SystemTime>,
    pub milestones: Arc<HashMap<i64, Milestone>>,
    pub best: Option<i64>,
    pub error: Option<String>,
    /// The index is reading the log now.
    pub reading: bool,
}

impl Run {
    pub fn done(&self) -> bool {
        !self.reading
    }
    /// Still being written to (a game in the last two minutes).
    pub fn live(&self) -> bool {
        self.modified.and_then(|m| m.elapsed().ok()).is_some_and(|d| d < Duration::from_secs(120))
    }
}

#[derive(Clone, Default)]
pub struct Catalog {
    pub files: Vec<FileRow>,
    pub runs: Vec<Run>,
    /// Each run's game settings, from its saved replays (to play a log game).
    pub setups: HashMap<String, Setup>,
    pub replays_dir: PathBuf,
    pub runs_dir: Option<PathBuf>,
    /// Bumped whenever something changes (the browser rebuilds its list then).
    pub gen: u64,
    /// Each run's scale (by name), as it was when the catalog was last published.
    pub scales: HashMap<String, Arc<Scale>>,
}

impl Catalog {
    pub fn run(&self, name: &str) -> Option<&Run> {
        self.runs.iter().find(|r| r.name == name)
    }

    /// A run's scale (your game's for a file of no run).
    pub fn scale(&self, name: &str) -> Arc<Scale> {
        self.scales.get(name).cloned().unwrap_or_else(|| score::of_run(name))
    }
}

pub type Handle = Arc<Mutex<Arc<Catalog>>>;

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|k| args.get(k + 1).cloned())
}

/// The repo's replays folder: --replays, SHC_REPLAYS, or a `replays` folder above the program (or
/// beside a worktree, in the main checkout).
pub fn replays_dir() -> PathBuf {
    if let Some(p) = arg("--replays").or_else(|| std::env::var("SHC_REPLAYS").ok()) {
        return p.into();
    }
    let mut at = std::env::current_exe().ok();
    while let Some(p) = at {
        if p.join("replays").is_dir() {
            return p.join("replays");
        }
        for main in ["castellan", "shc-bridge"] {
            if p.join(main).join("replays").is_dir() {
                return p.join(main).join("replays");
            }
        }
        at = p.parent().map(|p| p.to_path_buf());
    }
    "replays".into()
}

/// The trainer's runs/train folder: --runs, SHC_RUNS, or the one line of `console/runs.path`
/// (not in git: each PC has its own; the trainer runs in WSL, so here it is a \\wsl.localhost path).
pub fn runs_dir() -> Option<PathBuf> {
    if let Some(p) = arg("--runs").or_else(|| std::env::var("SHC_RUNS").ok()) {
        return Some(p.into());
    }
    let mut at = std::env::current_exe().ok();
    while let Some(p) = at {
        if let Ok(line) = std::fs::read_to_string(p.join("runs.path")) {
            let dir = PathBuf::from(line.trim());
            return dir.is_dir().then_some(dir);
        }
        at = p.parent().map(|p| p.to_path_buf());
    }
    None
}

/// Where the console keeps its indexes.
fn index_dir() -> PathBuf {
    if let Some(p) = arg("--index").or_else(|| std::env::var("SHC_INDEX").ok()) {
        return p.into();
    }
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    base.join("shc-console").join("index")
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// What a saved file is, from its name: (kind, run, game).
pub fn kind_of(file: &str, bench: bool) -> (Kind, String, Option<i64>) {
    let stem = file.trim_end_matches(".json");
    if bench {
        return (if stem.starts_with("human") { Kind::Human } else { Kind::Bench }, String::new(), None);
    }
    if let Some(run) = stem.strip_prefix("bot-") {
        return (Kind::Best, run.to_string(), None);
    }
    if stem.starts_with("play") {
        return (Kind::Human, String::new(), None);
    }
    if let Some((run, g)) = stem.rsplit_once("-g") {
        if let Ok(n) = g.parse::<i64>() {
            return (Kind::Milestone, run.to_string(), Some(n));
        }
    }
    // A round's best game of a run that learns by playing (NAME-rNNNN.json; its game is in the title).
    if let Some((run, r)) = stem.rsplit_once("-r") {
        if r.len() >= 4 && r.bytes().all(|b| b.is_ascii_digit()) {
            return (Kind::Milestone, run.to_string(), None);
        }
    }
    (Kind::Other, String::new(), None)
}

/// "... (game 58364)" or "econ7 game 3913: score ..." -> the game.
fn game_in_title(title: &str) -> Option<i64> {
    if let Some(at) = title.rfind("(game ") {
        return title[at + 6..].trim_end_matches(')').replace(',', "").parse().ok();
    }
    let at = title.find(" game ")?;
    let rest = &title[at + 6..];
    rest[..rest.find(':')?].replace(',', "").parse().ok()
}

fn read_file(path: &Path, modified: SystemTime, bench: bool) -> Option<(FileRow, Option<Setup>)> {
    let v: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let file = path.file_name()?.to_string_lossy().to_string();
    let (kind, run, mut game) = kind_of(&file, bench);
    let st = if bench { story::from_bench(&v, &path.to_string_lossy()) } else { story::from_replay(&v, &path.to_string_lossy()) };
    if game.is_none() && !run.is_empty() {
        game = game_in_title(&st.title);
    }
    let setup = if bench { None } else { Setup::of_replay(&v) };
    let score = file_score(&score::of_run(&run), &st);
    let row = FileRow {
        path: path.to_path_buf(),
        title: st.title.clone(),
        kind,
        run,
        game,
        gold: st.gold,
        people: st.people,
        peak: st.peak,
        score,
        modified,
    };
    Some((row, setup))
}

/// A saved file's score before its run's index has the game: the score the trainer wrote in the
/// title (from the game's line), else the run's rule from the file's gold and people (a human game
/// or a benchmark record: your game's scale).
fn file_score(scale: &Scale, st: &Story) -> Option<f64> {
    Scale::score_in_title(&st.title).or_else(|| {
        let (g, p) = (st.gold as f64, st.people as f64);
        scale.live_score(&|k| match k {
            "gold" => Some(g),
            "people" => Some(p),
            _ => None,
        })
        .ok()
    })
}

/// A story read from a saved file, given its run's scale: its score is the run's log line's when
/// the index has the game (`row`), else `file_score`; its parts what the file and the row have.
pub fn settle(st: &mut Story, scale: Arc<Scale>, row: Option<&GameRow>) {
    if st.score.is_none() {
        st.score = row.map(|r| r.score as f64).or_else(|| file_score(&scale, st));
        let mut extra = row.map(|r| r.extra.iter()).into_iter().flatten();
        st.parts = scale
            .parts
            .iter()
            .map(|p| {
                let v = match p.key.as_str() {
                    "gold" => commas(st.gold),
                    "people" => commas(st.people),
                    _ => extra.next().map(|t| t.to_string()).unwrap_or_else(|| "-".into()),
                };
                (p.label.clone(), v)
            })
            .collect();
    }
    st.scale = scale;
}

/// One game's log line, read from its place in the file.
pub fn read_game(dir: &Path, row: &GameRow) -> Result<Value, String> {
    let mut f = std::fs::File::open(dir.join("games.jsonl")).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(row.off)).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; row.len as usize];
    f.read_exact(&mut buf).map_err(|e| e.to_string())?;
    serde_json::from_slice(&buf).map_err(|e| format!("game {} in the log: {e}", row.id))
}

/// A log line's figures for the index, on its run's scale.
fn row_of(line: &[u8], off: u64, scale: &Scale) -> Option<GameRow> {
    let e: Value = serde_json::from_slice(line).ok()?;
    let sc = e["score"].as_array()?;
    let gold = sc.get(sc.len().checked_sub(2)?)?.as_f64()? as i64;
    let people = sc.last()?.as_f64()? as i64;
    let sum = &e["summary"];
    Some(GameRow {
        id: e["id"].as_i64()?,
        off,
        len: line.len() as u32,
        // The line's own score (only the oldest lines, [gold, people], are scored by the run's rule).
        score: scale.line_score(&e)? as f32,
        gold: gold as i32,
        people: people as i32,
        peak: sum["peak"].as_i64().unwrap_or(people) as i32,
        failed: sum["failed"].as_i64().unwrap_or(-1) as i32,
        parent: e["parent"].as_i64().or_else(|| e["branch"]["of"].as_i64()).unwrap_or(-1) as i32,
        // (A game of a run that learns by playing says what it did in words: "round 12 · 34 moves: ...".)
        ops: e["what"].as_str().map(str::to_string).unwrap_or_else(|| e["ops"].as_array().map(|a| a.iter().filter_map(|o| o.as_str()).collect::<Vec<_>>().join(" ")).unwrap_or_default()).into(),
        steps: sum["steps"].as_i64().unwrap_or(-1) as i32,
        act: act_of(&e["diag"]),
        checks: checks_of(sum),
        extra: scale.extra_parts().iter().map(|p| score::text_of(score::at(&e, &p.at)).replace(['\t', '\n', '\u{1f}'], " ").into_boxed_str()).collect(),
        practice: e["branch"].is_object(),
        opening: if e["what"].is_string() { crate::openings::opening(&e["genome"]["timed"]).replace(['\t', '\n'], " ").into() } else { "".into() },
    })
}

/// The cache's format: bumped whenever a row keeps more (an older cache is then read again).
const CACHE_VERSION: u32 = 3;

/// A row as a line of the cache: its fields by tabs; a run with parts beyond gold and people has
/// one field more before the last (them, split by \u{1f}), and a run that learns by playing two
/// more (practice: 1 or 0, and the game's opening).
fn row_line(r: &GameRow, extras: usize, openings: bool) -> String {
    let checks = r.checks.iter().map(|c| format!("{},{}", c[0], c[1])).collect::<Vec<_>>().join(",");
    let mut extra = if extras > 0 { format!("{}\t", r.extra.join("\u{1f}")) } else { String::new() };
    if openings {
        extra.push_str(&format!("{}\t{}\t", r.practice as u8, r.opening));
    }
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{extra}{}\n",
        r.id, r.off, r.len, r.score, r.gold, r.people, r.peak, r.failed, r.parent, r.steps, r.act[0], r.act[1], checks, r.ops
    )
}

fn parse_row_line(l: &str, extras: usize, openings: bool) -> Option<GameRow> {
    let n = 14 + (extras > 0) as usize + 2 * openings as usize;
    let f: Vec<&str> = l.splitn(n, '\t').collect();
    if f.len() < n {
        return None;
    }
    let extra: Box<[Box<str>]> = if extras > 0 { f[13].split('\u{1f}').map(Into::into).collect() } else { Box::new([]) };
    if extra.len() != extras {
        return None;
    }
    let nums: Vec<i32> = f[12].split(',').map(|v| v.parse().ok()).collect::<Option<_>>()?;
    if nums.len() != 2 * CHECKS {
        return None;
    }
    let mut checks = [[-1; 2]; CHECKS];
    for (k, c) in checks.iter_mut().enumerate() {
        *c = [nums[2 * k], nums[2 * k + 1]];
    }
    Some(GameRow {
        id: f[0].parse().ok()?,
        off: f[1].parse().ok()?,
        len: f[2].parse().ok()?,
        score: f[3].parse().ok()?,
        gold: f[4].parse().ok()?,
        people: f[5].parse().ok()?,
        peak: f[6].parse().ok()?,
        failed: f[7].parse().ok()?,
        parent: f[8].parse().ok()?,
        steps: f[9].parse().ok()?,
        act: [f[10].parse().ok()?, f[11].parse().ok()?],
        checks,
        ops: f[n - 1].trim_end().into(),
        extra,
        opening: if openings { f[n - 2].into() } else { "".into() },
        practice: openings && f[n - 3] == "1",
    })
}

/// The index of one run's log: kept in `cache` (a file of the console's own), brought up to date
/// with what was appended since, `progress` called every few thousand games.
pub struct Index {
    pub log: PathBuf,
    pub cache: PathBuf,
    pub rows: Vec<GameRow>,
    pub indexed: u64,
    fingerprint: u64,
    /// The run's scale the rows were read on (its parts beyond gold and people are in the rows).
    pub scale: Arc<Scale>,
    /// A run that learns by playing (rounds.jsonl beside its log): its rows keep each game's opening.
    openings: bool,
}

impl Index {
    pub fn open(log: PathBuf, cache: PathBuf, scale: Arc<Scale>) -> Index {
        let fingerprint = Self::fingerprint_of(&log);
        let openings = log.parent().is_some_and(|d| d.join("rounds.jsonl").is_file());
        let mut ix = Index { log, cache, rows: Vec::new(), indexed: 0, fingerprint, scale, openings };
        if let Ok(text) = std::fs::read_to_string(&ix.cache) {
            let mut lines = text.lines();
            if lines.next() == Some(&ix.header()) {
                let n = ix.extras();
                let o = ix.openings;
                ix.rows = lines.filter_map(|l| parse_row_line(l, n, o)).collect();
                ix.indexed = ix.rows.last().map(|r| r.off + r.len as u64 + 1).unwrap_or(0);
            }
        }
        ix
    }

    fn extras(&self) -> usize {
        self.scale.extra_parts().len()
    }

    /// The cache's first line: its format, the log's fingerprint, and (only for a run with parts
    /// beyond gold and people, so older caches stay good) where those parts are read from.
    fn header(&self) -> String {
        let at: Vec<&str> = self.scale.extra_parts().iter().map(|p| p.at.as_str()).collect();
        let parts = if at.is_empty() { String::new() } else { format!(" parts {:016x}", fnv(at.join(" ").as_bytes())) };
        format!("shc-console-index {CACHE_VERSION} {:016x}{parts}{}", self.fingerprint, if self.openings { " rl" } else { "" })
    }

    fn fingerprint_of(log: &Path) -> u64 {
        let mut head = vec![0u8; 512];
        let n = std::fs::File::open(log).and_then(|mut f| f.read(&mut head)).unwrap_or(0);
        fnv(&head[..n])
    }

    /// Read what is new in the log. Returns whether anything was added.
    pub fn update(&mut self, mut progress: impl FnMut(&Index)) -> Result<bool, String> {
        let len = std::fs::metadata(&self.log).map_err(|e| e.to_string())?.len();
        let fp = Self::fingerprint_of(&self.log);
        if len < self.indexed || fp != self.fingerprint {
            // A new log under the same name (a run started again): from the start.
            self.rows.clear();
            self.indexed = 0;
            self.fingerprint = fp;
            let _ = std::fs::remove_file(&self.cache);
        }
        if len == self.indexed {
            return Ok(false);
        }
        let f = std::fs::File::open(&self.log).map_err(|e| e.to_string())?;
        let mut rd = BufReader::with_capacity(1 << 20, f);
        rd.seek(SeekFrom::Start(self.indexed)).map_err(|e| e.to_string())?;
        if let Some(dir) = self.cache.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let fresh = self.rows.is_empty();
        let mut out = std::fs::OpenOptions::new().create(true).append(!fresh).write(true).truncate(fresh).open(&self.cache).ok();
        if fresh {
            if let Some(o) = out.as_mut() {
                let _ = writeln!(o, "{}", self.header());
            }
        }
        let mut line = Vec::with_capacity(16 << 10);
        let mut added = 0usize;
        let mut pending = String::new();
        loop {
            line.clear();
            let n = rd.read_until(b'\n', &mut line).map_err(|e| e.to_string())?;
            if n == 0 || line.last() != Some(&b'\n') {
                break; // the end, or a line the trainer is still writing
            }
            let off = self.indexed;
            self.indexed += n as u64;
            let body = &line[..n - 1];
            let body = body.strip_suffix(b"\r").unwrap_or(body);
            // A line that does not read is kept as a row of no game, so it is not read again.
            let row = row_of(body, off, &self.scale).unwrap_or_else(|| GameRow::blank(off, body.len() as u32));
            pending.push_str(&row_line(&row, self.extras(), self.openings));
            self.rows.push(row);
            added += 1;
            if added % 4000 == 0 {
                if let Some(o) = out.as_mut() {
                    let _ = o.write_all(pending.as_bytes());
                }
                pending.clear();
                progress(self);
            }
        }
        if let Some(o) = out.as_mut() {
            let _ = o.write_all(pending.as_bytes());
        }
        Ok(added > 0)
    }
}

fn milestones(dir: &Path) -> HashMap<i64, Milestone> {
    let mut out = HashMap::new();
    if let Ok(text) = std::fs::read_to_string(dir.join("milestones.jsonl")) {
        for l in text.lines() {
            if let Ok(v) = serde_json::from_str::<Value>(l) {
                if let Some(id) = v["id"].as_i64() {
                    let why = v["why"].as_array().map(|a| a.iter().filter_map(|w| w.as_str()).collect::<Vec<_>>().join("; ")).unwrap_or_default();
                    out.insert(id, Milestone { why, replay: v["replay"].as_str().map(str::to_string) });
                }
            }
        }
    }
    out
}

fn modified(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// A run's game by its id (games are in id order in the log: a binary search when they are).
pub fn row<'a>(r: &'a Run, id: i64) -> Option<&'a GameRow> {
    match r.games.binary_search_by_key(&id, |g| g.id) {
        Ok(k) => Some(&r.games[k]),
        Err(_) => r.games.iter().find(|g| g.id == id),
    }
}

/// Each saved file of a run's game takes that game's own score from the run's index, once it has it.
fn settle_files(cat: &mut Catalog) {
    let runs = &cat.runs;
    for f in cat.files.iter_mut() {
        if let (Some(r), Some(g)) = (runs.iter().find(|r| r.name == f.run), f.game) {
            if let Some(row) = row(r, g) {
                f.score = Some(row.score as f64);
            }
        }
    }
}

/// Keep `handle` up to date until the program ends.
pub fn poll(handle: Handle, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let replays = replays_dir();
        let runs_at = runs_dir();
        let bench = runs_at.as_ref().and_then(|r| r.parent().map(|p| p.join("bot")));
        let mut seen: HashMap<PathBuf, (SystemTime, Option<(FileRow, Option<Setup>)>)> = HashMap::new();
        let mut indexes: HashMap<String, Index> = HashMap::new();
        let mut cat = Catalog { replays_dir: replays.clone(), runs_dir: runs_at.clone(), ..Default::default() };
        let publish = |cat: &mut Catalog| {
            settle_files(cat);
            let names: Vec<String> = cat.runs.iter().map(|r| r.name.clone()).chain(cat.files.iter().map(|f| f.run.clone())).collect();
            cat.scales = names.into_iter().map(|n| (n.clone(), score::of_run(&n))).collect();
            cat.gen += 1;
            *handle.lock().unwrap() = Arc::new(cat.clone());
            wake();
        };
        loop {
            // The saved files (read again only when changed).
            let mut changed = false;
            let mut files = Vec::new();
            let mut setups: HashMap<String, (bool, Setup)> = HashMap::new();
            for (dir, is_bench) in [(Some(replays.clone()), false), (bench.clone(), true)] {
                let Some(dir) = dir else { continue };
                let Ok(rd) = std::fs::read_dir(&dir) else { continue };
                for e in rd.flatten() {
                    let p = e.path();
                    if p.extension().and_then(|x| x.to_str()) != Some("json") {
                        continue;
                    }
                    let Ok(m) = e.metadata().and_then(|m| m.modified()) else { continue };
                    if seen.get(&p).is_none_or(|(t, _)| *t != m) {
                        seen.insert(p.clone(), (m, read_file(&p, m, is_bench)));
                        changed = true;
                    }
                    if let Some((_, Some((row, setup)))) = seen.get(&p) {
                        if let Some(s) = setup.clone().filter(|_| !row.run.is_empty()) {
                            // The run's latest best says it best; any of its replays will do.
                            let best = row.kind == Kind::Best;
                            if best || !setups.get(&row.run).is_some_and(|x| x.0) {
                                setups.insert(row.run.clone(), (best, s));
                            }
                        }
                        files.push(row.clone());
                    }
                }
            }
            if changed || files.len() != cat.files.len() {
                cat.files = files;
                cat.setups = setups.into_iter().map(|(k, v)| (k, v.1)).collect();
                publish(&mut cat);
            }
            // The runs.
            if let Some(root) = &runs_at {
                let mut names: Vec<String> = std::fs::read_dir(root)
                    .map(|rd| rd.flatten().filter(|e| e.path().join("games.jsonl").is_file()).map(|e| e.file_name().to_string_lossy().to_string()).collect())
                    .unwrap_or_default();
                // Newest first.
                names.sort_by_key(|n| std::cmp::Reverse(modified(&root.join(n).join("games.jsonl"))));
                if names != cat.runs.iter().map(|r| r.name.clone()).collect::<Vec<_>>() {
                    let old = std::mem::take(&mut cat.runs);
                    cat.runs = names
                        .iter()
                        .map(|n| {
                            old.iter().find(|r| &r.name == n).cloned().unwrap_or_else(|| Run {
                                name: n.clone(),
                                dir: root.join(n),
                                games: Arc::new(Vec::new()),
                                bytes: 0,
                                indexed: 0,
                                modified: None,
                                milestones: Arc::new(HashMap::new()),
                                best: None,
                                error: None,
                                reading: true,
                            })
                        })
                        .collect();
                    publish(&mut cat);
                }
                for k in 0..cat.runs.len() {
                    let (name, dir) = (cat.runs[k].name.clone(), cat.runs[k].dir.clone());
                    let log = dir.join("games.jsonl");
                    let m = modified(&log);
                    let rescaled = indexes.get(&name).is_some_and(|ix| *ix.scale != *score::of_run(&name));
                    if m == cat.runs[k].modified && cat.runs[k].error.is_none() && !rescaled {
                        continue;
                    }
                    let scale = score::of_run(&name);
                    if indexes.get(&name).is_some_and(|ix| *ix.scale != *scale) {
                        indexes.remove(&name); // its block changed: read again on the new one
                    }
                    let ix = indexes.entry(name.clone()).or_insert_with(|| {
                        let cache = index_dir().join(format!("{name}-{:016x}.tsv", fnv(dir.to_string_lossy().as_bytes())));
                        Index::open(log.clone(), cache, scale.clone())
                    });
                    cat.runs[k].bytes = std::fs::metadata(&log).map(|m| m.len()).unwrap_or(0);
                    cat.runs[k].milestones = Arc::new(milestones(&dir));
                    cat.runs[k].best = std::fs::read(dir.join("best.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["id"].as_i64());
                    // Show the cached part at once, then the rest as it is read.
                    cat.runs[k].games = Arc::new(ix.rows.clone());
                    cat.runs[k].indexed = ix.indexed;
                    cat.runs[k].reading = ix.indexed < cat.runs[k].bytes;
                    if cat.runs[k].reading {
                        publish(&mut cat);
                    }
                    let shared = &mut cat;
                    let res = ix.update(|ix| {
                        shared.runs[k].games = Arc::new(ix.rows.clone());
                        shared.runs[k].indexed = ix.indexed;
                        publish(shared);
                    });
                    let r = &mut cat.runs[k];
                    r.error = res.err();
                    r.games = Arc::new(ix.rows.clone());
                    r.indexed = ix.indexed;
                    r.bytes = r.bytes.max(ix.indexed);
                    r.reading = false;
                    if r.error.is_none() {
                        r.modified = m;
                    }
                    publish(&mut cat);
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

/// A game's story, from what the catalog has of it: a file (and its run's log entry, when the
/// file is a milestone or best of an indexed run), or a log game (and its saved replay).
pub fn load(cat: &Catalog, file: Option<&Path>, run: Option<&str>, game: Option<i64>) -> Result<Story, String> {
    let file_row = |id: Option<i64>| run.and_then(|r| cat.run(r)).zip(id).and_then(|(r, id)| row(r, id));
    let replay = match file {
        Some(p) => {
            let v: Value = serde_json::from_slice(&std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?).map_err(|e| e.to_string())?;
            let src = p.to_string_lossy().to_string();
            let mut st = if v.get("plan").is_some() && v.get("results").is_some() { story::from_bench(&v, &src) } else { story::from_replay(&v, &src) };
            settle(&mut st, score::of_run(run.unwrap_or("")), file_row(game));
            Some(st)
        }
        None => None,
    };
    let logged = match (run.and_then(|r| cat.run(r)), game) {
        (Some(r), Some(id)) => {
            match row(r, id) {
                Some(row) => Some(story::from_log(&read_game(&r.dir, row)?, &r.name, cat.setups.get(&r.name))),
                None if file.is_none() => return Err(format!("game {id} is not in the index of {}'s log yet", r.name)),
                None => None,
            }
        }
        _ => None,
    };
    let logged = logged.map(|mut l| {
        if let (Some(r), Some(id)) = (run.and_then(|r| cat.run(r)), game) {
            with_reasons(&mut l, &r.dir, &r.name, id);
        }
        l
    });
    match (logged, replay) {
        (Some(l), Some(rp)) => {
            let mut m = story::merge(l, &rp);
            if let (Some(r), Some(id)) = (run.and_then(|r| cat.run(r)), game) {
                with_reasons(&mut m, &r.dir, &r.name, id);
            }
            Ok(m)
        }
        (Some(l), None) => {
            // A log game with a replay saved for it.
            let saved = run.and_then(|r| cat.run(r)).and_then(|r| r.milestones.get(&game?)?.replay.clone()).map(|f| cat.replays_dir.join(f));
            match saved.and_then(|p| std::fs::read(&p).ok().map(|b| (p, b))).and_then(|(p, b)| Some((p, serde_json::from_slice::<Value>(&b).ok()?))) {
                Some((p, v)) => {
                    let mut rp = story::from_replay(&v, &p.to_string_lossy());
                    settle(&mut rp, l.scale.clone(), None);
                    Ok(story::merge(l, &rp))
                }
                None => Ok(l),
            }
        }
        (None, Some(rp)) => Ok(rp),
        (None, None) => Err("nothing to read for this game".into()),
    }
}

/// The refusal reasons of a log game, from its run's frames.jsonl.gz when the run has one (older
/// runs do not: their refusals stay "refused by the game").
pub fn with_reasons(st: &mut Story, dir: &Path, run: &str, id: i64) {
    let path = dir.join("frames.jsonl.gz");
    if !path.exists() {
        return;
    }
    let cache = index_dir().join(format!("{run}.frames.tsv"));
    let Ok(rows) = crate::frames::index(&path, &cache) else { return };
    let at = match rows.binary_search_by_key(&id, |r| r.0) {
        Ok(k) => Some(rows[k]),
        Err(_) => rows.iter().find(|r| r.0 == id).copied(),
    };
    if let Some((_, off, len)) = at {
        if let Ok(v) = crate::frames::read(&path, off, len) {
            story::add_reasons(st, &v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shc-console-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Your game's scale's score of a town.
    fn yours(gold: i64, people: i64) -> f64 {
        let (g, p) = (gold as f64, people as f64);
        (Scale::yours().live_score(&|k| if k == "gold" { Some(g) } else if k == "people" { Some(p) } else { None }).unwrap() * 100.0).round() / 100.0
    }

    fn line(id: i64, gold: i64, people: i64) -> String {
        format!(
            "{{\"id\":{id},\"parent\":{},\"ops\":[\"a\",\"b\"],\"score\":[{},{gold},{people}],\"summary\":{{\"peak\":{},\"failed\":2}},\"genome\":{{\"lanes\":[]}}}}\n",
            id - 1,
            yours(gold, people),
            people + 5
        )
    }

    #[test]
    fn the_index_reads_appends_and_keeps_its_cache() {
        let d = tmp("index");
        let log = d.join("games.jsonl");
        let cache = d.join("cache").join("run.tsv");
        std::fs::write(&log, format!("{}{}", line(0, 100, 4), line(1, 13017, 304))).unwrap();
        let mut ix = Index::open(log.clone(), cache.clone(), Arc::new(Scale::yours()));
        assert!(ix.update(|_| {}).unwrap());
        assert_eq!(ix.rows.len(), 2);
        let r = &ix.rows[1];
        assert_eq!((r.id, r.gold, r.people, r.peak, r.failed, r.parent, &*r.ops), (1, 13017, 304, 309, 2, 0, "a b"));
        assert!((r.score - 100.0).abs() < 0.2, "{}", r.score);
        // Its line, read back from its place.
        assert_eq!(read_game(&d, r).unwrap()["score"][1], 13017);
        // A half-written line is left for later; the cache holds what was read.
        let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        f.write_all(line(2, 500, 10).as_bytes()).unwrap();
        f.write_all(b"{\"id\":3,\"sco").unwrap();
        drop(f);
        assert!(ix.update(|_| {}).unwrap());
        assert_eq!(ix.rows.len(), 3);
        let again = Index::open(log.clone(), cache.clone(), Arc::new(Scale::yours()));
        assert_eq!(again.rows, ix.rows);
        assert_eq!(again.indexed, ix.indexed);
        // The rest of the line arrives; a reopened index reads only that.
        let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        f.write_all(b"re\":[1.0,7,8],\"summary\":{}}\nnot json\n").unwrap();
        drop(f);
        let mut again = Index::open(log.clone(), cache.clone(), Arc::new(Scale::yours()));
        assert!(again.update(|_| {}).unwrap());
        assert_eq!(again.rows.len(), 5);
        assert_eq!((again.rows[3].id, again.rows[3].gold, again.rows[3].peak), (3, 7, 8));
        assert_eq!(again.rows[4].id, -1);
        assert_eq!(read_game(&d, &again.rows[3]).unwrap()["id"], 3);
        // A new log under the same name starts the index again.
        std::fs::write(&log, line(0, 9, 9)).unwrap();
        assert!(again.update(|_| {}).unwrap());
        assert_eq!(again.rows.len(), 1);
        assert_eq!(again.rows[0].gold, 9);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_index_keeps_checkpoints_and_when_plans_act() {
        let d = tmp("deep");
        let log = d.join("games.jsonl");
        let cache = d.join("cache").join("run.tsv");
        // A game of today's log, and one of an older log without diag or steps.
        let new = r#"{"id":0,"parent":null,"ops":["random"],"score":[7.4,1019,21],"summary":{"gold":1019,"people":21,"failed":3,"steps":12,"peak":58,"checks":{"2400":[126,35,58],"4800":[0,58,58],"24000":[1019,21,58]}},"diag":{"ticks":{"1":[0,16,64,66],"0":[4,6,8,10,12],"2":[89,91,108]}}}"#;
        let old = r#"{"id":1,"parent":0,"ops":["tweak"],"score":[5.0,2900,4],"summary":{"gold":2900,"people":4,"peak":10}}"#;
        std::fs::write(&log, format!("{new}\n{old}\n")).unwrap();
        let mut ix = Index::open(log.clone(), cache.clone(), Arc::new(Scale::yours()));
        ix.update(|_| {}).unwrap();
        let (a, b) = (&ix.rows[0], &ix.rows[1]);
        // 12 ticks sorted: 0 4 6 8 10 12 16 64 66 89 91 108; half = 6th, 90% = 11th (ceil 10.8).
        assert_eq!(a.act, [12, 91]);
        assert_eq!((a.failed, a.steps), (3, 12));
        assert_eq!(a.checks[0], [126, 35]);
        assert_eq!(a.checks[1], [0, 58]);
        assert_eq!(a.checks[2], [-1, -1]);
        assert_eq!(a.checks[9], [1019, 21]);
        assert_eq!((b.act, b.steps, b.failed, b.checks[9]), ([-1, -1], -1, -1, [-1, -1]));
        // The cache gives the same rows back.
        let again = Index::open(log.clone(), cache.clone(), Arc::new(Scale::yours()));
        assert_eq!(again.rows, ix.rows);
        // A cache of the older format is read again from the log, not misread.
        let text = std::fs::read_to_string(&cache).unwrap().replacen(&format!("shc-console-index {CACHE_VERSION}"), "shc-console-index 1", 1);
        std::fs::write(&cache, text).unwrap();
        let mut old_cache = Index::open(log.clone(), cache.clone(), Arc::new(Scale::yours()));
        assert!(old_cache.rows.is_empty());
        assert!(old_cache.update(|_| {}).unwrap());
        assert_eq!(old_cache.rows, ix.rows);
        assert!(std::fs::read_to_string(&cache).unwrap().starts_with(&format!("shc-console-index {CACHE_VERSION} ")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn tick_shares() {
        assert_eq!(tick_share(&[], 50), -1);
        assert_eq!(tick_share(&[7], 50), 7);
        assert_eq!(tick_share(&[1, 2, 3, 4], 50), 2);
        assert_eq!(tick_share(&[1, 2, 3, 4], 90), 4);
        assert_eq!(tick_share(&(1..=10).collect::<Vec<_>>(), 90), 9);
    }

    #[test]
    fn file_names() {
        assert_eq!(kind_of("bot-econ2.json", false), (Kind::Best, "econ2".into(), None));
        assert_eq!(kind_of("econ2-g00141.json", false), (Kind::Milestone, "econ2".into(), Some(141)));
        assert_eq!(kind_of("play-2.json", false), (Kind::Human, String::new(), None));
        assert_eq!(kind_of("human-play-2-13017g.json", true).0, Kind::Human);
        assert_eq!(kind_of("check-0g.json", true).0, Kind::Bench);
        assert_eq!(kind_of("whatever.json", false).0, Kind::Other);
        assert_eq!(game_in_title("Bot econ2: 6,923 gold, 154 people (game 58364)"), Some(58364));
        // A round's best of a run that learns by playing: its run, and its game from the title.
        assert_eq!(kind_of("econ7-r0015.json", false), (Kind::Milestone, "econ7".into(), None));
        assert_eq!(kind_of("econ7-from-champion-r0002.json", false), (Kind::Milestone, "econ7-from-champion".into(), None));
        assert_eq!(game_in_title("econ7 game 3913: score 32.24 (59 gold, 98 people), round 15"), Some(3913));
        assert_eq!(game_in_title("econ2 game 1,764: most people"), Some(1764));
    }
}
