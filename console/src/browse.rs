//! The Replays tab: every game the console can read (saved replays, benchmark records, and every game
//! of every training run's log), sortable and filterable, and one game told in words: its
//! timeline, the town at checkpoints, the goods and the buildings. Play puts it in a game window.

#[cfg(test)]
use crate::local::RunFile;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke};

use crate::data::{self, commas, Shared};
use crate::names::{self, Act};
use crate::runs::{self, Catalog, Kind};
use crate::story::{self, Status, Story};
use crate::score::{self, Scale};
use crate::shown::Shown;
use crate::{win, ACCENT, BAD, BG, DIM, FG, PANEL, RESEARCH, TRAIN};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    File(PathBuf),
    Game(String, i64),
}

#[derive(Clone, PartialEq)]
pub enum Source {
    All,
    Saved,
    Run(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Col {
    Score,
    Gold,
    People,
    /// A run's part beyond gold and people (the index's `extra`, by its place).
    Extra(usize),
    Peak,
    Failed,
    Run,
    Game,
    Round,
    When,
}

/// Which of a run's games are listed.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Games {
    /// His own play (not the practice games).
    Own,
    /// Only the practice games: his games played again with one decision forced.
    Practice,
    /// Only the practice games that ended above the game they were played from.
    Better,
    Both,
}

impl Games {
    fn label(self) -> &'static str {
        match self {
            Games::Own => "his own games",
            Games::Practice => "practice games only",
            Games::Better => "practice that beat its original",
            Games::Both => "his own and practice",
        }
    }
    fn takes(self, practice: bool) -> bool {
        match self {
            Games::Own => !practice,
            Games::Practice | Games::Better => practice,
            Games::Both => true,
        }
    }
}

/// The round a network's game was played in, from its description ("round 295 · ..."; None: a plan
/// search's game, or a saved file).
fn round_of(ops: &str) -> Option<i64> {
    ops.strip_prefix("round ")?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// The sort menu's choices: (label, column, descending).
const SORTS: [(&str, Col, bool); 7] = [
    ("best score first", Col::Score, true),
    ("newest first", Col::Game, true),
    ("oldest first", Col::Game, false),
    ("latest round first", Col::Round, true),
    ("most people", Col::People, true),
    ("most gold", Col::Gold, true),
    ("lowest score first", Col::Score, false),
];

#[derive(Clone, Copy, PartialEq)]
enum Pane {
    Timeline,
    Town,
    Goods,
    Buildings,
    Plan,
}

#[derive(Clone)]
struct Item {
    key: Key,
    kind: Kind,
    run: String,
    game: Option<i64>,
    title: String,
    score: Option<f32>,
    scale: Arc<Scale>,
    extra: Box<[Box<str>]>,
    /// A game a network played: its opening ("" else).
    opening: Box<str>,
    /// A practice game (not his own play).
    practice: bool,
    /// A practice game: its score less its original's (None: the original is not in the list's index).
    vs: Option<f32>,
    round: Option<i64>,
    gold: i64,
    people: i64,
    peak: Option<i64>,
    failed: Option<i64>,
    when: Option<SystemTime>,
    saved: bool,
}

type Loaded = Arc<Mutex<Option<(Key, Result<Arc<Story>, String>)>>>;

pub struct Browser {
    source: Source,
    query: String,
    min_score: f64,
    /// Which games are listed: his own, the practice games, or both.
    games: Games,
    /// Only games of these rounds (first, last; 0: no limit). A game with no round is left out
    /// when either is set.
    rounds: (i64, i64),
    sort: (Col, bool),
    list: Vec<Item>,
    /// The scales in the list, the most rows first (more than one: scores sort within each).
    scales: Vec<(Arc<Scale>, usize)>,
    built: Option<(u64, Source, String, (u64, Games, (i64, i64)), (Col, bool), u64)>,
    /// When the list was last made (new games of a running search: at most every few seconds).
    built_at: Option<std::time::Instant>,
    /// Where the chosen game is in the list, and for which list and choice that was worked out.
    at: Option<usize>,
    at_for: Option<(u64, Option<Key>)>,
    list_gen: u64,
    pub chosen: Option<Key>,
    loaded: Loaded,
    loading: Option<Key>,
    /// The catalog's state when the shown game was read (a game not yet indexed is read again).
    loaded_gen: u64,
    pane: Pane,
    acts: HashSet<&'static str>,
    problems: bool,
    tl_query: String,
    works_sort: (usize, bool),
    pub speed: i64,
    scroll_to: bool,
    /// A game to start playing as soon as it is opened and read ("Play the original" from a
    /// practice game, or the other way round).
    play_when_read: Option<Key>,
    /// "Why" asked for the opened log game: (run, game), taken by the console.
    pub open_why: Option<(String, i64)>,
    /// "Runs ⏷" is open.
    menu_runs: bool,
}

const ACT_GROUPS: [(&str, &[Act]); 6] = [
    ("Builds", &[Act::Build]),
    ("Market", &[Act::Market]),
    ("Tax & rations", &[Act::Tax, Act::Rations]),
    ("Sleep · delete · choose", &[Act::Sleep, Act::Delete, Act::Choose, Act::Other, Act::Rule]),
    ("Waits", &[Act::Wait]),
    ("Setup", &[Act::Setup]),
];

fn act_group(a: Act) -> &'static str {
    ACT_GROUPS.iter().find(|g| g.1.contains(&a)).map(|g| g.0).unwrap_or("Sleep · delete · choose")
}

fn act_colour(a: Act) -> Color32 {
    match a {
        Act::Build => FG,
        Act::Market => Color32::from_rgb(0xf2, 0xc1, 0x4e),
        Act::Tax | Act::Rations => Color32::from_rgb(0x6a, 0xa8, 0xff),
        Act::Wait => Color32::from_rgb(0xb7, 0x9c, 0xff),
        Act::Setup => DIM,
        _ => Color32::from_rgb(0x5f, 0xd4, 0xd0),
    }
}

fn kind_colour(k: Kind) -> Color32 {
    match k {
        Kind::Best => TRAIN,
        Kind::Milestone => ACCENT,
        Kind::Human => RESEARCH,
        Kind::Bench => Color32::from_rgb(0xb7, 0x9c, 0xff),
        _ => Color32::from_white_alpha(40),
    }
}

impl Browser {
    pub fn new() -> Browser {
        Browser {
            source: Source::All,
            query: String::new(),
            min_score: 0.0,
            games: Games::Own,
            rounds: (0, 0),
            sort: (Col::Score, true),
            list: Vec::new(),
            scales: Vec::new(),
            built: None,
            built_at: None,
            at: None,
            at_for: None,
            list_gen: 0,
            chosen: None,
            loaded: Arc::new(Mutex::new(None)),
            loading: None,
            loaded_gen: 0,
            pane: match std::env::args().skip_while(|a| a != "--pane").nth(1).as_deref() {
                Some("town") => Pane::Town,
                Some("goods") => Pane::Goods,
                Some("buildings") => Pane::Buildings,
                Some("plan") => Pane::Plan,
                _ => Pane::Timeline,
            },
            acts: ACT_GROUPS.iter().map(|g| g.0).filter(|g| *g != "Setup").collect(),
            problems: std::env::args().any(|a| a == "--problems"),
            tl_query: String::new(),
            works_sort: (0, false),
            speed: 300,
            scroll_to: false,
            open_why: None,
            play_when_read: None,
            menu_runs: crate::shown::opened("runs"),
        }
    }

    /// The list, rebuilt when the catalog or the filters change.
    /// Makes the list again when something changed. Returns true when new games are waiting
    /// (the list is made again at most every 4 s for them: it is tens of thousands of rows, and
    /// a running search logs a game about every second).
    fn rebuild(&mut self, cat: &Catalog, listed: &Shown) -> bool {
        // A run hidden in "Runs ⏷" is not listed: not its own button, not in "All".
        if let Source::Run(n) = &self.source {
            if !listed.shows(n) {
                self.source = Source::All;
            }
        }
        let key = (cat.gen, self.source.clone(), self.query.clone(), (self.min_score.to_bits(), self.games, self.rounds), self.sort, listed.gen);
        if self.built.as_ref() == Some(&key) {
            return false;
        }
        if let Some(b) = &self.built {
            let only_new = (&b.1, &b.2, b.3, b.4, b.5) == (&key.1, &key.2, key.3, key.4, key.5);
            if only_new && !self.list.is_empty() && self.built_at.is_some_and(|t| t.elapsed().as_secs_f32() < 4.0) {
                return true;
            }
        }
        self.built = Some(key);
        self.built_at = Some(std::time::Instant::now());
        self.list_gen += 1;
        let mut list: Vec<Item> = Vec::new();
        let in_runs = |run: &str, game: Option<i64>| -> bool {
            // A milestone file whose game the run's index has: listed once, as the log game.
            game.is_some_and(|g| cat.run(run).is_some_and(|r| r.games.last().is_some_and(|l| l.id >= g)))
        };
        let files = matches!(self.source, Source::All | Source::Saved);
        let hidden_run = |run: &str| !run.is_empty() && cat.run(run).is_some() && !listed.shows(run);
        if files {
            for f in &cat.files {
                if self.source == Source::All && f.kind == Kind::Milestone && in_runs(&f.run, f.game) {
                    continue;
                }
                // "All": a hidden run's saved files are left out too ("Saved" lists every file).
                if self.source == Source::All && hidden_run(&f.run) {
                    continue;
                }
                list.push(Item {
                    key: Key::File(f.path.clone()),
                    kind: f.kind,
                    run: f.run.clone(),
                    game: f.game,
                    title: f.title.clone(),
                    score: f.score.map(|v| v as f32),
                    scale: cat.scale(&f.run),
                    extra: Box::new([]),
                    opening: "".into(),
                    practice: false,
                    vs: None,
                    round: None,
                    gold: f.gold,
                    people: f.people,
                    peak: f.peak,
                    failed: None,
                    when: Some(f.modified),
                    saved: true,
                });
            }
        }
        for r in &cat.runs {
            let take = match &self.source {
                Source::All => listed.shows(&r.name),
                Source::Run(n) => *n == r.name,
                Source::Saved => false,
            };
            if !take {
                continue;
            }
            let scale = cat.scale(&r.name);
            // Practice games only when asked for (they are not his own play).
            // (The originals' scores, by game: only looked up when practice games are listed.)
            let by_id: std::collections::HashMap<i64, f32> = if self.games == Games::Own { Default::default() } else { r.games.iter().filter(|g| g.id >= 0 && !g.practice).map(|g| (g.id, g.score)).collect() };
            for g in r.games.iter().filter(|g| g.id >= 0 && self.games.takes(g.practice)) {
                let vs = if g.practice { by_id.get(&(g.parent as i64)).map(|o| g.score - o) } else { None };
                if self.games == Games::Better && !vs.is_some_and(|d| d > 0.0) {
                    continue;
                }
                let m = r.milestones.get(&g.id);
                let best = r.best == Some(g.id);
                let title = match (m, best) {
                    _ if g.practice => format!("practice, from game {}: {}", commas(g.parent as i64), g.ops),
                    (Some(m), _) => m.why.clone(),
                    (None, true) => "the run's best".to_string(),
                    _ if g.ops.starts_with("round ") => g.ops.to_string(),
                    _ if &*g.ops == "policy" => "a game he played (an early record: no description kept)".to_string(),
                    _ => format!("changes: {}", if g.ops.is_empty() { "-" } else { &g.ops }),
                };
                list.push(Item {
                    key: Key::Game(r.name.clone(), g.id),
                    kind: if best { Kind::Best } else if m.is_some() { Kind::Milestone } else { Kind::Game },
                    run: r.name.clone(),
                    game: Some(g.id),
                    title,
                    score: Some(g.score),
                    scale: scale.clone(),
                    extra: g.extra.clone(),
                    opening: g.opening.clone(),
                    practice: g.practice,
                    vs,
                    round: round_of(&g.ops),
                    gold: g.gold as i64,
                    people: g.people as i64,
                    peak: Some(g.peak as i64),
                    failed: (g.failed >= 0).then_some(g.failed as i64),
                    when: None,
                    saved: m.is_some_and(|m| m.replay.is_some()),
                });
            }
        }
        let q = self.query.trim().to_lowercase();
        if !q.is_empty() {
            let words: Vec<&str> = q.split_whitespace().collect();
            list.retain(|it| {
                let hay = format!("{} {} g{} {} {} {}", it.title.to_lowercase(), it.run, it.game.map(|g| g.to_string()).unwrap_or_default(), it.kind.label(), key_name(&it.key), it.opening.to_lowercase());
                words.iter().all(|w| match w.parse::<i64>() {
                    Ok(n) => it.game == Some(n) || hay.contains(w),
                    Err(_) => hay.contains(w),
                })
            });
        }
        if self.min_score > 0.0 {
            list.retain(|it| it.score.is_some_and(|v| v as f64 >= self.min_score));
        }
        let (from, to) = self.rounds;
        if from > 0 || to > 0 {
            list.retain(|it| it.round.is_some_and(|r| r >= from && (to <= 0 || r <= to)));
        }
        // The scales in the list: scores of different scales are never sorted as one (by score,
        // the rows of each scale stay together, the scale with the most rows first).
        let mut scales: Vec<(Arc<Scale>, usize)> = Vec::new();
        for it in &list {
            match scales.iter_mut().find(|s| s.0.same(&it.scale)) {
                Some(s) => s.1 += 1,
                None => scales.push((it.scale.clone(), 1)),
            }
        }
        scales.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.kind.cmp(&b.0.kind)));
        let rank = |s: &Scale| scales.iter().position(|x| x.0.same(s)).unwrap_or(0);
        let num = |it: &Item, k: usize| it.extra.get(k).and_then(|t| score::number_of(t));
        let (col, desc) = self.sort;
        list.sort_by(|a, b| {
            let sc = |x: &Item| x.score.unwrap_or(f32::NEG_INFINITY);
            let o = match col {
                // (Desc puts the first scale first too.)
                Col::Score => rank(&b.scale).cmp(&rank(&a.scale)).then(sc(a).total_cmp(&sc(b))),
                Col::Gold => a.gold.cmp(&b.gold),
                Col::People => a.people.cmp(&b.people),
                Col::Extra(k) => num(a, k).unwrap_or(f64::NEG_INFINITY).total_cmp(&num(b, k).unwrap_or(f64::NEG_INFINITY)).then_with(|| a.extra.get(k).cmp(&b.extra.get(k))),
                Col::Peak => a.peak.cmp(&b.peak),
                Col::Failed => a.failed.cmp(&b.failed),
                Col::Run => a.run.cmp(&b.run).then(a.game.cmp(&b.game)),
                Col::Game => a.game.cmp(&b.game).then(a.run.cmp(&b.run)),
                Col::Round => a.round.cmp(&b.round).then(a.game.cmp(&b.game)),
                Col::When => a.when.cmp(&b.when).then(a.run.cmp(&b.run)).then(a.game.cmp(&b.game)),
            };
            let o = o.then(rank(&b.scale).cmp(&rank(&a.scale))).then(sc(a).total_cmp(&sc(b)));
            if desc {
                o.reverse()
            } else {
                o
            }
        });
        self.list = list;
        self.scales = scales;
        false
    }

    /// The opened game's story, once it is read.
    pub fn loaded_story(&self) -> Option<Arc<Story>> {
        let l = self.loaded.lock().unwrap();
        match (&self.chosen, l.as_ref()) {
            (Some(c), Some((k, Ok(s)))) if c == k => Some(s.clone()),
            _ => None,
        }
    }

    /// Open a game: its story is read off the interface thread.
    pub fn open(&mut self, key: Key, cat: Arc<Catalog>, wake: impl Fn() + Send + 'static) {
        self.chosen = Some(key.clone());
        if self.loaded.lock().unwrap().as_ref().is_some_and(|l| l.0 == key) || self.loading.as_ref() == Some(&key) {
            return;
        }
        self.loading = Some(key.clone());
        self.loaded_gen = cat.gen;
        let out = self.loaded.clone();
        std::thread::spawn(move || {
            let res = match &key {
                Key::File(p) => {
                    let f = cat.files.iter().find(|f| &f.path == p);
                    let (run, game) = f.map(|f| (f.run.clone(), f.game)).unwrap_or_default();
                    runs::load(&cat, Some(p), (!run.is_empty()).then_some(run.as_str()), game)
                }
                Key::Game(run, id) => runs::load(&cat, None, Some(run), Some(*id)),
            };
            *out.lock().unwrap() = Some((key, res.map(Arc::new)));
            wake();
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, cat: Arc<Catalog>, s: &Shared, shared: &data::Handle, offline: bool, listed: &mut Shown) {
        if self.rebuild(&cat, listed) {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        if self.loading.is_some() && self.loaded.lock().unwrap().as_ref().map(|l| &l.0) == self.loading.as_ref() {
            self.loading = None;
        }
        // A game that could not be read (its run's log not indexed that far yet): again once the catalog moves on.
        let failed = self.loaded.lock().unwrap().as_ref().filter(|l| l.1.is_err()).map(|l| l.0.clone());
        if let Some(k) = failed {
            if self.loading.is_none() && cat.gen != self.loaded_gen && self.chosen.as_ref() == Some(&k) {
                *self.loaded.lock().unwrap() = None;
                self.open(k, cat.clone(), wake(ctx));
            }
        }
        // Keys: up and down move through the list.
        if !ctx.wants_keyboard_input() && !self.list.is_empty() {
            let step = ctx.input(|i| i.key_pressed(egui::Key::ArrowDown) as i64 - i.key_pressed(egui::Key::ArrowUp) as i64);
            if step != 0 {
                let at = self.chosen.as_ref().and_then(|c| self.list.iter().position(|it| &it.key == c)).map(|k| k as i64).unwrap_or(-1);
                let k = (at + step).clamp(0, self.list.len() as i64 - 1) as usize;
                let key = self.list[k].key.clone();
                self.open(key, cat.clone(), wake(ctx));
                self.scroll_to = true;
            }
        }
        if self.chosen.is_none() {
            if let Some(first) = self.list.first() {
                let key = first.key.clone();
                self.open(key, cat.clone(), wake(ctx));
            }
        }
        egui::SidePanel::left("replay-list")
            .resizable(true)
            .default_width(760.0)
            .width_range(460.0..=1100.0)
            .frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(10.0, 8.0)))
            .show_inside(ui, |ui| self.list_ui(ui, ctx, &cat, listed));
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::symmetric(16.0, 10.0))).show_inside(ui, |ui| {
            let loaded = self.loaded.lock().unwrap().clone();
            match (&self.chosen, loaded) {
                (None, _) => {
                    ui.label(RichText::new("No game chosen.").color(DIM));
                }
                (Some(c), Some((k, res))) if &k == c => match res {
                    Ok(st) => self.detail(ui, ctx, &st, &cat, s, shared, offline),
                    Err(e) => {
                        ui.label(RichText::new(format!("Cannot read this game: {e}")).color(BAD));
                    }
                },
                _ => {
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Reading the game...").color(DIM));
                    });
                }
            }
        });
    }

    fn list_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, cat: &Arc<Catalog>, listed: &mut Shown) {
        // Where from: the runs listed ("Runs ⏷" hides a run without touching its files).
        ui.horizontal_wrapped(|ui| {
            let saved = cat.files.len();
            let hidden_run = |run: &str| !run.is_empty() && cat.run(run).is_some() && !listed.shows(run);
            let files_all = cat.files.iter().filter(|f| !hidden_run(&f.run)).count();
            let total: usize = cat.runs.iter().filter(|r| listed.shows(&r.name)).map(|r| r.games.len()).sum::<usize>() + files_all;
            if ui.selectable_label(self.source == Source::All, format!("All {}", commas(total as i64))).on_hover_text("Saved replays and every game of every listed run").clicked() {
                self.source = Source::All;
            }
            if ui.selectable_label(self.source == Source::Saved, format!("Saved {saved}")).on_hover_text("Replay files (the repo's replays folder) and benchmark records (runs/bot)").clicked() {
                self.source = Source::Saved;
            }
            for r in cat.runs.iter().filter(|r| listed.shows(&r.name)) {
                let on = self.source == Source::Run(r.name.clone());
                let mut text = RichText::new(format!("{} {}", r.name, commas(r.games.len() as i64)));
                if r.live() {
                    text = text.color(if on { Color32::WHITE } else { TRAIN });
                }
                let tip = if r.live() { "This run is going on: its new games appear as they are logged" } else { "Every game this run logged" };
                if ui.selectable_label(on, text).on_hover_text(tip).clicked() {
                    self.source = Source::Run(r.name.clone());
                }
            }
            let menu: Vec<(String, Color32, String)> = cat.runs.iter().map(|r| (r.name.clone(), if r.live() { TRAIN } else { FG }, format!("{} games{}", commas(r.games.len() as i64), if r.live() { ", live" } else { "" }))).collect();
            listed.menu(ui, &mut self.menu_runs, &menu);
        });
        // Runs still being read: the one being read, and the ones waiting for it.
        for r in cat.runs.iter().filter(|r| r.error.is_some()) {
            ui.label(RichText::new(format!("{}: cannot read its log: {}", r.name, r.error.as_deref().unwrap_or(""))).color(BAD).small());
        }
        let reading: Vec<&runs::Run> = cat.runs.iter().filter(|r| !r.done() && r.error.is_none()).collect();
        // Always the same room for it, used or not: the list below must not jump each time a
        // running search logs a game and its log is read a moment.
        let (slot, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 16.0), egui::Sense::hover());
        if let Some(r) = reading.iter().find(|r| r.indexed > 0).or(reading.first()) {
            let f = r.indexed as f32 / r.bytes.max(1) as f32;
            let rest: Vec<&str> = reading.iter().filter(|x| x.name != r.name).map(|x| x.name.as_str()).collect();
            let more = if rest.is_empty() { String::new() } else { format!("; then {}", rest.join(", ")) };
            ui.put(slot, egui::ProgressBar::new(f).desired_height(16.0).text(RichText::new(format!("reading {}'s log: {} games, {:.0}%{more}", r.name, commas(r.games.len() as i64), f * 100.0)).small()));
        }
        if cat.runs_dir.is_none() {
            ui.label(RichText::new("The trainer's runs folder was not found (set SHC_RUNS or --runs): only saved replays are listed.").color(DIM).small());
        }
        // From the right: the small controls take what they need and the search box the rest. (A row
        // wider than the panel makes the panel wider than its limit, and its edge can then not be
        // dragged.)
        ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Search: game number, 'most gold', 'bread', 'aim_food', an opening...").desired_width(ui.available_width()));
        ui.add_space(2.0);
        // The filters and the order, in words (a second row: it wraps on a narrow panel, never wider than it).
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Show").color(DIM));
            egui::ComboBox::from_id_salt("browse-games").selected_text(self.games.label()).width(200.0).show_ui(ui, |ui| {
                for g in [Games::Own, Games::Practice, Games::Better, Games::Both] {
                    ui.selectable_value(&mut self.games, g, g.label());
                }
            }).response.on_hover_text("Practice games are his games played again with one decision forced: not his own play (marked [practice])");
            ui.add_space(8.0);
            ui.label(RichText::new("Sort").color(DIM));
            let now = SORTS.iter().find(|x| (x.1, x.2) == self.sort).map(|x| x.0).unwrap_or("by the column clicked");
            egui::ComboBox::from_id_salt("browse-sort").selected_text(now).width(140.0).show_ui(ui, |ui| {
                for (label, col, desc) in SORTS {
                    if ui.selectable_label(self.sort == (col, desc), label).clicked() {
                        self.sort = (col, desc);
                    }
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Rounds").color(DIM)).on_hover_text("Only games played in these rounds (0: no limit)");
            ui.add(egui::DragValue::new(&mut self.rounds.0).range(0..=1_000_000).speed(1.0));
            ui.label(RichText::new("to").color(DIM));
            ui.add(egui::DragValue::new(&mut self.rounds.1).range(0..=1_000_000).speed(1.0));
            ui.add_space(8.0);
            ui.label(RichText::new("Score ≥").color(DIM)).on_hover_text("On each run's own scale");
            ui.add(egui::DragValue::new(&mut self.min_score).range(0.0..=100_000.0).speed(0.5).max_decimals(1));
            if (self.games != Games::Own || self.rounds != (0, 0) || self.min_score > 0.0 || !self.query.is_empty()) && ui.small_button("clear").on_hover_text("All filters off").clicked() {
                (self.games, self.rounds, self.min_score) = (Games::Own, (0, 0), 0.0);
                self.query.clear();
            }
        });
        ui.add_space(4.0);

        // The table.
        // The columns: the score, then one run's own parts (a run chosen), or the gold and people
        // every game has (a list of several runs).
        let single = match &self.source {
            Source::Run(n) => Some(cat.scale(n)),
            _ => None,
        };
        let mut cols: Vec<(Col, String, f32)> = vec![(Col::Score, "Score".into(), 62.0)];
        match &single {
            Some(sc) => {
                let mut k = 0;
                for p in &sc.parts {
                    let c = match p.key.as_str() {
                        "gold" => Col::Gold,
                        "people" => Col::People,
                        _ => {
                            k += 1;
                            Col::Extra(k - 1)
                        }
                    };
                    let mut name = p.label.clone();
                    if let Some(f) = name.get(..1) {
                        name = f.to_uppercase() + &name[1..];
                    }
                    cols.push((c, name, if p.key == "gold" { 70.0 } else { 62.0f32.max(8.0 * p.label.len() as f32).min(110.0) }));
                }
            }
            None => cols.extend([(Col::Gold, "Gold".into(), 70.0), (Col::People, "People".into(), 58.0)]),
        }
        cols.extend([(Col::Peak, "Peak".into(), 50.0), (Col::Failed, "Refused".into(), 46.0), (Col::Run, "Run".into(), 62.0), (Col::Game, "Game".into(), 64.0), (Col::Round, "Round".into(), 52.0)]);
        if !cols.iter().any(|c| c.0 == self.sort.0) {
            self.sort = (Col::Score, true);
        }
        let score_tip = match &single {
            Some(sc) => format!("{}\n{}", sc.label, sc.long),
            None if self.scales.len() > 1 => "Each run's own score: runs that count differently are sorted apart (see below the list)".into(),
            None => self.scales.first().map(|s| format!("{}\n{}", s.0.label, s.0.long)).unwrap_or_default(),
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(10.0);
            for (col, name, w) in &cols {
                let (col, w) = (col, *w);
                let mark = if self.sort.0 == *col { if self.sort.1 { " ⏷" } else { " ⏶" } } else { "" };
                let mut r = ui.add_sized([w, 20.0], egui::SelectableLabel::new(self.sort.0 == *col, RichText::new(format!("{name}{mark}")).small()));
                if *col == Col::Score && !score_tip.is_empty() {
                    r = r.on_hover_text(&score_tip);
                }
                if r.clicked() {
                    self.sort = if self.sort.0 == *col { (*col, !self.sort.1) } else { (*col, !matches!(col, Col::Run)) };
                }
            }
            let mark = if self.sort.0 == Col::When { if self.sort.1 { " ⏷" } else { " ⏶" } } else { "" };
            if ui.add(egui::SelectableLabel::new(self.sort.0 == Col::When, RichText::new(format!("  What · when{mark}")).small())).on_hover_text("Sort by date (saved files)").clicked() {
                self.sort = (Col::When, if self.sort.0 == Col::When { !self.sort.1 } else { true });
            }
        });
        ui.separator();
        let row = 26.0;
        let n = self.list.len();
        if n == 0 {
            ui.label(RichText::new(if cat.gen == 0 { "Looking for replays..." } else { "No game matches." }).color(DIM));
            return;
        }
        let now = (self.list_gen, self.chosen.clone());
        if self.at_for.as_ref() != Some(&now) {
            self.at = self.chosen.as_ref().and_then(|c| self.list.iter().position(|it| &it.key == c));
            self.at_for = Some(now);
        }
        let at = self.at;
        let mut sa = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if self.scroll_to {
            if let Some(k) = at {
                // Keep the chosen row in view.
                sa = sa.vertical_scroll_offset((k as f32 * (row + ui.spacing().item_spacing.y) - 200.0).max(0.0));
            }
            self.scroll_to = false;
        }
        let mut open = None;
        let first = self.scales.first().map(|s| s.0.clone());
        sa.show_rows(ui, row, n, |ui, range| {
            for k in range {
                let it = &self.list[k];
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let resp = if it.opening.is_empty() { resp } else { resp.on_hover_text(format!("opening: {}", it.opening)) };
                let p = ui.painter_at(rect);
                let on = Some(k) == at;
                if on {
                    p.rect_filled(rect, 4.0, ACCENT.gamma_multiply(0.5));
                } else if resp.hovered() {
                    p.rect_filled(rect, 4.0, Color32::from_white_alpha(10));
                }
                p.rect_filled(egui::Rect::from_min_size(rect.min + egui::vec2(2.0, 4.0), egui::vec2(3.0, row - 8.0)), 1.0, kind_colour(it.kind));
                let y = rect.center().y;
                let mut x = rect.left() + 10.0;
                let mut cell = |text: String, w: f32, c: Color32, strong: bool| {
                    let f = if strong { FontId::proportional(15.0) } else { FontId::proportional(13.0) };
                    p.text(egui::pos2(x + w - 8.0, y), Align2::RIGHT_CENTER, text, f, c);
                    x += w;
                };
                for (col, _, w) in &cols {
                    match col {
                        Col::Score => {
                            let reached = it.score.is_some_and(|v| it.scale.reaches_you(v as f64));
                            let sc = if reached { RESEARCH } else if it.kind == Kind::Best { TRAIN } else { FG };
                            cell(it.score.map(|v| it.scale.fmt(v as f64)).unwrap_or_else(|| "-".into()), *w, sc, true);
                        }
                        Col::Gold => cell(commas(it.gold), *w, FG, false),
                        Col::People => cell(it.people.to_string(), *w, FG, false),
                        Col::Extra(k) => cell(it.extra.get(*k).map(|t| t.to_string()).unwrap_or_else(|| "-".into()), *w, FG, false),
                        Col::Peak => cell(it.peak.map(|p| p.to_string()).unwrap_or_default(), *w, DIM, false),
                        Col::Failed => cell(it.failed.map(|f| f.to_string()).unwrap_or_default(), *w, if it.failed.unwrap_or(0) > 0 { DIM } else { Color32::from_white_alpha(60) }, false),
                        Col::Run => cell(it.run.clone(), *w, DIM, false),
                        Col::Game => cell(it.game.map(commas).unwrap_or_default(), *w, DIM, false),
                        Col::Round => cell(it.round.map(|r| r.to_string()).unwrap_or_default(), *w, DIM, false),
                        Col::When => {}
                    }
                }
                // A row on another scale than the list's first says which.
                let mut tag = if first.as_ref().is_some_and(|f| !f.same(&it.scale)) { format!("[{}] ", it.scale.short) } else { String::new() };
                if it.practice {
                    // (With how it ended against the game it was played from.)
                    tag.insert_str(0, &match it.vs {
                        Some(d) => format!("[practice {}{:.1}] ", if d >= 0.0 { "+" } else { "" }, d),
                        None => "[practice] ".to_string(),
                    });
                }
                let star = if it.saved { "★ " } else { "" };
                let when = it.when.map(|t| format!("{}  ", win::local_time(t))).unwrap_or_default();
                let tail = format!("{tag}{star}{when}{}", short(&it.title));
                p.text(egui::pos2(x + 10.0, y), Align2::LEFT_CENTER, tail, FontId::proportional(13.0), if it.practice { BAD.gamma_multiply(0.8) } else if it.kind == Kind::Game { DIM } else { FG });
                if resp.clicked() {
                    open = Some(it.key.clone());
                }
            }
        });
        if let Some(k) = open {
            self.open(k, cat.clone(), wake(ctx));
        }
        ui.label(RichText::new(format!("{} games · ★ a replay file is saved · ↑ ↓ move", commas(n as i64))).color(DIM).small());
        if self.scales.len() > 1 {
            // Runs that count differently are never ranked as one.
            let each: Vec<String> = self.scales.iter().map(|(s, k)| format!("{} ({}, {} games)", s.label, s.short, commas(*k as i64))).collect();
            ui.label(RichText::new(format!("Scores on {} scales here, not comparable: {}. Sorted by score within each, the first scale first; [tag]: a row on another scale.", self.scales.len(), each.join("; "))).color(RESEARCH).small());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn detail(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, st: &Story, cat: &Arc<Catalog>, s: &Shared, shared: &data::Handle, offline: bool) {
        // The header: what it is, the result, and Play.
        ui.label(RichText::new(&st.title).strong().size(18.0));
        ui.horizontal_wrapped(|ui| {
            if let Some(run) = &st.run {
                ui.label(RichText::new(format!("run {run}")).color(DIM));
            }
            if let Some(g) = st.game {
                ui.label(RichText::new(format!("game {}", commas(g))).color(DIM));
            }
            if let (Some(run), Some(p)) = (&st.run, st.parent) {
                let (text, tip) = if st.practice { (format!("practice: played from game {}", commas(p)), "Open the game this practice game was played again from") } else { (format!("changed from game {}", commas(p)), "Open the game this plan was made from") };
                if ui.link(text).on_hover_text(tip).clicked() {
                    self.open(Key::Game(run.clone(), p), cat.clone(), wake(ctx));
                    self.scroll_to = true;
                }
            }
            ui.label(RichText::new(&st.source).color(DIM).small());
        });
        if st.practice {
            if let Some(n) = st.notes.first() {
                ui.label(RichText::new(n).color(RESEARCH)).on_hover_text("Practice games are never in the run's averages, best or charts");
            }
        }
        // The original and its practice games, side by side: which is open, how each ended, and a
        // way to open or play the other.
        let mut go: Option<(Key, bool)> = None;
        if let (Some(run), Some(id)) = (&st.run, st.game) {
            let games = cat.run(run).map(|r| &r.games[..]).unwrap_or(&[]);
            let find = |g: i64| games.iter().find(|x| x.id == g);
            let orig_id = if st.practice { st.parent } else { Some(id) };
            let kids: Vec<&runs::GameRow> = orig_id.map(|o| games.iter().filter(|x| x.practice && x.parent as i64 == o && x.id >= 0).collect()).unwrap_or_default();
            if st.practice || !kids.is_empty() {
                let sc = &st.scale;
                let can = !s.busy && s.manager_up && !offline;
                egui::Frame::none().stroke(egui::Stroke::new(1.0_f32, DIM.gamma_multiply(0.5))).inner_margin(8.0).rounding(4.0).show(ui, |ui| {
                    ui.label(RichText::new("Original and practice games").color(DIM).small());
                    let orig = orig_id.and_then(find);
                    let base = orig.map(|o| o.score);
                    let mut line = |ui: &mut egui::Ui, here: bool, label: String, row: Option<&runs::GameRow>, gid: i64, what: String| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(if here { "▸" } else { "  " }).color(ACCENT).strong());
                            let name = RichText::new(format!("{label} {}", commas(gid)));
                            ui.label(if here { name.strong().color(FG) } else { name.color(FG) });
                            match row {
                                Some(r) => {
                                    ui.label(RichText::new(sc.fmt(r.score as f64)).color(TRAIN).strong());
                                    if let Some(b) = base.filter(|_| r.practice) {
                                        let d = r.score - b;
                                        ui.label(RichText::new(format!("({}{:.1} against the original)", if d >= 0.0 { "+" } else { "" }, d)).color(if d >= 0.0 { TRAIN } else { BAD }));
                                    }
                                    ui.label(RichText::new(format!("{} people, {} gold", r.people, commas(r.gold as i64))).color(DIM));
                                }
                                None => {
                                    ui.label(RichText::new("(not in the list yet)").color(DIM));
                                }
                            }
                            if !what.is_empty() {
                                ui.label(RichText::new(what).color(RESEARCH));
                            }
                            if here {
                                ui.label(RichText::new("open now").color(DIM).small());
                            } else {
                                if ui.small_button("Open").clicked() {
                                    go = Some((Key::Game(run.clone(), gid), false));
                                }
                                if ui.add_enabled(can, egui::Button::new("▶ Play").small()).on_hover_text("Opens it and plays it in a game window").clicked() {
                                    go = Some((Key::Game(run.clone(), gid), true));
                                }
                            }
                        });
                    };
                    if let Some(o) = orig_id {
                        line(ui, !st.practice, "Original: game".into(), orig, o, String::new());
                    }
                    for k in kids.iter().take(12) {
                        let here = st.practice && k.id == id;
                        let what = match (&st.forced, here) {
                            (Some((f, d, t)), true) => format!("forced: {f}{} (he had drawn: {d})", t.map(|t| format!(" at tick {}", commas(t))).unwrap_or_default()),
                            _ => String::new(),
                        };
                        line(ui, here, "Practice: game".into(), Some(k), k.id, what);
                    }
                    if st.practice && !kids.iter().any(|k| k.id == id) {
                        let what = st.forced.as_ref().map(|(f, d, t)| format!("forced: {f}{} (he had drawn: {d})", t.map(|t| format!(" at tick {}", commas(t))).unwrap_or_default())).unwrap_or_default();
                        line(ui, true, "Practice: game".into(), find(id), id, what);
                    }
                    if kids.len() > 12 {
                        ui.label(RichText::new(format!("and {} more practice games", kids.len() - 12)).color(DIM).small());
                    }
                });
            }
        }
        if let Some((k, play)) = go {
            self.play_when_read = play.then(|| k.clone());
            self.open(k, cat.clone(), wake(ctx));
            self.scroll_to = true;
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let fig = |ui: &mut egui::Ui, label: &str, value: String, c: Color32| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(label).color(DIM).small());
                    ui.label(RichText::new(value).color(c).size(20.0));
                });
                ui.add_space(14.0);
            };
            // Its own score with its run's name for it, then the run's parts of it.
            let sc = &st.scale;
            let value = st.score.map(|v| sc.fmt(v)).unwrap_or_else(|| "-".into());
            fig(ui, &sc.label, value, if st.score.is_some_and(|v| sc.reaches_you(v)) { RESEARCH } else { TRAIN });
            for (label, v) in &st.parts {
                fig(ui, label, v.clone(), FG);
            }
            if let Some(p) = st.peak {
                fig(ui, "largest town", p.to_string(), FG);
            }
            fig(ui, "steps", commas(st.events.len() as i64), FG);
            let f = st.failed();
            fig(ui, "refused", f.to_string(), if f > 0 { BAD } else { DIM });
            let nr = st.not_reached();
            fig(ui, "never ran", nr.to_string(), if nr > 0 { RESEARCH } else { DIM });
        });
        ui.horizontal_wrapped(|ui| {
            let can = st.play.is_some() && !s.busy && s.manager_up && !offline;
            let why = if offline {
                "The console is offline (--offline): it opens no game window"
            } else if st.play.is_none() {
                "This record cannot be played: its run has no saved replay with the game's settings"
            } else if !s.manager_up {
                "The game manager is not running"
            } else {
                "Opens a game window of its own and plays this game there"
            };
            let label = if s.busy { "  Starting...  " } else if st.practice { "  ▶  Play this practice game  " } else { "  ▶  Play in a game window  " };
            let b = egui::Button::new(RichText::new(label).strong().color(Color32::WHITE)).fill(ACCENT);
            // ("▶ Play" on the other game of an original and its practice games: opened, then played here.)
            let asked = self.play_when_read.is_some() && self.play_when_read == self.chosen;
            if asked {
                self.play_when_read = None;
            }
            if ui.add_enabled(can, b).on_hover_text(why).on_disabled_hover_text(why).clicked() || (asked && can) {
                if let Some(p) = st.play.clone() {
                    data::play(shared.clone(), p, self.speed, wake(ctx), |pid| {
                        if let Some((_, h)) = win::game_windows().into_iter().find(|&(p, _)| p == pid) {
                            win::to_front(h);
                        }
                    });
                }
            }
            if ui.add_enabled(s.replay_pid.is_some() && !s.busy && !offline, egui::Button::new("■ Stop")).on_hover_text("Closes the replay's window").clicked() {
                data::stop(shared.clone(), wake(ctx));
            }
            ui.label(RichText::new("speed").color(DIM));
            for v in [50, 90, 300, 1000] {
                if ui.selectable_label(self.speed == v, v.to_string()).clicked() {
                    self.speed = v;
                }
            }
            ui.add(egui::DragValue::new(&mut self.speed).range(20..=100_000).speed(5.0));
            ui.separator();
            if ui.button("Copy as text").on_hover_text("The whole game in words, for a note or another agent").clicked() {
                ctx.copy_text(st.to_text());
            }
            if let (Some(run), Some(g)) = (&st.run, st.game) {
                if ui.button("Why is each step here?").on_hover_text("Why each step of this plan is there: the games it came through, and what each step is worth today").clicked() {
                    self.open_why = Some((run.clone(), g));
                }
            }
        });
        if !st.scale.long.is_empty() {
            ui.label(RichText::new(format!("{}: {}", st.scale.label, st.scale.long)).color(DIM).small());
        }
        if let Some(p) = &st.play {
            ui.label(RichText::new(format!("Plays {}.", p.from)).color(DIM).small());
        }
        if !s.replay_note.is_empty() {
            ui.label(RichText::new(&s.replay_note).color(DIM).small());
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let counts = [
                (Pane::Timeline, format!("Timeline {}", st.events.len())),
                (Pane::Town, format!("Town {}", st.checks.len())),
                (Pane::Goods, if st.ledger.is_empty() { "Goods".to_string() } else { format!("Goods {}", st.ledger.len()) }),
                (Pane::Buildings, if st.works.is_empty() { "Buildings".to_string() } else { format!("Buildings {}", st.works.len()) }),
                (Pane::Plan, "Plan".to_string()),
            ];
            for (p, text) in counts {
                if ui.selectable_label(self.pane == p, RichText::new(text).size(15.0)).clicked() {
                    self.pane = p;
                }
            }
        });
        ui.separator();
        match self.pane {
            Pane::Timeline => self.timeline(ui, st),
            Pane::Town => town(ui, st),
            Pane::Goods => goods(ui, st),
            Pane::Buildings => self.buildings(ui, st),
            Pane::Plan => plan(ui, st),
        }
    }

    fn timeline(&mut self, ui: &mut egui::Ui, st: &Story) {
        ui.horizontal_wrapped(|ui| {
            for (g, acts) in ACT_GROUPS {
                let n = st.events.iter().filter(|e| acts.contains(&e.act)).count();
                if n == 0 {
                    continue;
                }
                let on = self.acts.contains(g);
                if ui.selectable_label(on, RichText::new(format!("{g} {n}")).color(if on { Color32::WHITE } else { act_colour(acts[0]) })).clicked() {
                    if on {
                        self.acts.remove(g);
                    } else {
                        self.acts.insert(g);
                    }
                }
            }
            ui.separator();
            ui.checkbox(&mut self.problems, "Only problems").on_hover_text("Steps the game refused, that never ran, or that may not have worked");
            ui.add(egui::TextEdit::singleline(&mut self.tl_query).hint_text("find: hovel, 230,212...").desired_width(160.0));
        });
        let q = self.tl_query.to_lowercase();
        let rows: Vec<&story::Event> = st
            .events
            .iter()
            .filter(|e| self.acts.contains(act_group(e.act)))
            .filter(|e| !self.problems || e.status != Status::Ran)
            .filter(|e| q.is_empty() || e.text.to_lowercase().contains(&q) || e.cmd.contains(&q))
            .collect();
        if !st.rules.is_empty() {
            egui::CollapsingHeader::new(RichText::new(format!("Rules ({}): repeating steps, fired whenever their condition holds", st.rules.len())).color(DIM)).show(ui, |ui| {
                for r in &st.rules {
                    ui.label(RichText::new(r).color(act_colour(Act::Rule)));
                }
                ui.label(RichText::new("The log does not record when the rules fired.").color(DIM).small());
            });
        }
        let row = 22.0;
        let lanes = st.events.iter().any(|e| e.lane.is_some());
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row, rows.len(), |ui, range| {
            for e in &rows[range] {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row), Sense::hover());
                let p = ui.painter_at(rect);
                if resp.hovered() {
                    p.rect_filled(rect, 3.0, Color32::from_white_alpha(8));
                }
                let y = rect.center().y;
                let mut x = rect.left();
                let tick = e.tick.map(commas).unwrap_or_else(|| "—".into());
                p.text(egui::pos2(x + 62.0, y), Align2::RIGHT_CENTER, tick, FontId::monospace(13.0), FG);
                x += 68.0;
                if let Some(t) = e.tick {
                    p.text(egui::pos2(x, y), Align2::LEFT_CENTER, format!("m{}", t / names::MONTH + 1), FontId::proportional(11.0), DIM);
                }
                x += 34.0;
                if lanes {
                    let (text, c) = match e.lane {
                        Some(l) => (format!("L{l}"), lane_colour(l)),
                        None => ("at".to_string(), DIM),
                    };
                    let r = egui::Rect::from_center_size(egui::pos2(x + 14.0, y), egui::vec2(26.0, 16.0));
                    p.rect_stroke(r, 3.0, Stroke::new(1.0_f32, c.gamma_multiply(0.7)));
                    p.text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(11.0), c);
                    x += 36.0;
                }
                let (mark, mc) = match &e.status {
                    Status::Ran => ("✔", TRAIN.gamma_multiply(0.8)),
                    Status::Failed(_) => ("✖", BAD),
                    Status::NotReached { first: true } => ("■", RESEARCH),
                    Status::NotReached { first: false } => ("·", DIM),
                    Status::Unknown => ("?", DIM),
                };
                p.text(egui::pos2(x + 6.0, y), Align2::CENTER_CENTER, mark, FontId::proportional(13.0), mc);
                x += 20.0;
                let dimmed = matches!(e.status, Status::NotReached { .. });
                let colour = if dimmed { DIM } else { act_colour(e.act) };
                let meant = if matches!(e.act, Act::Tax | Act::Rations) { names::meaning(&e.cmd, st.taxes.as_deref()) } else { None };
                let r = match &meant {
                    // A tax or rations step: the level's name, its popularity in a fixed place, and the rest.
                    Some((title, pop, more, _)) => {
                        p.text(egui::pos2(x, y), Align2::LEFT_CENTER, title, FontId::proportional(14.0), colour);
                        let at = x + 190.0;
                        let sign = match pop.cmp(&0) {
                            std::cmp::Ordering::Greater => format!("+{pop}"),
                            std::cmp::Ordering::Less => format!("−{}", -pop),
                            std::cmp::Ordering::Equal => "0".to_string(),
                        };
                        let pc = if *pop > 0 { TRAIN } else if *pop < 0 { BAD } else { DIM };
                        p.text(egui::pos2(at + 30.0, y), Align2::RIGHT_CENTER, sign, FontId::monospace(13.0), pc);
                        p.text(egui::pos2(at + 38.0, y), Align2::LEFT_CENTER, format!("popularity · {more}"), FontId::proportional(12.5), DIM)
                    }
                    None => p.text(egui::pos2(x, y), Align2::LEFT_CENTER, &e.text, FontId::proportional(14.0), colour),
                };
                let after = match (&e.status, e.from, e.tick) {
                    (Status::Failed(Some(why)), _, _) => Some((why.clone(), BAD)),
                    (Status::Failed(None), _, _) => Some(("refused by the game".to_string(), BAD)),
                    (Status::NotReached { first: true }, _, _) => Some(("never ran: its lane stopped here".to_string(), RESEARCH)),
                    (Status::NotReached { first: false }, _, _) => Some(("never ran".to_string(), DIM)),
                    (Status::Unknown, _, _) if e.lane.is_none() => Some(("ran? the log does not say".to_string(), DIM)),
                    (Status::Ran, Some(f), Some(t)) if e.act == Act::Wait => Some((format!("came true after {} ticks", commas(t - f)), DIM)),
                    (Status::Ran, _, Some(t)) if e.act == Act::Tax => story::taxed_line(&st.taxed, t, st.end_tick).map(|s| (s, RESEARCH)),
                    _ => None,
                };
                if let Some((t, c)) = after {
                    p.text(egui::pos2(r.right() + 14.0, y), Align2::LEFT_CENTER, t, FontId::proportional(12.0), c);
                }
                let from = meant.as_ref().map(|m| format!("\n{}: popularity {:+} a month from {}", m.0, m.1, m.3)).unwrap_or_default();
                resp.on_hover_text(format!("{}\n{}{from}", e.cmd, story::event_line(e).trim()));
            }
        });
    }

    fn buildings(&mut self, ui: &mut egui::Ui, st: &Story) {
        if st.works.is_empty() {
            ui.label(RichText::new("What each building's workers did is not in this record (it is logged for games from run econ3 on).").color(DIM));
            ui.add_space(6.0);
            let built = st.built();
            if !built.is_empty() {
                ui.label(RichText::new("Buildings the plan placed (steps that ran)").strong());
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new("built").striped(true).num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
                        for (name, n) in built {
                            ui.label(name);
                            ui.label(RichText::new(n.to_string()).strong());
                            ui.end_row();
                        }
                    });
                });
            }
            return;
        }
        let heads = ["Building", "At", "Good", "Delivered", "Trips", "First delivery", "Last", "Walking", "Waiting", "Input taken"];
        let mut rows: Vec<&story::Works> = st.works.iter().collect();
        let (c, desc) = self.works_sort;
        let key = |w: &story::Works| -> f64 {
            match c {
                3 => w.delivered as f64,
                4 => w.trips as f64,
                5 => if w.first > 0 { w.first as f64 } else { f64::MAX },
                6 => w.last as f64,
                7 => w.walking_share().unwrap_or(-1.0),
                8 => w.waiting_share().unwrap_or(-1.0),
                9 => w.taken as f64,
                _ => 0.0,
            }
        };
        rows.sort_by(|a, b| {
            let o = match c {
                0 => names::kind(a.kind).cmp(&names::kind(b.kind)),
                1 => (a.x, a.y).cmp(&(b.x, b.y)),
                2 => a.good.cmp(&b.good),
                _ => key(a).total_cmp(&key(b)),
            };
            if desc {
                o.reverse()
            } else {
                o
            }
        });
        ui.label(RichText::new("What each building's workers did over the game: walking and waiting are the share of samples that found them so.").color(DIM).small());
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("works").striped(true).num_columns(heads.len()).spacing([18.0, 4.0]).show(ui, |ui| {
                for (k, h) in heads.iter().enumerate() {
                    let mark = if self.works_sort.0 == k { if self.works_sort.1 { " ⏷" } else { " ⏶" } } else { "" };
                    if ui.selectable_label(self.works_sort.0 == k, RichText::new(format!("{h}{mark}")).strong().small()).clicked() {
                        self.works_sort = if self.works_sort.0 == k { (k, !self.works_sort.1) } else { (k, k >= 3 && k != 5) };
                    }
                }
                ui.end_row();
                let pct = |v: Option<f64>| v.map(|v| format!("{:.0}%", v * 100.0)).unwrap_or_else(|| "-".into());
                for w in rows {
                    ui.label(names::kind(w.kind));
                    ui.label(RichText::new(format!("{},{}", w.x, w.y)).color(DIM));
                    ui.label(names::good(&w.good));
                    ui.label(RichText::new(commas(w.delivered)).strong());
                    ui.label(commas(w.trips));
                    ui.label(if w.first > 0 { story::when(w.first) } else { "never".into() });
                    ui.label(RichText::new(if w.last > 0 { commas(w.last) } else { "-".into() }).color(DIM));
                    ui.label(pct(w.walking_share()));
                    ui.label(pct(w.waiting_share()));
                    ui.label(if w.taken > 0 { format!("{} {}", commas(w.taken), names::good(&w.input)) } else { "-".into() });
                    ui.end_row();
                }
            });
        });
    }
}

fn wake(ctx: &egui::Context) -> impl Fn() + Send + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

fn key_name(k: &Key) -> String {
    match k {
        Key::File(p) => p.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default(),
        Key::Game(r, g) => format!("{r}-g{g:05}"),
    }
}

fn short(title: &str) -> String {
    // "econ2 game 1764: most people at the end 40 (2,607 gold, 40 people)" -> "most people at the end 40".
    let t = title.split(" (").next().unwrap_or(title);
    let t = t.split_once(": ").filter(|(a, _)| a.contains(" game ")).map(|(_, b)| b).unwrap_or(t);
    t.strip_prefix("Bot ").unwrap_or(t).to_string()
}

fn lane_colour(l: usize) -> Color32 {
    const C: [Color32; 8] = [
        Color32::from_rgb(0x7e, 0xe0, 0x8a),
        Color32::from_rgb(0x6a, 0xa8, 0xff),
        Color32::from_rgb(0xff, 0xc8, 0x61),
        Color32::from_rgb(0xff, 0x7e, 0xb6),
        Color32::from_rgb(0xb7, 0x9c, 0xff),
        Color32::from_rgb(0x5f, 0xd4, 0xd0),
        Color32::from_rgb(0xf2, 0x9e, 0x6b),
        Color32::from_rgb(0xc8, 0xd0, 0xd8),
    ];
    C[l % C.len()]
}

fn town(ui: &mut egui::Ui, st: &Story) {
    use egui_plot::{HLine, Legend, Line, LineStyle, Plot, PlotPoints};
    if st.checks.is_empty() {
        ui.label(RichText::new("No checkpoints in this record.").color(DIM));
        return;
    }
    let gold = Color32::from_rgb(0xf2, 0xc1, 0x4e);
    let blue = Color32::from_rgb(0x6a, 0xa8, 0xff);
    let h = 170.0;
    ui.columns(2, |cols| {
        let pts = |k: usize| -> Vec<[f64; 2]> { st.curve.iter().map(|p| [p[0] as f64, p[k] as f64]).collect() };
        // (Your game's gold and people, as the run's parts give them.)
        let yours = [("gold", gold, st.scale.you_of("gold")), ("people", blue, st.scale.you_of("people"))];
        for (k, (ui, (name, colour, human))) in cols.iter_mut().zip(yours).enumerate() {
            ui.label(RichText::new(format!("{} through the game", if k == 0 { "Gold" } else { "People" })).strong());
            Plot::new(("town", k))
                .height(h)
                .allow_scroll(false)
                .show_background(false)
                .include_y(0.0)
                .include_x(0.0)
                .include_x(story::END as f64)
                .x_axis_label("tick")
                .legend(Legend::default().position(egui_plot::Corner::LeftTop).text_style(egui::TextStyle::Small))
                .show(ui, |pu| {
                    pu.line(Line::new(PlotPoints::from(pts(k + 1))).name(name).color(colour).width(2.0_f32));
                    pu.hline(HLine::new(human).name(format!("your game: {}", commas(human as i64))).color(RESEARCH.gamma_multiply(0.7)).style(LineStyle::dashed_loose()));
                });
        }
    });
    ui.add_space(6.0);
    let pop = st.checks.iter().any(|c| !c.popularity.is_empty());
    let speed = st.checks.iter().any(|c| c.work_speed.is_some());
    let housing = st.checks.iter().any(|c| c.housing.is_some());
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("checks").striped(true).spacing([18.0, 4.0]).show(ui, |ui| {
            let mut head = vec!["Tick", "Month", "Gold", "People"];
            if housing {
                head.push("Housing");
            }
            if speed {
                head.push("Work speed");
            }
            if pop {
                head.push("Popularity");
            }
            head.push("Stores");
            for h in &head {
                ui.label(RichText::new(*h).strong().small());
            }
            ui.end_row();
            let opt = |v: Option<i64>| v.map(commas).unwrap_or_else(|| "-".into());
            let mut last: Option<&story::Check> = None;
            for c in &st.checks {
                ui.label(RichText::new(commas(c.tick)).monospace());
                ui.label(RichText::new((c.tick / names::MONTH + 1).to_string()).color(DIM));
                let up = |now: Option<i64>, was: Option<i64>| match (now, was) {
                    (Some(a), Some(b)) if a > b => TRAIN,
                    (Some(a), Some(b)) if a < b => BAD,
                    _ => FG,
                };
                ui.label(RichText::new(opt(c.gold)).color(up(c.gold, last.and_then(|l| l.gold))));
                ui.label(RichText::new(opt(c.people)).color(up(c.people, last.and_then(|l| l.people))));
                if housing {
                    let full = c.housing.is_some() && c.people >= c.housing;
                    ui.label(RichText::new(opt(c.housing)).color(if full { RESEARCH } else { FG })).on_hover_text(if full { "Every place taken: nobody more can come" } else { "" });
                }
                if speed {
                    ui.label(opt(c.work_speed));
                }
                if pop {
                    ui.label(c.popularity.iter().filter(|(_, v)| *v != 0).map(|(k, v)| format!("{k} {v:+}")).collect::<Vec<_>>().join(", "));
                }
                let stores = c.stock.iter().map(|(g, n)| format!("{} {}", names::good(g), commas(*n))).collect::<Vec<_>>().join(", ");
                ui.label(RichText::new(if stores.is_empty() { "-".into() } else { stores }).color(DIM));
                ui.end_row();
                last = Some(c);
            }
        });
        if !pop {
            ui.label(RichText::new("Popularity at checkpoints is not in this record (the trainer's log keeps gold, people and housing; a benchmark record keeps popularity at the scoring ticks).").color(DIM).small());
        }
    });
}

fn goods(ui: &mut egui::Ui, st: &Story) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if st.ledger.is_empty() {
            ui.label(RichText::new("No goods ledger in this record (it is logged for games from run econ3 on). In store at the end:").color(DIM));
        } else {
            ui.label(RichText::new("Each good over the game, by cause (the agent's account): built = spent on buildings.").color(DIM).small());
            egui::Grid::new("ledger").striped(true).spacing([20.0, 4.0]).show(ui, |ui| {
                ui.label(RichText::new("Good").strong().small());
                for c in story::LEDGER_COLS {
                    ui.label(RichText::new(c).strong().small());
                }
                ui.label(RichText::new("in store at the end").strong().small());
                ui.end_row();
                for l in &st.ledger {
                    ui.label(names::good(&l.good));
                    for (k, n) in l.v.iter().enumerate() {
                        let c = match k {
                            1 | 2 => TRAIN,
                            3 => Color32::from_rgb(0xf2, 0xc1, 0x4e),
                            4 | 5 => FG,
                            _ => DIM,
                        };
                        ui.label(RichText::new(if *n == 0 { "·".into() } else { commas(*n) }).color(if *n == 0 { DIM } else { c }));
                    }
                    let end = st.stock.iter().find(|s| s.0 == l.good).map(|s| commas(s.1)).unwrap_or_else(|| "·".into());
                    ui.label(RichText::new(end).strong());
                    ui.end_row();
                }
            });
            ui.add_space(10.0);
            ui.label(RichText::new("In store at the end:").color(DIM));
        }
        ui.label(format!("{} gold", commas(st.gold)));
        for (g, n) in &st.stock {
            ui.label(format!("{} {}", commas(*n), names::good(g)));
        }
    });
}

fn plan(ui: &mut egui::Ui, st: &Story) {
    egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
        if !st.facts.is_empty() {
            egui::Grid::new("facts").spacing([18.0, 3.0]).show(ui, |ui| {
                for (k, v) in &st.facts {
                    ui.label(RichText::new(k).color(DIM));
                    ui.label(v);
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
        }
        for n in &st.notes {
            ui.label(RichText::new(n).color(DIM).small());
        }
        ui.add_space(8.0);
        ui.label(RichText::new("The plan as written").strong());
        let text = st.plan.join("\n");
        ui.add(egui::TextEdit::multiline(&mut text.as_str()).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).interactive(true).frame(false));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::charts::{mixed_note, score_axis, you_lines};
    use crate::score::tests::{block, future};
    use crate::train::Charts;
    use serde_json::json;
    use std::collections::HashMap;

    /// A run's folder: settings.json (None: an old run with none) and its games.jsonl lines.
    fn fixture(root: &std::path::Path, name: &str, settings: Option<serde_json::Value>, lines: &[serde_json::Value]) -> (runs::Run, Arc<Scale>) {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(s) = &settings {
            std::fs::write(dir.join(RunFile::Settings.name()), s.to_string()).unwrap();
        }
        std::fs::write(dir.join(RunFile::Games.name()), lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        if lines.iter().any(|l| l["what"].is_string()) {
            std::fs::write(dir.join(RunFile::Rounds.name()), "").unwrap();
        }
        let scale = Arc::new(crate::score::of_dir(&dir));
        let mut ix = runs::Index::open(dir.join(RunFile::Games.name()), root.join("index").join(format!("{name}.tsv")), scale.clone());
        ix.update(|_| {}).unwrap();
        // Read back from its cache, as the console's next start would.
        let again = runs::Index::open(dir.join(RunFile::Games.name()), root.join("index").join(format!("{name}.tsv")), scale.clone());
        assert_eq!(again.rows, ix.rows, "{name}: the cache gives the same rows");
        let run = runs::Run {
            name: name.into(),
            dir,
            games: Arc::new(ix.rows),
            bytes: 0,
            indexed: 0,
            modified: None,
            milestones: Arc::new(HashMap::new()),
            best: None,
            error: None,
            reading: false,
        };
        (run, scale)
    }

    fn rows(b: &Browser, run: &str) -> Vec<(i64, Option<f32>, i64, i64, Vec<String>, String)> {
        b.list.iter().filter(|it| it.run == run).map(|it| (it.game.unwrap(), it.score, it.gold, it.people, it.extra.iter().map(|t| t.to_string()).collect(), it.opening.to_string())).collect()
    }

    #[test]
    fn every_kind_of_run_lists_its_own_scores() {
        let root = std::env::temp_dir().join(format!("shc-console-test-kinds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let runs = [
            // An old plan search: [gold, people], no settings: scored by your game's rule.
            fixture(&root, "old2", None, &[json!({"id": 0, "score": [13017, 304]}), json!({"id": 1, "score": [5000, 120]})]),
            // A plan search with its own scores and search settings (no goal).
            fixture(&root, "gp3", Some(json!({"near_all": 40})), &[json!({"id": 0, "score": [30.02, 5866, 60]}), json!({"id": 1, "score": [44.5, 9000, 100]})]),
            fixture(&root, "ppl", Some(json!({"goal": "people", "army": false})), &[
                json!({"id": 0, "score": [32.24, 59, 98], "what": "round 0 · 2 moves", "genome": {"timed": [[10, ["build", 54, 1, 1]], [20, ["build", 51, 1, 1]]]}}),
                json!({"id": 1, "score": [50.0, 3000, 152], "what": "round 0 · 1 moves", "genome": {"timed": [[10, ["build", 56, 1, 1]]]}}),
                // A practice game: the best score of all, but not his own play.
                json!({"id": 2, "round": 0, "score": [80.0, 10, 243], "what": "round 0 · 1 moves", "ops": ["branch"], "parent": null, "genome": {"timed": [[10, ["build", 56, 1, 1]]]},
                       "branch": {"of": 1, "k": 4, "tick": 400, "a": 7, "action": "build 56 #2", "drawn": "nothing", "reseed": 99, "forced": true, "not_possible": false}}),
            ]),
            fixture(&root, "arm", Some(json!({"army": true, "score": block("army")})), &[
                json!({"id": 0, "score": [16.0, 1280, 26], "army": {"archers": 16, "post": 1, "short": "gold"}}),
                json!({"id": 1, "score": [0.0, 24, 4], "army": {"archers": 0, "post": 0, "short": "post"}}),
            ]),
            fixture(&root, "wlth", Some(json!({"goal": "wealth", "score": block("wealth")})), &[
                json!({"id": 0, "score": [61.5, 2000, 150], "wealth": {"goods": 1200, "gold": 2000}}),
                json!({"id": 1, "score": [70.25, 1500, 180], "wealth": {"goods": 4100, "gold": 1500}}),
            ]),
            // A kind no console knows: its label and its lines' own scores still show.
            fixture(&root, "fut", Some(json!({"score": future()})), &[json!({"id": 0, "score": [12.5, 10, 20], "castle": {"walls": 7}}), json!({"id": 1, "score": [99.9, 10, 30], "castle": {"walls": 9}})]),
        ];
        let cat = Arc::new(Catalog {
            runs: runs.iter().map(|r| r.0.clone()).collect(),
            scales: runs.iter().map(|r| (r.0.name.clone(), r.1.clone())).collect(),
            gen: 1,
            ..Default::default()
        });
        let mut b = Browser::new();
        let mut listed = Shown::unsaved();
        let mut one = |name: &str| {
            b.source = Source::Run(name.into());
            b.built = None;
            b.rebuild(&cat, &listed);
            rows(&b, name)
        };
        // Each run alone, best first, with the line's own score (never worked out again) and the run's parts.
        let s = one("old2");
        assert_eq!(s.iter().map(|r| r.0).collect::<Vec<_>>(), vec![0, 1]);
        assert!((s[0].1.unwrap() - 100.0).abs() < 0.01 && (s[1].1.unwrap() - 39.19).abs() < 0.01, "{s:?}");
        assert_eq!(one("gp3").iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), vec![(1, Some(44.5)), (0, Some(30.02))]);
        assert_eq!(one("ppl").iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), vec![(1, Some(50.0)), (0, Some(32.24))]);
        assert_eq!(one("ppl").into_iter().map(|r| r.5).collect::<Vec<_>>(), vec!["Quarry".to_string(), "Hovel + Woodcutter's Hut".to_string()]);
        assert_eq!(crate::openings::from_rows(&cat.run("ppl").unwrap().games)[0].distinct(), 2);
        let a = one("arm");
        assert_eq!(a.iter().map(|r| (r.0, r.1, r.4.clone())).collect::<Vec<_>>(), vec![(0, Some(16.0), vec!["1".into(), "gold".into()]), (1, Some(0.0), vec!["0".into(), "post".into()])]);
        let w = one("wlth");
        assert_eq!(w.iter().map(|r| (r.0, r.1, r.2, r.3, r.4.clone())).collect::<Vec<_>>(), vec![(1, Some(70.25), 1500, 180, vec!["4,100".into()]), (0, Some(61.5), 2000, 150, vec!["1,200".into()])]);
        assert_eq!(one("fut").iter().map(|r| (r.0, r.1, r.4.clone())).collect::<Vec<_>>(), vec![(1, Some(99.9), vec!["9".into()]), (0, Some(12.5), vec!["7".into()])]);
        // Their labels and your game on each scale.
        let label = |n: &str| (cat.scale(n).label.clone(), cat.scale(n).you);
        assert_eq!(label("old2"), ("score (you = 100)".into(), Some(100.0)));
        assert_eq!(label("gp3"), label("old2"));
        assert_eq!(label("ppl"), ("score (your 304 people = 100)".into(), Some(100.0)));
        assert_eq!(label("arm"), ("horse archers".into(), None));
        assert_eq!(label("wlth"), ("wealth score (you = 106.23)".into(), Some(106.23)));
        assert_eq!(label("fut"), ("castle points".into(), Some(250.0)));
        assert_eq!(cat.scale("wlth").parts.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), vec!["people", "gold", "goods value"]);

        // Practice games: kept by the index (through its cache), never in the list unless asked
        // for, never in the charts' figures or the openings.
        let ppl = cat.run("ppl").unwrap();
        assert_eq!(ppl.games.iter().map(|g| (g.id, g.practice, g.parent)).collect::<Vec<_>>(), vec![(0, false, -1), (1, false, -1), (2, true, 1)]);
        assert_eq!(crate::openings::from_rows(&ppl.games)[0].n(), 2);
        let ch = crate::train::charts_for("ppl", None, &ppl.games);
        assert_eq!((ch.games, ch.best.0), (2, 50.0));
        b.games = Games::Both;
        b.source = Source::Run("ppl".into());
        b.built = None;
        b.rebuild(&cat, &listed);
        assert_eq!(rows(&b, "ppl").iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), vec![(2, Some(80.0)), (1, Some(50.0)), (0, Some(32.24))]);
        assert!(b.list.iter().find(|it| it.game == Some(2)).unwrap().title.starts_with("practice, from game 1"));
        b.games = Games::Own;
        // Practice games alone, and by round.
        b.games = Games::Practice;
        b.built = None;
        b.rebuild(&cat, &listed);
        assert!(!b.list.is_empty() && b.list.iter().all(|it| it.practice));
        // (The fixture's practice game ends above its original: listed under "beat its original", with the difference.)
        let d = b.list[0].vs;
        b.games = Games::Better;
        b.built = None;
        b.rebuild(&cat, &listed);
        assert_eq!(b.list.len(), if d.is_some_and(|d| d > 0.0) { 1 } else { 0 });
        assert!(d.is_some());
        b.games = Games::Own;
        assert_eq!(round_of("round 295 · 442 moves: 163 Woodcutter's Hut"), Some(295));
        assert_eq!(round_of("round 7"), Some(7));
        assert_eq!(round_of("policy"), None);
        assert!(Games::Both.takes(true) && Games::Both.takes(false) && !Games::Own.takes(true) && !Games::Practice.takes(false));
        // All of them: never ranked as one. Each scale's rows together (the scale with the most
        // rows first), best first within it.
        b.source = Source::All;
        b.built = None;
        b.rebuild(&cat, &listed);
        assert_eq!(b.scales.len(), 5, "{:?}", b.scales.iter().map(|s| &s.0.kind).collect::<Vec<_>>());
        assert_eq!((b.scales[0].0.kind.as_str(), b.scales[0].1), ("gold_people", 4));
        let order: Vec<(String, i64)> = b.list.iter().map(|it| (it.run.clone(), it.game.unwrap())).collect();
        assert_eq!(order[..4].iter().map(|o| o.0.as_str()).collect::<Vec<_>>(), vec!["old2", "gp3", "old2", "gp3"]);
        for w in b.list.windows(2).filter(|w| w[0].scale.same(&w[1].scale)) {
            assert!(w[0].score >= w[1].score);
        }
        let kinds: Vec<&str> = b.list.iter().map(|it| it.scale.kind.as_str()).collect();
        let mut seen: Vec<&str> = kinds.clone();
        seen.dedup();
        assert_eq!(seen.len(), 5, "each scale's rows together: {kinds:?}");

        // Hidden runs ("Runs ⏷"): not in "All", and a hidden run's own list falls back to "All".
        // Their files are untouched; shown again, they are back.
        listed.set("gp3", false);
        listed.set("arm", false);
        b.rebuild(&cat, &listed);
        assert!(b.list.iter().all(|it| it.run != "gp3" && it.run != "arm"));
        assert_eq!(b.list.len(), 2 + 2 + 2 + 2);
        b.source = Source::Run("gp3".into());
        b.rebuild(&cat, &listed);
        assert!(b.source == Source::All && b.list.iter().all(|it| it.run != "gp3"));
        listed.set("gp3", true);
        b.rebuild(&cat, &listed);
        assert_eq!(b.list.iter().filter(|it| it.run == "gp3").count(), 2);
        listed.set("arm", true);

        // The charts: one scale named on its axis; several said so; your game where a scale has it.
        let charts = |names: &[&str]| -> Vec<Arc<Charts>> { names.iter().map(|n| Arc::new(Charts { name: n.to_string(), scale: cat.scale(n), ..Default::default() })).collect() };
        assert_eq!(score_axis(&charts(&["gp3", "old2"]), "score"), "score (you = 100)");
        assert_eq!(you_lines(&charts(&["gp3", "old2"])), vec![(100.0, "you = 100.00".to_string())]);
        assert_eq!(mixed_note(&charts(&["gp3", "old2"])), None);
        assert!(you_lines(&charts(&["arm"])).is_empty(), "no line on a scale without your game");
        assert!(mixed_note(&charts(&["arm"])).unwrap().contains("no game of yours"));
        let mixed = charts(&["gp3", "arm", "ppl", "fut"]);
        assert!(score_axis(&mixed, "score").contains("each run's own scale"));
        let lines = you_lines(&mixed);
        assert_eq!(lines.iter().map(|l| l.0).collect::<Vec<_>>(), vec![100.0, 250.0]);
        assert!(lines[0].1.contains("gp3") && lines[0].1.contains("ppl"), "{lines:?}");
        let note = mixed_note(&mixed).unwrap();
        assert!(note.contains("arm counts horse archers (no 'you')") && note.contains("fut counts castle points"), "{note}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
