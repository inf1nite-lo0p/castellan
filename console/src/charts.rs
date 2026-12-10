//! The Training tab: how the search is going, for one run or several side by side, against your
//! game. Each run's score is on its own scale (its settings.json block, score.rs): the score charts
//! name it, draw your game where the scale has it, and say so when the runs shown count differently.
//!
//! Every chart shows all of its data until you zoom (Ctrl+wheel, or a box dragged with the right
//! button); the charts over games share their x axis and cursor, so zooming one zooms them all,
//! and a read-out above them gives each shown run's game under the cursor in figures. Double-click
//! a chart or press "Whole runs" (in "View ⏷") to see everything again. A chart's title makes it
//! the only one; its "?" says what it shows, and a legend too long for one line ends in "+N more".
//!
//! One row on top: a chip per listed run (click: draw it or not), "Runs ⏷" (which runs are listed
//! at all, shown.rs), "Charts ⏷" (the charts by heading, with one-click sets) and "View ⏷" (your
//! game's lines, the range, whole runs, reset layout). A chart with no data for the runs chosen is
//! greyed in "Charts ⏷" and not drawn.
//!
//! The charts sit on a grid of tiles: drag a chart by its title onto another to put it in that
//! place; ↔ makes it 1, 2 or 3 columns wide, ↕ one or two rows tall, ❌ takes it off. The
//! arrangement is kept in %LOCALAPPDATA%\shc-console\training-layout.json (a file that does not
//! read gives the default layout); "Reset layout" brings the default back.
//! Some charts are drawn from the run's insights.json, written by tools/insights.py (in WSL).

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText};
use egui_plot::{Bar, BarChart, GridMark, HLine, Line, LineStyle, MarkerShape, Plot, PlotPoint, PlotPoints, Points, Polygon, VLine};

use crate::data::commas;
use crate::train::{insight_ticks, log_x, Board, Charts, Deep, Insights, Rec, Round, HUMAN_GOLD, HUMAN_PEOPLE};
use crate::{ACCENT, BAD, DIM, FG, RESEARCH, TRAIN};

const PALETTE: [Color32; 12] = [
    Color32::from_rgb(0x7e, 0xe0, 0x8a),
    Color32::from_rgb(0x6a, 0xa8, 0xff),
    Color32::from_rgb(0xff, 0x7e, 0xb6),
    Color32::from_rgb(0xf2, 0xc1, 0x4e),
    Color32::from_rgb(0xb7, 0x9c, 0xff),
    Color32::from_rgb(0xf2, 0x7e, 0x55),
    Color32::from_rgb(0x4f, 0xd8, 0xe8),
    Color32::from_rgb(0xd0, 0xe0, 0x5a),
    Color32::from_rgb(0xe8, 0x6a, 0xe0),
    Color32::from_rgb(0x9a, 0xa8, 0xc0),
    Color32::from_rgb(0x3f, 0xb0, 0x8f),
    Color32::from_rgb(0xc9, 0x9a, 0x6b),
];
const GOLD: Color32 = Color32::from_rgb(0xf2, 0xc1, 0x4e);
const BLUE: Color32 = Color32::from_rgb(0x6a, 0xa8, 0xff);

/// The charts there are: (title, what it shows, over games: shares the x axis).
const CHARTS: [(&str, &str, bool); 36] = [
    ("Score", "Each game a dot; the step line is the best so far (♦ a new best), the thin line the average of the last 300.", true),
    ("Gold", "Gold at the end of each game; the average of the last 300, and the gold of the best game so far.", true),
    ("People", "People at the end of each game; the average of the last 300, and the largest town of the last 300.", true),
    ("The best town, % of yours", "Gold (solid) and people (dashed) of the best plan so far, as a share of your game.", true),
    ("A typical game, % of yours", "Average gold (solid) and people (dashed) of the last 300 games, as a share of your game.", true),
    ("Games that found something", "Share of the last 300 games the archive kept: a new kind of town, or a better one of its kind.", true),
    ("Kinds of town found", "Different kinds of town in the archive (cells). Flat: nothing new is turning up.", true),
    ("Games per minute", "How fast the run plays, over the last 300 games.", true),
    ("What works", "For each kind of change: the share of its games the archive kept (last 3,000 games).", false),
    ("What made the bests", "For each kind of change: the score it was part of gaining in new bests (and how many).", false),
    ("Score, games on a log scale", "The score chart with each doubling of games the same width: a straight line means each doubling buys the same; bending down means it buys less and less.", false),
    ("Growth inside a game: people", "People at each checkpoint of one game (x = tick): the best game so far (solid) and the average of the last 300 (dashed). Flat after the start: the plan stops growing early.", false),
    ("Growth inside a game: gold", "Gold at each checkpoint of one game (x = tick): the best game so far (solid) and the average of the last 300 (dashed). Rising while people stay flat: gold is piling up unspent.", false),
    ("When plans act", "The tick by which half (solid) and 90% (dashed) of a game's plan steps had run, average of the last 300. Low and flat: plans only have an opening, the rest of the 24,000 ticks nothing is done.", true),
    ("Unspent gold", "Gold (solid) against people (dashed) at the end, as a share of your game: the best so far (thick) and the average of the last 300 (thin). Gold far above people: the run hoards instead of growing.", true),
    ("Refused steps", "Share of a plan's steps the game refused (not enough goods, a taken spot...), average of the last 300 games.", true),
    ("Repeatability", "Archive plans played again: the share so far that came out different from the first time (● one that did).", true),
    ("Largest town so far", "The most people any game has reached (at its peak) so far; ● a new record. Long flat steps: no larger town is being found.", true),
    ("Best score against kinds of town", "The best score so far (y) against the kinds of town found by then (x). Going flat to the right: more variety, no better towns.", false),
    ("Where the new kinds are", "Of the last 300 games: share that kept a new kind of town which also set a record in people or score (solid, at the frontier), and a new kind that did not (dashed, filling in behind).", true),
    ("People against gold", "Each of the last 2,000 games at its end: people (x) and gold (y), with your game (★). Which side of the trade a run lives on.", false),
    ("Progress per 1,000 games", "Score the best gained over the last 1,000 games: flattening as a number. Zero: no new best in 1,000 games.", true),
    ("Where the gold comes from", "Gold per game by where it came from (right) and went (left): the best 5% of games (green) against the rest (blue). From tools/insights.py.", false),
    ("What caps the town", "People, housing, idle peasants at the campfire and unfilled jobs at each checkpoint: the best 5% (solid) against the rest (dashed). Free beds and idle peasants together: neither housing nor jobs is what stops growth.", false),
    ("Popularity's parts", "The popularity report's parts at each checkpoint (points): the best 5% (solid) against the rest (dashed).", false),
    ("Why steps are refused", "Share of a plan's steps the game refused, by the reason it gave, average of the last 300 games.", true),
    ("Where children first differ", "For each band of ticks: the share of children whose game first differs from their parent's there, the share of them kept, and the new bests they made.", false),
    ("What the best have more of", "Buildings standing at the end, per game: the best 5% (green) against the rest (blue), the kinds they differ most in. Counts, not advice.", false),
    ("Bursts: best score and kept share", "Best score (top) and the share of games kept (bottom, with its slow 3,000-game average dashed), on one game axis. Shaded: bursts, where the kept share is at least 1.5 times its slow average and 1 point above it for 100 games or more.", true),
    ("Learning: score per round", "A run that learns by playing: each round's average score (thick), its middle game (thin) and his best play (○: one game taking his first choice every time). Dashed: what a game that does nothing at all scores. Below that line he wastes gold, on it he sits still, above it he has found something that pays.", true),
    ("Learning: how often he does nothing", "A run that learns by playing: of all the choices he made in a round, the share where he chose to do nothing, %.", true),
    ("Learning: under the hood", "A run that learns by playing. Predictor explains (solid): how much of the games' outcomes his predictor explains (1: all, 0: none, below 0: worse than guessing the average; drawn no lower than -0.2). Share from curiosity (dashed): how much of what he learned from was the bonus for trying new things (0: none).", true),
    ("Learning: how undecided", "A run that learns by playing: how spread his choices are. High: undecided; the dashed line is every action alike (fully random). Falling: he is making up his mind.", true),
    ("Openings: share per round", "A run that learns by playing (the first shown run that has openings): each round, the share of its games in each opening (the 3 kinds he built most in the first 3,000 ticks), stacked: the most played on their own, the rest as one band.", true),
    ("Openings: how many per round", "A run that learns by playing: how many different openings his games of a round fell into. Falling: he is settling on one.", true),
    ("Openings: the table", "A run that learns by playing (the first shown run that has openings): each opening of the latest round, or of a window of rounds, with its share, games, mean and best score. ★: played rarely but scoring above the average: worth a look.", false),
];
/// Charts of a run's openings (openings.jsonl, or worked out from its log).
const OPENINGS: [usize; 3] = [33, 34, 35];
/// The openings drawn on their own in the share chart (the rest: one band).
const OPEN_BANDS: usize = 6;
/// "Rare": played in fewer than this share of the window's games.
const RARE: f64 = 0.10;
/// Charts drawn from a run's rounds.jsonl (a run that learns by playing).
const LEARN: [usize; 4] = [29, 30, 31, 32];
/// "How undecided" when every one of the 588 actions is alike: ln(588).
const ALL_ALIKE: f64 = 6.376_726_947_898_627;
/// The line of a game that does nothing at all, and of choices all alike.
const IDLE: Color32 = Color32::from_rgb(0xc8, 0xc8, 0xc8);
/// Charts drawn from a run's insights.json (tools/insights.py).
const INSIGHTS: [usize; 6] = [22, 23, 24, 25, 26, 27];
/// The first and the "Reset layout" charts, with their widths: score, people, gold, how often he
/// does nothing (a run that learns by playing) and the openings table, two columns wide. A chart
/// with no data for the runs chosen is left off, so a plan search gets the first three.
const DEFAULT: [(usize, usize); 5] = [(0, 1), (2, 1), (1, 1), (30, 1), (35, 2)];
/// The order of "Everything for these runs" (related charts side by side).
const ORDER: [usize; 36] = [0, 28, 10, 21, 1, 2, 17, 11, 12, 13, 14, 22, 23, 24, 3, 4, 15, 25, 16, 26, 27, 6, 18, 19, 20, 5, 7, 8, 9, 29, 30, 31, 32, 33, 34, 35];
/// "Charts ⏷": the charts under plain headings, in three columns (the groups of each column).
const GROUPS: [(&str, &[usize]); 7] = [
    ("Score", &[0, 10, 21, 28]),
    ("Town and people", &[2, 17, 3, 4, 20]),
    ("Gold and goods", &[1, 14, 22]),
    ("Inside a game", &[11, 12, 13, 23, 24, 27]),
    ("Learning", &[29, 30, 31, 32]),
    ("Openings", &[33, 34, 35]),
    ("Search (plan runs)", &[5, 6, 18, 19, 8, 9, 15, 25, 16, 26, 7]),
];
const GROUP_COLS: [std::ops::Range<usize>; 3] = [0..3, 3..6, 6..7];
/// The one-click sets of "Charts ⏷" besides the default and everything: (name, what, charts).
const SETS: [(&str, &str, &[usize]); 3] = [
    ("Learning", "A run that learns by playing: score per round, doing nothing, under the hood, how undecided, openings", &[29, 30, 31, 32, 33, 34]),
    ("Openings", "The openings: share per round, how many per round, the table", &[33, 34, 35]),
    ("Plan search", "A plan search: score, bursts, log scale, progress, kept share, kinds of town, when plans act, refused steps", &[0, 28, 10, 21, 5, 6, 18, 13, 15]),
];

/// A chart's place on the grid: which chart, how many columns wide (1 to 3), and tall (two rows).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub chart: usize,
    pub span: usize,
    pub tall: bool,
}

fn default_tiles() -> Vec<Tile> {
    DEFAULT.iter().map(|&(chart, span)| Tile { chart, span, tall: false }).collect()
}

/// Whether chart `k` has anything to draw for the runs chosen. One that has not is left off the
/// grid (it stays in the layout, and comes back with a run that has it) and greyed in "Charts ⏷".
/// A run whose log is not read yet has no log charts until it is.
fn has_data(k: usize, runs: &[Arc<Charts>], board: &Board) -> bool {
    let Some(first) = runs.first() else { return false };
    let deep = |f: &dyn Fn(&Deep) -> bool| runs.iter().any(|c| board.deep.get(&c.name).is_some_and(|d| f(d)));
    let ins = runs.iter().find_map(|c| board.insights.get(&c.name));
    let focus = runs.iter().find(|c| c.full).unwrap_or(first);
    match k {
        5 | 6 | 18 | 19 | 28 => runs.iter().any(|c| c.archive),
        7 => runs.iter().any(|c| c.full),
        8 => focus.archive && !focus.ops.is_empty(),
        9 => !focus.best_ops.is_empty(),
        11 => deep(&|d| !d.in_best_people.is_empty() || !d.in_avg_people.is_empty()),
        12 => deep(&|d| !d.in_best_gold.is_empty() || !d.in_avg_gold.is_empty()),
        13 => deep(&|d| !d.act_half.is_empty()),
        // (A run that learns by playing logs its moves as steps, none ever refused: a flat 0.)
        15 => deep(&|d| d.refused.iter().any(|p| p[1] > 0.0)),
        16 => deep(&|d| !d.recheck.is_empty()),
        22 => ins.is_some_and(|i| i.gold.as_ref().is_some_and(|g| !g.0.is_empty())),
        23 => ins.is_some_and(|i| i.caps.is_some()),
        24 => ins.is_some_and(|i| i.popularity.is_some()),
        25 => ins.is_some_and(|i| !i.refusals.is_empty()),
        26 => ins.is_some_and(|i| !i.first_change.is_empty()),
        27 => ins.is_some_and(|i| i.buildings.as_ref().is_some_and(|b| !b.0.is_empty())),
        29..=32 => runs.iter().any(|c| board.rounds.get(&c.name).is_some_and(|r| !r.is_empty())),
        33 | 35 => openings_run(runs, board).is_some(),
        34 => runs.iter().any(|c| board.openings.get(&c.name).is_some_and(|o| !o.1.is_empty())),
        _ => true,
    }
}

/// The legend on one line: the items that fit, then "+N more" with every item in its hover.
fn legend_row(ui: &mut egui::Ui, items: &[(String, Color32, bool)]) {
    if items.is_empty() {
        return;
    }
    let gap = 10.0;
    let font = egui::TextStyle::Small.resolve(ui.style());
    let text = |it: &(String, Color32, bool)| format!("{} {}", if it.2 { "- -" } else { "——" }, it.0);
    let wide = |s: String| ui.painter().layout_no_wrap(s, font.clone(), FG).size().x + gap;
    let width = ui.available_width();
    let more = wide("+99 more".into());
    let mut fit = 0;
    let mut used = 0.0;
    for (i, it) in items.iter().enumerate() {
        let room = if i + 1 < items.len() { width - more } else { width };
        used += wide(text(it));
        if used > room {
            break;
        }
        fit += 1;
    }
    let all = items.iter().map(text).collect::<Vec<_>>().join("\n");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        if fit == 0 {
            // Not even the first fits: it, cut short.
            let it = &items[0];
            let room = if items.len() > 1 { width - more } else { width };
            ui.allocate_ui(egui::vec2(room.max(40.0), 16.0), |ui| {
                ui.add(egui::Label::new(RichText::new(text(it)).color(it.1).small()).truncate()).on_hover_text(&all);
            });
            fit = 1;
        } else {
            for it in &items[..fit] {
                ui.label(RichText::new(text(it)).color(it.1).small());
            }
        }
        if fit < items.len() {
            ui.label(RichText::new(format!("+{} more", items.len() - fit)).color(DIM).small()).on_hover_text(&all);
        }
    });
}

/// Where each tile goes, from the top left of the grid: left to right, a new row when a tile does
/// not fit in what is left of the row. Returns the rectangles and the grid's height.
pub fn place(tiles: &[Tile], cols: usize, width: f32, row_h: f32) -> (Vec<Rect>, f32) {
    let cols = cols.max(1);
    let cw = width / cols as f32;
    let (mut c, mut y, mut rh) = (0usize, 0.0f32, 0.0f32);
    let mut out = Vec::with_capacity(tiles.len());
    for t in tiles {
        let span = t.span.clamp(1, cols);
        if c + span > cols {
            y += rh;
            c = 0;
            rh = 0.0;
        }
        let h = if t.tall { 2.0 * row_h } else { row_h };
        out.push(Rect::from_min_size(egui::pos2(c as f32 * cw, y), egui::vec2(span as f32 * cw, h)));
        c += span;
        rh = rh.max(h);
    }
    (out, y + rh)
}

/// The layout file: {"version": 1, "tiles": [[chart, span, tall], ...]}.
pub fn layout_json(tiles: &[Tile]) -> String {
    let t: Vec<serde_json::Value> = tiles.iter().map(|t| serde_json::json!([t.chart, t.span, t.tall])).collect();
    serde_json::json!({ "version": 1, "tiles": t }).to_string()
}

/// A layout file's tiles; None when it does not read (then the default layout is used).
pub fn parse_layout(text: &str) -> Option<Vec<Tile>> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    if v["version"].as_u64() != Some(1) {
        return None;
    }
    let mut out: Vec<Tile> = Vec::new();
    for t in v["tiles"].as_array()? {
        let chart = t[0].as_u64()? as usize;
        if chart >= CHARTS.len() || out.iter().any(|o| o.chart == chart) {
            continue;
        }
        out.push(Tile { chart, span: (t[1].as_u64().unwrap_or(1) as usize).clamp(1, 3), tall: t[2].as_bool().unwrap_or(false) });
    }
    (!out.is_empty()).then_some(out)
}

fn layout_path() -> std::path::PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    base.join("shc-console").join("training-layout.json")
}
/// The game axis on a log scale: x = log10(game).
fn log_games(m: GridMark, _r: &std::ops::RangeInclusive<f64>) -> String {
    commas(10f64.powf(m.value).round() as i64)
}
/// Grid lines at 1, 2 and 5 of each power of ten (every whole number when zoomed in to a decade).
fn log_grid(input: egui_plot::GridInput) -> Vec<GridMark> {
    let (lo, hi) = input.bounds;
    let mut out = Vec::new();
    let steps: &[f64] = if hi - lo < 1.2 { &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0] } else { &[1.0, 2.0, 5.0] };
    for k in (lo.floor() as i32 - 1)..=(hi.ceil() as i32) {
        for &m in steps {
            let v = (m * 10f64.powi(k)).log10();
            if v >= lo && v <= hi && v >= 0.0 {
                out.push(GridMark { value: v, step_size: if m == 1.0 { 1.0 } else { 0.5 } });
            }
        }
    }
    out
}
/// The bursts of a run, shaded from 0 up to `top` (so they never stretch the chart).
fn shade_bursts(pu: &mut egui_plot::PlotUi, c: &Charts, top: f64, col: Color32, to: Option<f64>) {
    for &(a, b) in &c.bursts {
        if to.is_some_and(|t| a > t) {
            continue;
        }
        let b = to.map_or(b, |t| b.min(t));
        pu.polygon(Polygon::new(PlotPoints::from(vec![[a, 0.0], [b, 0.0], [b, top], [a, top]])).fill_color(col.gamma_multiply(0.13)).stroke(egui::Stroke::NONE).allow_hover(false));
    }
}

/// Horizontal bars in pairs (top 5% and the rest) with their labels: (label, top, rest).
fn pair_bars(pu: &mut egui_plot::PlotUi, rows: &[(String, f64, f64)], unit: &str) {
    let n = rows.len();
    let mut bars = Vec::new();
    for (i, (label, t, r)) in rows.iter().enumerate() {
        let y = (n - 1 - i) as f64 * 3.0;
        bars.push(Bar::new(y + 0.55, *t).width(0.95).name(format!("{label}: best 5% {}{unit}", commas(t.round() as i64))).fill(TRAIN.gamma_multiply(0.8)));
        bars.push(Bar::new(y - 0.55, *r).width(0.95).name(format!("{label}: the rest {}{unit}", commas(r.round() as i64))).fill(BLUE.gamma_multiply(0.8)));
    }
    pu.bar_chart(BarChart::new(bars).horizontal().element_formatter(Box::new(|b, _| b.name.clone())));
    for (i, (label, t, r)) in rows.iter().enumerate() {
        let y = (n - 1 - i) as f64 * 3.0 + 1.6;
        let fmt = |v: f64| if v.abs() < 10.0 && v.fract() != 0.0 { format!("{v:.1}") } else { commas(v.round() as i64) };
        let anchor = if t.min(*r) < 0.0 && t.max(*r) <= 0.0 { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
        pu.text(egui_plot::Text::new(PlotPoint::new(0.0, y), RichText::new(format!(" {label}: {} / {} ", fmt(*t), fmt(*r))).size(12.0).color(Color32::WHITE)).anchor(anchor));
    }
}

/// The name of the run an insights record is of.
fn ins_name(board: &Board, i: &Insights) -> String {
    board.insights.iter().find(|(_, v)| std::ptr::eq(v.as_ref(), i)).map(|(k, _)| k.clone()).unwrap_or_default()
}

/// Ticks in a game: "2,400".
fn ticks(m: GridMark, _r: &std::ops::RangeInclusive<f64>) -> String {
    commas(m.value.round() as i64)
}

pub struct ChartsTab {
    /// "Why" asked for a run's best game: (run, game), taken by the console.
    pub open_why: Option<(String, i64)>,
    /// The runs shown; None until the first runs are known (then: the two written to last).
    shown: Option<BTreeSet<String>>,
    pub human: bool,
    /// The charts on the grid, in order, with their sizes (kept in training-layout.json).
    tiles: Vec<Tile>,
    /// The tile whose title is being dragged.
    drag: Option<usize>,
    /// One chart large.
    only: Option<usize>,
    /// Only the games of the newest shown run (the others cut to its length).
    newest_range: bool,
    /// Bumped to show every chart whole again.
    fit: u32,
    /// The game under the cursor (on any chart over games).
    hover: Option<f64>,
    /// The openings table's window: the last this many rounds (0: all).
    open_window: usize,
    /// Which of "Runs ⏷", "Charts ⏷" and "View ⏷" is open.
    menu_runs: bool,
    menu_charts: bool,
    menu_view: bool,
}

/// A run's colour: fixed by its name (a hash of it picks the colour), so a run keeps its colour
/// whatever else is listed and whichever run was written to last. Two listed runs that would get
/// the same colour: the later name takes the next free one.
fn colour(board: &Board, name: &str) -> Color32 {
    let slot = |n: &str| n.bytes().fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193)) as usize % PALETTE.len();
    let mut names: Vec<&str> = board.runs.iter().map(|c| c.name.as_str()).collect();
    names.sort_unstable();
    let mut used = [false; 12];
    for n in names {
        let mut i = slot(n);
        for _ in 0..PALETTE.len() {
            if !used[i] {
                break;
            }
            i = (i + 1) % PALETTE.len();
        }
        used[i] = true;
        if n == name {
            return PALETTE[i];
        }
    }
    PALETTE[slot(name)]
}

fn thousands(m: GridMark, _r: &std::ops::RangeInclusive<f64>) -> String {
    if m.value.fract().abs() > 1e-9 && m.value.abs() < 10.0 {
        format!("{:.1}", m.value)
    } else {
        commas(m.value.round() as i64)
    }
}

fn cut(pts: &[[f64; 2]], to: Option<f64>) -> Vec<[f64; 2]> {
    match to {
        Some(x) => pts.iter().copied().filter(|p| p[0] <= x).collect(),
        None => pts.to_vec(),
    }
}

/// "09:12" of a Unix time, on this PC's clock.
fn clock(t: f64) -> String {
    if t <= 0.0 {
        return String::new();
    }
    crate::win::local_time(std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(t))
}

/// What chart `k`'s two axes measure: (x, y, x is a game). None: a bar chart (its bars say what
/// they are themselves).
fn axes(k: usize) -> Option<(&'static str, &'static str, bool)> {
    Some(match k {
        0 | 10 => ("game", "score", true),
        1 => ("game", "gold", true),
        2 | 17 => ("game", "people", true),
        3 | 4 | 14 => ("game", "% of your game", true),
        5 => ("game", "% of games kept", true),
        6 => ("game", "kinds of town", true),
        7 => ("game", "games a minute", true),
        13 => ("game", "tick in the game", true),
        15 | 25 => ("game", "% of steps refused", true),
        16 => ("game", "% that came out different", true),
        19 => ("game", "% of the last 300 games", true),
        21 => ("game", "score gained in 1,000 games", true),
        28 => ("game", "best score", true),
        29 => ("game", "score", true),
        30 => ("game", "% of his choices", true),
        31 => ("game", "share (1 = all)", true),
        32 => ("game", "how undecided", true),
        33 => ("game", "% of the round's games", true),
        34 => ("game", "openings played", true),
        11 => ("tick in the game", "people", false),
        12 => ("tick in the game", "gold", false),
        23 => ("tick in the game", "people / places", false),
        24 => ("tick in the game", "popularity points", false),
        18 => ("kinds of town found", "best score so far", false),
        20 => ("people at the end", "gold at the end", false),
        _ => return None,
    })
}

/// The scales of the runs shown, each with its runs (in the order shown).
pub fn scales_of(runs: &[Arc<Charts>]) -> Vec<(Arc<crate::score::Scale>, Vec<String>)> {
    let mut out: Vec<(Arc<crate::score::Scale>, Vec<String>)> = Vec::new();
    for c in runs {
        match out.iter_mut().find(|s| s.0.same(&c.scale)) {
            Some(s) => s.1.push(c.name.clone()),
            None => out.push((c.scale.clone(), vec![c.name.clone()])),
        }
    }
    out
}

/// A score axis: the scale's name, or, with runs that count differently, that it is each run's own.
pub fn score_axis(runs: &[Arc<Charts>], what: &str) -> String {
    let sc = scales_of(runs);
    match sc.as_slice() {
        [(s, _)] if what == "score" => s.label.clone(),
        [(s, _)] => format!("{what} ({})", s.label),
        _ => format!("{what}: each run's own scale (see legend)"),
    }
}

/// Your game on the score charts: a line at each scale's `you` (none on a scale without one), and
/// its legend text.
pub fn you_lines(runs: &[Arc<Charts>]) -> Vec<(f64, String)> {
    let sc = scales_of(runs);
    let mut out: Vec<(f64, String)> = Vec::new();
    for (s, names) in &sc {
        let Some(y) = s.you else { continue };
        let text = if sc.len() == 1 { format!("you = {}", s.fmt(y)) } else { format!("you = {} on {}'s scale", s.fmt(y), names.join(", ")) };
        match out.iter_mut().find(|o| o.0 == y) {
            Some(o) => o.1 = format!("{}; {}", o.1, names.join(", ")),
            None => out.push((y, text)),
        }
    }
    out
}

/// With runs that count differently: a legend line saying each run's scale (and which have no
/// "you"), so no line is read against another run's.
pub fn mixed_note(runs: &[Arc<Charts>]) -> Option<String> {
    let sc = scales_of(runs);
    if sc.len() < 2 {
        return sc.first().filter(|s| s.0.you.is_none()).map(|s| format!("{}: no game of yours on this scale", s.0.label));
    }
    let each: Vec<String> = sc.iter().map(|(s, n)| format!("{} counts {}{}", n.join(", "), s.label, if s.you.is_none() { " (no 'you')" } else { "" })).collect();
    Some(format!("different scales, not comparable: {}", each.join("; ")))
}

/// A number as it is read: 4,817 or 17.09 (two decimals only where they say something).
fn figure(v: f64) -> String {
    if v.abs() >= 1000.0 || (v - v.round()).abs() < 0.005 {
        commas(v.round() as i64)
    } else {
        format!("{v:.2}")
    }
}

/// "late_timed late_timed tweak" -> "late_timed ×2, tweak".
fn changes(ops: &str) -> String {
    let mut out: Vec<(&str, usize)> = Vec::new();
    for o in ops.split(|c| c == ' ' || c == '|').filter(|o| !o.is_empty()) {
        match out.iter_mut().find(|x| x.0 == o) {
            Some(x) => x.1 += 1,
            None => out.push((o, 1)),
        }
    }
    out.iter().map(|(o, n)| if *n > 1 { format!("{o} ×{n}") } else { o.to_string() }).collect::<Vec<_>>().join(", ")
}

/// The card beside the pointer on chart `k`: where the pointer is in the chart's own words, and,
/// on a chart over games, each shown run's game there as a table (then what made that game).
fn tip(ui: &egui::Ui, k: usize, p: PlotPoint, runs: &[Arc<Charts>], board: &Board) {
    let Some((xn, yn, games)) = axes(k) else { return };
    if LEARN.contains(&k) {
        tip_rounds(ui, k, p, yn, runs, board);
        return;
    }
    if OPENINGS.contains(&k) {
        tip_openings(ui, p, runs, board);
        return;
    }
    egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), egui::Id::new("chart-tip"), |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let dim = |t: String| RichText::new(t).color(DIM).small();
        if !games {
            egui::Grid::new("tip-xy").num_columns(2).spacing([12.0, 2.0]).show(ui, |ui| {
                ui.label(dim(xn.to_string()));
                let share = if xn.starts_with("tick") { format!("   {:.0}% of the game", (100.0 * p.x / 24_000.0).clamp(0.0, 100.0)) } else { String::new() };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(figure(p.x.max(0.0))).strong());
                    ui.label(dim(share));
                });
                ui.end_row();
                ui.label(dim(yn.to_string()));
                ui.label(RichText::new(figure(p.y)).strong());
                ui.end_row();
            });
            return;
        }
        let x = p.x.round().max(0.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Game {}", commas(x as i64))).strong().size(15.0));
            ui.label(dim(format!("   pointer at {} {yn}  ·  gold, people and the rest are this one game's", figure(p.y))));
        });
        let here: Vec<(&Arc<Charts>, &Rec)> = runs.iter().filter_map(|c| c.at(x).filter(|r| (r.id - x).abs() < 0.02 * c.games.max(50) as f64).map(|r| (c, r))).collect();
        if here.is_empty() {
            ui.label(dim("no shown run has a game here".into()));
            return;
        }
        ui.separator();
        // "best so far" is what the step line shows at this game; "this game" is the one game
        // played at this number (its dot), which is usually far below the line.
        egui::Grid::new("tip-runs").num_columns(8).spacing([14.0, 3.0]).striped(true).show(ui, |ui| {
            for h in ["run", "best so far", "this game", "gold", "people", "largest", "kept", "kinds so far"] {
                ui.label(dim(h.to_string()));
            }
            ui.end_row();
            for (c, r) in &here {
                let col = colour(board, &c.name);
                let near = if (r.id - x).abs() >= 0.5 { format!("  (game {})", commas(r.id as i64)) } else { String::new() };
                ui.label(RichText::new(format!("■ {}{near}", c.name)).color(col));
                let best = c.best_line.iter().take_while(|p| p[0] <= r.id).map(|p| p[1]).fold(f64::NAN, f64::max);
                ui.label(RichText::new(if best.is_nan() { "-".to_string() } else { c.scale.fmt(best) }).color(col).strong()).on_hover_text(&c.scale.label);
                ui.label(c.scale.fmt(r.score));
                ui.label(commas(r.gold as i64));
                ui.label(format!("{}", r.people));
                ui.label(format!("{}", r.peak));
                match r.got {
                    2 => ui.label(RichText::new("new kind").color(TRAIN)),
                    1 => ui.label(RichText::new("better").color(TRAIN)),
                    0 => ui.label(dim("no".into())),
                    _ => ui.label(dim("-".into())),
                };
                ui.label(if r.cells > 0.0 { commas(r.cells as i64) } else { "-".into() });
                ui.end_row();
            }
        });
        // What made each game, in words (one short block a run).
        ui.add_space(2.0);
        ui.set_max_width(560.0);
        for (c, r) in &here {
            let mut parts: Vec<String> = Vec::new();
            if !r.ops.is_empty() {
                parts.push(format!("changes: {}", changes(&r.ops)));
            }
            if scales_of(runs).len() > 1 {
                parts.push(format!("score: {}", c.scale.label));
            }
            if let Some(g) = board.deep.get(&c.name).and_then(|d| d.game(r.id as i64)) {
                if g.act[0] >= 0 {
                    parts.push(format!("half its steps by tick {}, 90% by {}", commas(g.act[0] as i64), commas(g.act[1] as i64)));
                }
                if g.steps > 0 && g.failed >= 0 {
                    parts.push(format!("{} of {} steps refused", g.failed, g.steps));
                }
            }
            let when = clock(r.time);
            if !when.is_empty() {
                parts.push(format!("played {when}"));
            }
            if !parts.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("■").color(colour(board, &c.name)).small());
                    ui.label(dim(parts.join("  ·  ")));
                });
            }
        }
    });
}

/// Each run's round nearest to game `x` (a run that learns by playing), when there is one within
/// a round's games of it.
fn rounds_at<'a>(x: f64, runs: &'a [Arc<Charts>], board: &'a Board) -> Vec<(&'a Arc<Charts>, &'a Round)> {
    runs.iter()
        .filter_map(|c| {
            let r = board.rounds.get(&c.name)?;
            let (first, last) = (r.first()?, r.last()?);
            let gap = if r.len() > 1 { (last.games - first.games) / (r.len() - 1) as f64 } else { last.games };
            let near = r.iter().min_by(|a, b| (a.games - x).abs().total_cmp(&(b.games - x).abs()))?;
            ((near.games - x).abs() <= gap.max(1.0)).then_some((c, near))
        })
        .collect()
}

/// The run the openings charts are of: the first shown run that has openings.
fn openings_run<'a>(runs: &'a [Arc<Charts>], board: &'a Board) -> Option<(&'a Arc<Charts>, bool, &'a Arc<Vec<crate::openings::Round>>)> {
    runs.iter().find_map(|c| board.openings.get(&c.name).filter(|o| !o.1.is_empty()).map(|o| (c, o.0, &o.1)))
}

/// Each shown run's round of openings nearest game `x`: its openings there.
fn tip_openings(ui: &egui::Ui, p: PlotPoint, runs: &[Arc<Charts>], board: &Board) {
    egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), egui::Id::new("chart-tip"), |ui| {
        let dim = |t: String| RichText::new(t).color(DIM).small();
        let x = p.x.round().max(0.0);
        ui.label(RichText::new(format!("Game {}", commas(x as i64))).strong().size(15.0));
        let mut any = false;
        for c in runs {
            let Some((_, rs)) = board.openings.get(&c.name) else { continue };
            let Some(r) = rs.iter().min_by(|a, b| (a.games - x).abs().total_cmp(&(b.games - x).abs())) else { continue };
            any = true;
            ui.separator();
            let m = r.mean();
            ui.label(RichText::new(format!("■ {}  round {}: {} games, {} openings, average {}", c.name, r.round, commas(r.n() as i64), r.distinct(), c.scale.fmt(m))).color(colour(board, &c.name)));
            egui::Grid::new(("tip-open", c.name.as_str())).num_columns(4).spacing([12.0, 2.0]).show(ui, |ui| {
                for f in &r.families {
                    let star = crate::openings::stands_out(f, m, RARE);
                    ui.label(RichText::new(format!("{}{}", if star { "★ " } else { "" }, f.name)).color(if star { RESEARCH } else { FG }));
                    ui.label(format!("{:.0}%", 100.0 * f.n as f64 / r.n().max(1) as f64));
                    ui.label(dim(format!("mean {}", c.scale.fmt(f.mean))));
                    ui.label(dim(format!("best {}", c.scale.fmt(f.best))));
                    ui.end_row();
                }
            });
        }
        if !any {
            ui.label(dim("no shown run has openings here".into()));
        }
    });
}

/// The card beside the pointer on a chart of rounds (`LEARN`): each shown run's round there, with
/// every figure the chart draws in its plain name.
fn tip_rounds(ui: &egui::Ui, k: usize, p: PlotPoint, yn: &str, runs: &[Arc<Charts>], board: &Board) {
    egui::show_tooltip_at_pointer(ui.ctx(), ui.layer_id(), egui::Id::new("chart-tip"), |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        let dim = |t: String| RichText::new(t).color(DIM).small();
        let x = p.x.round().max(0.0);
        let y = if k == 30 { format!("{:.1}", p.y) } else { format!("{:.2}", p.y) };
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Game {}", commas(x as i64))).strong().size(15.0));
            ui.label(dim(format!("   pointer at {y} {yn}  ·  each run's round nearest here")));
        });
        let here = rounds_at(x, runs, board);
        if here.is_empty() {
            let any = runs.iter().any(|c| board.rounds.contains_key(&c.name));
            ui.label(dim(if any { "no shown run has a round here" } else { "the runs shown do not learn by playing: no rounds" }.into()));
            return;
        }
        ui.separator();
        let plain = here.iter().any(|(_, r)| r.mean_plain.is_finite());
        let heads: &[&str] = match k {
            29 if plain => &["average", "middle", "his best play", "plain games", "in a mood"],
            29 => &["average", "middle", "his best play"],
            30 => &["does nothing", "moves a game"],
            31 => &["predictor explains", "share from curiosity", "pace halved", "steps (how far it moved)"],
            _ => &["how undecided"],
        };
        let num = |v: f64| if v.is_finite() { format!("{v:.2}") } else { "-".to_string() };
        egui::Grid::new("tip-rounds").num_columns(3 + heads.len()).spacing([14.0, 3.0]).striped(true).show(ui, |ui| {
            for h in ["run", "round", "games so far"].iter().chain(heads) {
                ui.label(dim(h.to_string()));
            }
            ui.end_row();
            for (c, r) in &here {
                let col = colour(board, &c.name);
                ui.label(RichText::new(format!("■ {}", c.name)).color(col));
                ui.label(format!("{}", r.round));
                ui.label(commas(r.games as i64));
                let sc = &c.scale;
                let on = |v: f64| if v.is_finite() { sc.fmt(v) } else { "-".to_string() };
                let whole = |v: f64| if v.is_finite() { figure(v) } else { "-".to_string() };
                let vals: Vec<String> = match k {
                    29 => {
                        let mut v = vec![on(r.mean), on(r.median), r.greedy.map(|g| format!("{}  ({} gold, {} people)", sc.fmt(g[0]), commas(g[1] as i64), g[2])).unwrap_or_else(|| "not played".into())];
                        if plain {
                            v.extend([on(r.mean_plain), on(r.mean_mood)]);
                        }
                        v
                    }
                    30 => vec![
                        if r.nothing.is_finite() { format!("{:.1}% of his choices", 100.0 * r.nothing) } else { "-".into() },
                        if r.moves.is_finite() { format!("{} (+{} with no ground, {} refused)", whole(r.moves), whole(r.dropped), whole(r.refused)) } else { "-".into() },
                    ],
                    31 => vec![num(r.value_fit), num(r.bonus_share), if r.halved.is_finite() { format!("{} times", r.halved) } else { "-".into() }, format!("{} ({})", whole(r.steps), if r.kl.is_finite() { format!("{:.4}", r.kl) } else { "-".into() })],
                    _ => vec![num(r.entropy)],
                };
                for (j, v) in vals.into_iter().enumerate() {
                    if j == 0 {
                        ui.label(RichText::new(v).color(col).strong());
                    } else {
                        ui.label(v);
                    }
                }
                ui.end_row();
            }
        });
        ui.add_space(2.0);
        ui.set_max_width(560.0);
        let idle = here.iter().map(|(_, r)| r.idle_score).find(|v| v.is_finite());
        let note = match k {
            29 => idle.map(|i| format!("A game that does nothing at all scores {i:.2}: below it he wastes gold, on it he sits still, above it he has found something that pays.")).unwrap_or_default()
                + if plain { " Plain games: the ones played without a mood (what he is; the safety net judges by them)." } else { "" },
            31 => "Predictor explains: 1 = all of the games' outcomes, 0 = none, below 0 = worse than guessing the average. Share from curiosity: 0 = none of what he learned from was the bonus for trying new things. Pace halved: times learning was slowed in the round because it moved too far.".to_string(),
            32 => format!("{ALL_ALIKE:.2} would be every action alike (fully random); lower: he has made up his mind more."),
            _ => String::new(),
        };
        if !note.is_empty() {
            ui.add(egui::Label::new(dim(note)).wrap());
        }
        for (c, r) in &here {
            let mut parts: Vec<String> = Vec::new();
            if let (29, Some(t)) = (k, r.top) {
                parts.push(format!("the round's best game {} ({} gold, {} people)", c.scale.fmt(t[0]), commas(t[1] as i64), t[2]));
            }
            if let (29, Some(b)) = (k, r.branches) {
                parts.push(format!("practice games (not in the figures above): {} played, {} forced as asked, {} could not be, mean {}", b[0], b[1], b[2], c.scale.fmt(b[3])));
            }
            if k == 29 && r.post.is_finite() {
                // The army goal's round figures.
                let short = r.short.map(|s| format!(", held back by: no post {}, gold {}, people {} games", s[0], s[1], s[2])).unwrap_or_default();
                parts.push(format!("{:.0}% of games had a mercenary post, {} idle peasants, {} gold and {} people on average{short}", 100.0 * r.post, figure(r.idle), figure(r.gold), figure(r.people)));
            }
            if k == 29 && scales_of(runs).len() > 1 {
                parts.push(format!("score: {}", c.scale.label));
            }
            let when = if r.time.is_finite() { clock(r.time) } else { String::new() };
            if !when.is_empty() {
                parts.push(format!("round {} ended {when}", r.round));
            }
            if !parts.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("■").color(colour(board, &c.name)).small());
                    ui.label(dim(parts.join("  ·  ")));
                });
            }
        }
    });
}

#[allow(dead_code)]
fn readout(c: &Charts, r: &Rec, board: &Board) -> String {
    let got = match r.got {
        2 => "  kept: a new kind of town",
        1 => "  kept: better than its kind",
        0 => "  not kept",
        _ => "",
    };
    let cells = if r.cells > 0.0 { format!("  {} kinds of town", commas(r.cells as i64)) } else { String::new() };
    let when = clock(r.time);
    let mut deep = String::new();
    if let Some(g) = board.deep.get(&c.name).and_then(|d| d.game(r.id as i64)) {
        if g.act[0] >= 0 {
            deep.push_str(&format!("  plans act: half by tick {}, 90% by {}", commas(g.act[0] as i64), commas(g.act[1] as i64)));
        }
        if g.steps > 0 && g.failed >= 0 {
            deep.push_str(&format!("  refused {} of {} steps", g.failed, g.steps));
        }
    }
    format!(
        "{} game {}: score {:.2}  {} gold  {} people (largest {}){got}{cells}{deep}{}{}",
        c.name,
        commas(r.id as i64),
        r.score,
        commas(r.gold as i64),
        r.people,
        r.peak,
        if when.is_empty() { String::new() } else { format!("  at {when}") },
        if r.ops.is_empty() { String::new() } else { format!("  changes: {}", r.ops) }
    )
}

impl ChartsTab {
    pub fn new() -> ChartsTab {
        let tiles = std::fs::read_to_string(layout_path()).ok().and_then(|t| parse_layout(&t)).unwrap_or_else(default_tiles);
        ChartsTab {
            open_why: None,
            shown: None,
            human: true,
            tiles,
            drag: None,
            only: None,
            newest_range: false,
            fit: 0,
            hover: None,
            open_window: 1,
            menu_runs: crate::shown::opened("runs"),
            menu_charts: crate::shown::opened("charts"),
            menu_view: crate::shown::opened("view"),
        }
    }

    /// "Charts ⏷": the one-click sets, then every chart under its heading with a tick; a chart with
    /// no data for the runs chosen is greyed.
    fn charts_menu(&mut self, ui: &mut egui::Ui, runs: &[Arc<Charts>], board: &Board) {
        let mut open = self.menu_charts;
        let mut changed = false;
        let on_grid = self.tiles.iter().filter(|t| has_data(t.chart, runs, board)).count();
        let label = format!("Charts ({on_grid})");
        crate::shown::dropdown(ui, "charts-menu", &label, &mut open, "Which charts are on the grid", |ui| {
            ui.set_max_width(3.0 * 300.0 + 2.0 * ui.spacing().item_spacing.x);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Sets").color(DIM));
                if ui.button("Overview").on_hover_text("Score, people, gold, how often he does nothing (a run that learns by playing) and the openings table: the default").clicked() {
                    self.tiles = default_tiles();
                    changed = true;
                }
                for (name, what, set) in SETS {
                    let any = set.iter().any(|&k| has_data(k, runs, board));
                    if ui.add_enabled(any, egui::Button::new(name)).on_hover_text(what).on_disabled_hover_text(format!("{what}. None of them has data for the runs chosen.")).clicked() {
                        self.tiles = set.iter().map(|&chart| Tile { chart, span: 1, tall: false }).collect();
                        changed = true;
                    }
                }
                if ui.button("Everything for these runs").on_hover_text("Every chart that has data for the runs chosen").clicked() {
                    self.tiles = ORDER.iter().filter(|&&k| has_data(k, runs, board)).map(|&chart| Tile { chart, span: 1, tall: false }).collect();
                    changed = true;
                }
            });
            ui.separator();
            ui.horizontal_top(|ui| {
                for cols in GROUP_COLS {
                    ui.vertical(|ui| {
                        ui.set_width(300.0);
                        for (head, charts) in &GROUPS[cols] {
                            ui.label(RichText::new(*head).color(ACCENT).strong());
                            for &k in charts.iter() {
                                let data = has_data(k, runs, board);
                                let at = self.tiles.iter().position(|t| t.chart == k);
                                let mut on = at.is_some();
                                let text = RichText::new(CHARTS[k].0).color(if data { FG } else { DIM });
                                let hover = if data { CHARTS[k].1.to_string() } else { format!("{}\n\nNo data for the runs chosen: not drawn.", CHARTS[k].1) };
                                ui.horizontal(|ui| {
                                    if ui.checkbox(&mut on, text).on_hover_text(hover).changed() {
                                        match at {
                                            Some(i) if self.tiles.len() > 1 => {
                                                self.tiles.remove(i);
                                            }
                                            Some(_) => {}
                                            None => self.tiles.push(Tile { chart: k, span: 1, tall: false }),
                                        }
                                        changed = true;
                                    }
                                    if !data {
                                        ui.label(RichText::new("no data").color(DIM).small());
                                    }
                                });
                            }
                            ui.add_space(4.0);
                        }
                    });
                }
            });
            ui.separator();
            ui.label(RichText::new("Greyed: no data for the runs chosen. Ticked, they stay picked and come back with a run that has them.").color(DIM).small());
        });
        self.menu_charts = open;
        if changed {
            self.only = None;
            self.drag = None;
            self.save_layout();
        }
    }

    /// "View ⏷": your game's lines, the range, whole runs, the default layout.
    fn view_menu(&mut self, ui: &mut egui::Ui, runs: &[Arc<Charts>], reset: &mut bool) {
        let mut open = self.menu_view;
        let many = runs.len() > 1;
        crate::shown::dropdown(ui, "view-menu", "View", &mut open, "Your game's lines, how much of the runs, the layout", |ui| {
            ui.set_min_width(330.0);
            ui.set_max_width(380.0);
            let yours = you_lines(runs).into_iter().map(|y| y.1).collect::<Vec<_>>().join("; ");
            ui.checkbox(&mut self.human, "Human line").on_hover_text(format!(
                "Your game: on the score charts where the run's scale has it ({}), and your 13,017 gold and 304 people",
                if yours.is_empty() { "none of the runs shown has it".to_string() } else { yours }
            ));
            ui.add_enabled(many, egui::Checkbox::new(&mut self.newest_range, "Only as far as the newest run"))
                .on_hover_text("Cut the other runs to the newest run's games, so a young run is not squeezed against an old one")
                .on_disabled_hover_text("With two runs or more chosen");
            ui.separator();
            if ui.button("Whole runs").on_hover_text("Every chart shows all of its data again (also: double-click a chart)").clicked() {
                self.fit += 1;
            }
            if ui.button("Reset layout").on_hover_text("The default charts, in their default places and sizes").clicked() {
                *reset = true;
            }
            ui.separator();
            ui.add(egui::Label::new(RichText::new("Point at a chart for the figures there. Drag: move · Ctrl+wheel or a right-button box: zoom (the charts over games follow) · double-click: whole again · a title: only that chart · drag a title onto another chart: put it there").color(DIM).small()).wrap());
        });
        self.menu_view = open;
    }

    fn save_layout(&self) {
        let p = layout_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, layout_json(&self.tiles));
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, board: &Arc<Board>, listed: &mut crate::shown::Shown) {
        let area = ui.available_rect_before_wrap().shrink(10.0);
        if board.runs.is_empty() {
            ui.painter().text(area.center(), Align2::CENTER_CENTER, "No training run has written its progress yet.", FontId::proportional(18.0), DIM);
            return;
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::LEFT)));
        let ui = &mut child;
        // The runs listed ("Runs ⏷"), and of them the ones chosen (the chips).
        let visible: Vec<&Arc<Charts>> = board.runs.iter().filter(|c| listed.shows(&c.name)).collect();
        let menu_list: Vec<(String, Color32, String)> = board.runs.iter().map(|c| (c.name.clone(), colour(board, &c.name), format!("{} games{}", commas(c.games as i64), if c.live { ", live" } else { "" }))).collect();
        if visible.is_empty() {
            ui.horizontal(|ui| {
                listed.menu(ui, &mut self.menu_runs, &menu_list);
                ui.label(RichText::new("Every run is hidden: tick one in Runs ⏷ to list it again.").color(DIM));
            });
            return;
        }
        let chosen = self.shown.get_or_insert_with(|| visible.iter().take(2).map(|c| c.name.clone()).collect());
        if !visible.iter().any(|c| chosen.contains(&c.name)) {
            chosen.insert(visible[0].name.clone());
        }
        let runs: Vec<Arc<Charts>> = visible.iter().filter(|c| chosen.contains(&c.name)).map(|c| (*c).clone()).collect();
        let many = runs.len() > 1;

        // One row: a chip per listed run (in the colour of its lines), then the three menus.
        let mut reset = false;
        ui.horizontal_wrapped(|ui| {
            for c in &visible {
                let chosen = self.shown.get_or_insert_with(BTreeSet::new);
                let on = chosen.contains(&c.name);
                let col = colour(board, &c.name);
                // (Only the name: a count or "live" here changes the chip's width as the run plays, and
                // every chip after it jumps. Both are in the table below.)
                let text = RichText::new(format!("■ {}", c.name)).color(if on { col } else { DIM });
                let tip = format!("{} games, best {} ({}){}. Click to show or hide.", commas(c.games as i64), c.scale.fmt(c.best.0), c.scale.label, if c.full { "" } else { " (from its log: no kept share, kinds of town or speed)" });
                // Shown: the run's own colour (text, edge and a faint fill of it). Hidden: grey.
                let chip = egui::Button::new(text)
                    .fill(if on { col.gamma_multiply(0.16) } else { Color32::TRANSPARENT })
                    .stroke(egui::Stroke::new(1.5_f32, if on { col } else { DIM.gamma_multiply(0.4) }));
                let r = ui.add(chip).on_hover_text(tip);
                if r.clicked() {
                    let shown_here = visible.iter().filter(|v| chosen.contains(&v.name)).count();
                    if on && shown_here > 1 {
                        chosen.remove(&c.name);
                    } else {
                        chosen.insert(c.name.clone());
                    }
                }
            }
            ui.separator();
            listed.menu(ui, &mut self.menu_runs, &menu_list);
            self.charts_menu(ui, &runs, board);
            self.view_menu(ui, &runs, &mut reset);
            if self.only.is_some() && ui.button("◀ All charts").clicked() {
                self.only = None;
            }
        });
        if reset {
            self.tiles = default_tiles();
            self.only = None;
            self.drag = None;
            self.save_layout();
        }
        ui.add_space(2.0);

        // The figures: one row a run.
        egui::Grid::new("run-figures").spacing([26.0, 1.0]).show(ui, |ui| {
            for h in ["run", "games", "best score", "best town", "since the best", "speed", "kinds of town", ""] {
                ui.label(RichText::new(h).color(DIM).small());
            }
            ui.end_row();
            for c in &runs {
                let col = colour(board, &c.name);
                ui.label(RichText::new(format!("■ {}{}", c.name, if c.live { "  live" } else { "" })).color(col).size(16.0));
                ui.label(RichText::new(commas(c.games as i64)).size(16.0));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(c.scale.fmt(c.best.0)).color(if c.scale.reaches_you(c.best.0) { RESEARCH } else { FG }).size(16.0).strong());
                    ui.label(RichText::new(&c.scale.short).color(DIM).small());
                })
                .response
                .on_hover_text(format!("{}\n{}", c.scale.label, c.scale.long));
                ui.label(format!("{} gold, {} people (game {})", commas(c.best.1), c.best.2, commas(c.best.3)));
                ui.label(commas(c.since_best as i64));
                ui.label(if c.per_min > 0.0 { format!("{:.0} games / min", c.per_min) } else { "-".into() });
                // A run that learns by playing finds no kinds of town ("-"); its latest round's
                // average goes after its Why? (the last column: nothing else moves).
                let rounds = board.rounds.get(&c.name).filter(|r| !r.is_empty());
                ui.label(if c.archive { commas(c.cells) } else { "-".into() });
                let why = |ui: &mut egui::Ui, open: &mut Option<(String, i64)>| {
                    if c.best.3 >= 0 && ui.small_button("Why?").on_hover_text(format!("Why each step of game {}'s plan is there, and what it is worth today", commas(c.best.3))).clicked() {
                        *open = Some((c.name.clone(), c.best.3));
                    }
                };
                match rounds.and_then(|r| r.iter().rev().find(|x| x.mean.is_finite())) {
                    Some(last) => {
                        ui.horizontal(|ui| {
                            why(ui, &mut self.open_why);
                            ui.label(RichText::new(format!("now averaging {}", c.scale.fmt(last.mean))).color(DIM)).on_hover_text(format!("The average score ({}) of round {}'s games", c.scale.label, last.round));
                        });
                    }
                    None => why(ui, &mut self.open_why),
                }
                ui.end_row();
            }
        });
        // (What is under the pointer is shown beside the pointer, tip(): a strip here that fills
        // and empties moved every chart below it. How to point, drag and zoom: in "View ⏷".)
        ui.add_space(4.0);

        // The charts: tiles in rows, each 1 to 3 columns wide and one or two rows tall; a title
        // dragged onto another chart takes that chart's place.
        // (Each with its place in self.tiles; a chart with no data for these runs is left off.)
        let vis: Vec<(usize, Tile)> = match self.only {
            Some(k) => vec![(usize::MAX, Tile { chart: k, span: 3, tall: false })],
            None => self.tiles.iter().copied().enumerate().filter(|(_, t)| has_data(t.chart, &runs, board)).collect(),
        };
        if vis.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new("None of the charts picked has data for the runs chosen: pick some in Charts ⏷ (greyed ones have none).").color(DIM));
            return;
        }
        let tiles: Vec<Tile> = vis.iter().map(|v| v.1).collect();
        let room = Rect::from_min_max(ui.cursor().min, area.max);
        let n = tiles.len().max(1);
        let cols = if self.only.is_some() || n == 1 { 1 } else if room.width() >= 1250.0 { 3 } else { 2 };
        // A row is never squeezed below a readable height: the charts scroll instead.
        // Charts that fill one row only (few charts for these runs): that row takes the whole height.
        let one_row = place(&tiles, cols, 1.0, 1.0).1 <= 1.0;
        let row_h = if self.only.is_some() || one_row { room.height() } else { (room.height() / 2.0).max(290.0) };
        let (rects, grid_h) = place(&tiles, cols, room.width() - 4.0, row_h);
        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(room.height());
        let mut hover = None;
        let mut scroll_ui = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::top_down(egui::Align::LEFT)));
        scroll = scroll.id_salt("charts-scroll");
        let mut layout_changed = false;
        scroll.show(&mut scroll_ui, |ui| {
        let (grid, _) = ui.allocate_exact_size(egui::vec2(room.width() - 4.0, grid_h), egui::Sense::hover());
        let newest = runs.iter().filter(|c| c.live).map(|c| c.games as f64).next().or_else(|| runs.iter().map(|c| c.games as f64).reduce(f64::min));
        let to = if self.newest_range && many { newest.map(|g| g + 1.0) } else { None };
        let focus = runs.iter().find(|c| c.full).unwrap_or(&runs[0]).clone();
        // The run the insight charts are of: the first shown run that has insights.json.
        let ins_run = runs.iter().find(|c| board.insights.contains_key(&c.name)).map(|c| c.name.clone());
        let ins = ins_run.as_ref().and_then(|n| board.insights.get(n)).cloned();
        let screen: Vec<Rect> = rects.iter().map(|r| r.translate(grid.min.to_vec2())).collect();
        let pointer = ui.ctx().pointer_latest_pos();
        // While a title is dragged: where it would go.
        let target = self.drag.and_then(|_| pointer).and_then(|p| screen.iter().position(|r| r.contains(p)));
        for (slot, tile) in tiles.iter().enumerate() {
            let k = tile.chart;
            let cell = screen[slot].shrink(6.0);
            // Its place in self.tiles (what a drag moves).
            let place_of = vis[slot].0;
            if let (Some(from), Some(t)) = (self.drag, target) {
                if t == slot && place_of != from {
                    ui.painter().rect_stroke(cell.expand(3.0), 6.0, egui::Stroke::new(2.0_f32, ACCENT));
                }
            }
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(cell).layout(egui::Layout::top_down(egui::Align::LEFT)));
            let (title, about, over_games) = CHARTS[k];
            let title = if (k == 8 || k == 9) && many {
                format!("{title} ({})", focus.name)
            } else if (k == 33 || k == 35) && many && openings_run(&runs, board).is_some() {
                format!("{title} ({})", openings_run(&runs, board).map(|o| o.0.name.clone()).unwrap_or_default())
            } else if INSIGHTS.contains(&k) && many && ins_run.is_some() {
                format!("{title} ({})", ins_run.clone().unwrap_or_default())
            } else {
                title.to_string()
            };
            ui.horizontal(|ui| {
                let r = ui.add(egui::Label::new(RichText::new(&title).strong().size(16.0)).selectable(false).sense(egui::Sense::click_and_drag())).on_hover_cursor(egui::CursorIcon::PointingHand);
                let r = r.on_hover_text(format!(
                    "{about}\n\n{}",
                    if self.only.is_some() { "Click: back to all the charts" } else { "Click: only this chart, large · drag onto another chart: put it there" }
                ));
                if r.clicked() {
                    self.only = if self.only.is_some() { None } else { Some(k) };
                }
                if self.only.is_none() {
                    if r.drag_started() {
                        self.drag = Some(place_of);
                    }
                    if r.dragged() || self.drag == Some(place_of) {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
                        if let Some(p) = pointer {
                            // The title, following the pointer.
                            let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("chart-drag"));
                            let painter = ui.ctx().layer_painter(layer);
                            let galley = painter.layout_no_wrap(title.clone(), FontId::proportional(15.0), Color32::WHITE);
                            let rect = Rect::from_min_size(p + egui::vec2(14.0, 8.0), galley.size()).expand(5.0);
                            painter.rect_filled(rect, 4.0, ACCENT.gamma_multiply(0.85));
                            painter.galley(rect.min + egui::vec2(5.0, 5.0), galley, Color32::WHITE);
                        }
                    }
                    if r.drag_stopped() {
                        if let (Some(from), Some(t)) = (self.drag, target.map(|t| vis[t].0)) {
                            if from != t && from < self.tiles.len() && t < self.tiles.len() {
                                let moved = self.tiles.remove(from);
                                self.tiles.insert(t, moved);
                                layout_changed = true;
                            }
                        }
                        self.drag = None;
                    }
                }
                ui.label(RichText::new(if self.only.is_some() { "◀" } else { "⛶" }).color(DIM));
                ui.label(RichText::new("?").color(DIM)).on_hover_text(about);
                if self.only.is_none() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if ui.small_button("❌").on_hover_text("Take this chart off").clicked() && self.tiles.len() > 1 {
                            if let Some(i) = self.tiles.iter().position(|t| t.chart == k) {
                                self.tiles.remove(i);
                                layout_changed = true;
                            }
                        }
                        let tall = self.tiles.iter().find(|t| t.chart == k).is_some_and(|t| t.tall);
                        if ui.small_button(if tall { "↕ tall" } else { "↕" }).on_hover_text("Height: one row or two").clicked() {
                            if let Some(t) = self.tiles.iter_mut().find(|t| t.chart == k) {
                                t.tall = !t.tall;
                                layout_changed = true;
                            }
                        }
                        let span = self.tiles.iter().find(|t| t.chart == k).map(|t| t.span).unwrap_or(1);
                        if ui.small_button(format!("↔ {span}")).on_hover_text("Width: 1, 2 or 3 columns (click for the next)").clicked() {
                            if let Some(t) = self.tiles.iter_mut().find(|t| t.chart == k) {
                                t.span = t.span % 3 + 1;
                                layout_changed = true;
                            }
                        }
                    });
                }
            });
            // A legend of our own, above the plot: it never covers the lines.
            let legend = legend_of(k, &runs, many, self.human, board, ins.as_deref());
            legend_row(&mut ui, &legend);
            let h = ui.available_height().max(60.0);
            let id = ("chart", k, self.fit);
            let mut plot = Plot::new(id).height(h).show_background(false).allow_scroll(false).allow_boxed_zoom(true).allow_double_click_reset(true).y_axis_formatter(thousands).y_axis_min_width(40.0).label_formatter(|_, _| String::new());
            if over_games {
                plot = plot.x_axis_label("game").x_axis_formatter(thousands).link_axis("train-x", true, false).link_cursor("train-x", true, false).include_x(0.0);
            }
            let human = self.human;
            let line = |pts: &[[f64; 2]], c: Color32| Line::new(PlotPoints::from(cut(pts, to))).color(c).width(2.0_f32);
            let reference = |y: f64| HLine::new(y).color(RESEARCH.gamma_multiply(0.8)).style(LineStyle::dashed_loose()).width(1.5_f32);
            let run_col = |c: &Charts, solo: Color32| if many { colour(board, &c.name) } else { solo };
            let restarts = |pu: &mut egui_plot::PlotUi, c: &Charts| {
                for x in c.restarts.iter().filter(|x| to.is_none_or(|t| **x <= t)) {
                    pu.vline(VLine::new(*x).color(Color32::from_white_alpha(50)).style(LineStyle::dashed_dense()).width(1.0_f32));
                }
            };
            let lto = to.map(log_x);
            let lline = |pts: &[[f64; 2]], c: Color32| Line::new(PlotPoints::from(cut(pts, lto))).color(c).width(2.0_f32);
            let deeps: Vec<(&Arc<Charts>, &Arc<Deep>)> = runs.iter().filter_map(|c| board.deep.get(&c.name).map(|d| (c, d))).collect();
            let no_log = "From the run's log (games.jsonl): not read yet.";
            let no_archive = "Only for a plan search's progress file (what its archive kept, its kinds of town); the runs shown have none (a run that learns by playing keeps no archive).";
            let no_ins = "No insights for the runs shown: run  python3 tools/insights.py RUN  (in WSL) to make insights.json.";
            let resp = match k {
                22 | 26 | 27 => {
                    let rows: Vec<(String, f64, f64)> = match (k, ins.as_deref()) {
                        (22, Some(i)) => i.gold.as_ref().map(|(l, t, r)| l.iter().cloned().zip(t.iter().copied().zip(r.iter().copied())).map(|(a, (b, c))| (a, b, c)).collect()).unwrap_or_default(),
                        (27, Some(i)) => i.buildings.as_ref().map(|(l, t, r)| l.iter().cloned().zip(t.iter().copied().zip(r.iter().copied())).map(|(a, (b, c))| (a, b, c)).collect()).unwrap_or_default(),
                        _ => Vec::new(),
                    };
                    if k == 26 {
                        let Some(i) = ins.as_deref().filter(|i| !i.first_change.is_empty()) else {
                            ui.label(RichText::new(no_ins).color(DIM));
                            continue;
                        };
                        let all: usize = i.first_change.iter().map(|b| b.1).sum::<usize>().max(1);
                        let n = i.first_change.len();
                        let bars: Vec<Bar> = i
                            .first_change
                            .iter()
                            .enumerate()
                            .flat_map(|(j, b)| {
                                let y = (n - 1 - j) as f64 * 3.0;
                                [
                                    Bar::new(y + 0.55, 100.0 * b.1 as f64 / all as f64).width(0.95).name(format!("{}: {:.1}% of children", b.0, 100.0 * b.1 as f64 / all as f64)).fill(BLUE.gamma_multiply(0.8)),
                                    Bar::new(y - 0.55, if b.2.is_nan() { 0.0 } else { b.2 }).width(0.95).name(format!("{}: {:.1}% of them kept", b.0, b.2)).fill(TRAIN.gamma_multiply(0.8)),
                                ]
                            })
                            .collect();
                        plot.x_axis_label("% (blue: of all children; green: of them, kept)").include_x(0.0).show_grid([true, false]).show_axes([true, false]).show_y(false).show(&mut ui, |pu| {
                            pu.bar_chart(BarChart::new(bars).horizontal().element_formatter(Box::new(|b, _| b.name.clone())));
                            for (j, b) in i.first_change.iter().enumerate() {
                                let y = (n - 1 - j) as f64 * 3.0 + 1.6;
                                let t = format!(" {}: {} children ({:.1}%), {:.1}% kept, {:.1}% new kinds, {} new bests", b.0, commas(b.1 as i64), 100.0 * b.1 as f64 / all as f64, b.2, b.3, b.4);
                                pu.text(egui_plot::Text::new(PlotPoint::new(0.0, y), RichText::new(t).size(12.0).color(Color32::WHITE)).anchor(Align2::LEFT_CENTER));
                            }
                            None
                        })
                    } else {
                        if rows.is_empty() {
                            ui.label(RichText::new(if ins.is_some() { "This run's insights have no frames detail for this (an older log)." } else { no_ins }).color(DIM));
                            continue;
                        }
                        let unit = if k == 22 { " gold" } else { " a game" };
                        plot.x_axis_label(if k == 22 { "gold per game (spent: left)" } else { "buildings standing at the end, per game" }).x_axis_formatter(thousands).include_x(0.0).show_grid([true, false]).show_axes([true, false]).show_y(false).show(&mut ui, |pu| {
                            pair_bars(pu, &rows, unit);
                            None
                        })
                    }
                }
                23 | 24 => {
                    let Some((names, top, rest)) = ins.as_deref().and_then(|i| if k == 23 { i.caps.as_ref() } else { i.popularity.as_ref() }) else {
                        ui.label(RichText::new(no_ins).color(DIM));
                        continue;
                    };
                    let xs = insight_ticks();
                    let pts = |v: &Vec<f64>| -> Vec<[f64; 2]> { xs.iter().zip(v).filter(|(_, y)| y.is_finite()).map(|(x, y)| [*x, *y]).collect() };
                    let cols = if k == 23 { vec![BLUE, GOLD, FG, BAD] } else { PALETTE.to_vec() };
                    let mut plot = plot.y_axis_label(if k == 23 { "people / places" } else { "popularity points" }).x_axis_label("tick in the game").x_axis_formatter(ticks).include_x(0.0).include_x(24_000.0);
                    if k == 23 {
                        plot = plot.include_y(0.0);
                    }
                    plot.show(&mut ui, |pu| {
                        for (j, _) in names.iter().enumerate() {
                            let col = cols[j % cols.len()];
                            pu.line(Line::new(PlotPoints::from(pts(&top[j]))).color(col).width(2.0_f32));
                            pu.line(Line::new(PlotPoints::from(pts(&rest[j]))).color(col.gamma_multiply(0.8)).width(1.5_f32).style(LineStyle::dashed_loose()));
                        }
                        if k == 24 {
                            pu.hline(HLine::new(0.0).color(Color32::from_white_alpha(60)).width(1.0_f32));
                        }
                        None
                    })
                }
                25 => {
                    let Some(i) = ins.as_deref().filter(|i| !i.refusals.is_empty()) else {
                        ui.label(RichText::new(no_ins).color(DIM));
                        continue;
                    };
                    plot.y_axis_label("% of steps refused").include_y(0.0).show(&mut ui, |pu| {
                        for (j, (_, pts)) in i.refusals.iter().enumerate() {
                            pu.line(line(pts, PALETTE[(j + 2) % PALETTE.len()]));
                        }
                        pu.pointer_coordinate()
                    })
                }
                28 => {
                    let full: Vec<&Arc<Charts>> = runs.iter().filter(|c| c.archive).collect();
                    if full.is_empty() {
                        ui.label(RichText::new(no_archive).color(DIM));
                        continue;
                    }
                    // Two panels on one game axis: the best score above, the kept share below.
                    let h = ui.available_height().max(120.0);
                    let top_h = (h * 0.55).max(60.0);
                    let base = |id: &str, height: f32| {
                        Plot::new((id.to_string(), self.fit)).height(height).label_formatter(|_, _| String::new()).show_background(false).allow_scroll(false).allow_boxed_zoom(true).allow_double_click_reset(true).y_axis_formatter(thousands).y_axis_min_width(40.0).x_axis_formatter(thousands).link_axis("train-x", true, false).link_cursor("train-x", true, false).include_x(0.0).include_y(0.0)
                    };
                    let a = base("burst-best", top_h).y_axis_label(score_axis(&runs, "best score")).show(&mut ui, |pu| {
                        for c in &full {
                            let col = run_col(c, TRAIN);
                            shade_bursts(pu, c, c.best.0, col, to);
                            pu.line(line(&c.best_line, col));
                            let marks: Vec<[f64; 2]> = c.bests.iter().map(|b| [b.0, b.1]).collect();
                            pu.points(Points::new(PlotPoints::from(cut(&marks, to))).shape(MarkerShape::Diamond).radius(3.0_f32).filled(true).color(col));
                        }
                        pu.pointer_coordinate()
                    });
                    let top_kept = full.iter().flat_map(|c| c.success.iter().map(|p| p[1])).fold(1.0, f64::max);
                    let b = base("burst-kept", (ui.available_height() - 4.0).max(60.0)).y_axis_label("% kept").x_axis_label("game").show(&mut ui, |pu| {
                        for c in &full {
                            let col = run_col(c, TRAIN);
                            shade_bursts(pu, c, top_kept, col, to);
                            pu.line(line(&c.success, col));
                            pu.line(line(&c.success_slow, col.gamma_multiply(0.7)).style(LineStyle::dashed_loose()).width(1.5_f32));
                        }
                        pu.pointer_coordinate()
                    });
                    if b.response.hovered() {
                        if let Some(p) = b.inner {
                            hover = Some(p.x);
                            tip(&ui, 5, p, &runs, board);
                        }
                    }
                    a
                }
                29..=32 => {
                    let with: Vec<(&Arc<Charts>, &Arc<Vec<Round>>)> = runs.iter().filter_map(|c| board.rounds.get(&c.name).filter(|r| !r.is_empty()).map(|r| (c, r))).collect();
                    if with.is_empty() {
                        ui.label(RichText::new("Only for a run that learns by playing (rounds.jsonl beside its log); the runs shown are plan searches.").color(DIM));
                        continue;
                    }
                    // (games, figure) of each round that has the figure.
                    let pts = |r: &[Round], f: fn(&Round) -> f64| -> Vec<[f64; 2]> { r.iter().map(|x| [x.games, f(x)]).filter(|p| p[1].is_finite()).collect() };
                    let dots = |p: &[[f64; 2]], c: Color32| Points::new(PlotPoints::from(cut(p, to))).radius(2.0_f32).filled(true).color(c);
                    match k {
                        29 => {
                            let idle = with.iter().find_map(|(_, r)| r.iter().rev().map(|x| x.idle_score).find(|v| v.is_finite()));
                            let mut plot = plot.y_axis_label(score_axis(&with.iter().map(|w| w.0.clone()).collect::<Vec<_>>(), "score")).include_y(0.0);
                            if let Some(i) = idle {
                                plot = plot.include_y(i * 1.1);
                            }
                            // Each run's "does nothing" on its own scale: one line when they agree.
                            let idles: Vec<(Color32, f64)> = with.iter().filter_map(|(c, r)| Some((colour(board, &c.name), r.iter().rev().map(|x| x.idle_score).find(|v| v.is_finite())?))).collect();
                            let one_idle = idles.windows(2).all(|w| w[0].1 == w[1].1);
                            plot.show(&mut ui, |pu| {
                                for (c, r) in &with {
                                    let col = colour(board, &c.name);
                                    let mean = pts(r, |x| x.mean);
                                    pu.line(line(&mean, col).width(2.5_f32));
                                    pu.points(dots(&mean, col));
                                    pu.line(line(&pts(r, |x| x.median), col.gamma_multiply(0.6)).width(1.0_f32));
                                    // His best play: a ring a round (none where it was not played).
                                    let g: Vec<[f64; 2]> = r.iter().filter_map(|x| x.greedy.map(|g| [x.games, g[0]])).collect();
                                    pu.points(Points::new(PlotPoints::from(cut(&g, to))).shape(MarkerShape::Circle).radius(4.0_f32).filled(false).color(col));
                                    // With moods: his plain games (what he is), dotted.
                                    let plain = pts(r, |x| x.mean_plain);
                                    if !plain.is_empty() {
                                        pu.line(line(&plain, col).style(LineStyle::dotted_dense()).width(2.0_f32));
                                    }
                                }
                                if one_idle {
                                    if let Some(i) = idle {
                                        pu.hline(HLine::new(i).color(IDLE).style(LineStyle::dashed_loose()).width(1.5_f32));
                                        let left = pu.plot_bounds().min()[0].max(0.0);
                                        pu.text(egui_plot::Text::new(PlotPoint::new(left, i), RichText::new(format!(" does nothing at all ({i:.2})")).size(12.0).color(IDLE)).anchor(Align2::LEFT_BOTTOM));
                                    }
                                } else {
                                    for (c, i) in &idles {
                                        pu.hline(HLine::new(*i).color(c.gamma_multiply(0.7)).style(LineStyle::dashed_loose()).width(1.5_f32));
                                    }
                                }
                                pu.pointer_coordinate()
                            })
                        }
                        30 => plot.y_axis_label("% of his choices").include_y(0.0).show(&mut ui, |pu| {
                            for (c, r) in &with {
                                let col = colour(board, &c.name);
                                let p = pts(r, |x| 100.0 * x.nothing);
                                pu.line(line(&p, col));
                                pu.points(dots(&p, col));
                            }
                            pu.pointer_coordinate()
                        }),
                        31 => plot.y_axis_label("share (1 = all)").include_y(0.0).include_y(1.0).show(&mut ui, |pu| {
                            pu.hline(HLine::new(0.0).color(Color32::from_white_alpha(60)).width(1.0_f32));
                            for (c, r) in &with {
                                let col = colour(board, &c.name);
                                // Far below 0 says nothing more than below 0: drawn no lower than -0.2.
                                let fit = pts(r, |x| x.value_fit.max(-0.2));
                                pu.line(line(&fit, col));
                                pu.points(dots(&fit, col));
                                let bonus = pts(r, |x| x.bonus_share);
                                pu.line(line(&bonus, col).style(LineStyle::dashed_loose()).width(1.5_f32));
                                pu.points(dots(&bonus, col));
                            }
                            pu.pointer_coordinate()
                        }),
                        _ => plot.y_axis_label("how undecided").include_y(0.0).include_y(ALL_ALIKE).show(&mut ui, |pu| {
                            pu.hline(HLine::new(ALL_ALIKE).color(IDLE).style(LineStyle::dashed_loose()).width(1.5_f32));
                            for (c, r) in &with {
                                let col = colour(board, &c.name);
                                let p = pts(r, |x| x.entropy);
                                pu.line(line(&p, col));
                                pu.points(dots(&p, col));
                            }
                            pu.pointer_coordinate()
                        }),
                    }
                }
                33 | 34 | 35 => {
                    let Some((oc, recorded, rs)) = openings_run(&runs, board) else {
                        ui.label(RichText::new("No openings for the runs shown: only a run that learns by playing has them (openings.jsonl, or worked out from its log once it is read).").color(DIM));
                        continue;
                    };
                    let source = if recorded { "recorded by the trainer (openings.jsonl)" } else { "worked out from the log by openings.py's rule (the run records none)" };
                    match k {
                        33 => {
                            let names = crate::openings::most_played(rs, OPEN_BANDS);
                            let xs: Vec<f64> = rs.iter().map(|r| r.games).collect();
                            // Each band's bottom and top at each round: the named ones in order, the rest on top.
                            let mut bottom = vec![0.0f64; rs.len()];
                            let mut bands: Vec<(String, Vec<f64>, Vec<f64>)> = Vec::new();
                            for name in names.iter().map(Some).chain([None]) {
                                let top: Vec<f64> = rs
                                    .iter()
                                    .zip(&bottom)
                                    .map(|(r, b)| {
                                        let n = r.n().max(1) as f64;
                                        let mine: usize = match name {
                                            Some(nm) => r.families.iter().filter(|f| &f.name == nm).map(|f| f.n).sum(),
                                            None => r.families.iter().filter(|f| !names.contains(&f.name)).map(|f| f.n).sum(),
                                        };
                                        b + 100.0 * mine as f64 / n
                                    })
                                    .collect();
                                bands.push((name.cloned().unwrap_or_else(|| "others".into()), bottom.clone(), top.clone()));
                                bottom = top;
                            }
                            plot.y_axis_label("% of the round's games").include_y(0.0).include_y(100.0).show(&mut ui, |pu| {
                                for (j, (name, lo, hi)) in bands.iter().enumerate() {
                                    let col = if j < names.len() { PALETTE[j % PALETTE.len()] } else { IDLE };
                                    let mut pts: Vec<[f64; 2]> = xs.iter().zip(hi).map(|(x, y)| [*x, *y]).collect();
                                    pts.extend(xs.iter().zip(lo).rev().map(|(x, y)| [*x, *y]));
                                    pu.polygon(Polygon::new(PlotPoints::from(cut(&pts, to))).fill_color(col.gamma_multiply(0.35)).stroke(egui::Stroke::new(1.0_f32, col)).name(name));
                                }
                                pu.pointer_coordinate()
                            })
                        }
                        34 => plot.y_axis_label("openings played").include_y(0.0).show(&mut ui, |pu| {
                            for c in &runs {
                                let Some((_, rs)) = board.openings.get(&c.name) else { continue };
                                let p: Vec<[f64; 2]> = rs.iter().map(|r| [r.games, r.distinct() as f64]).collect();
                                pu.line(line(&p, colour(board, &c.name)));
                                pu.points(Points::new(PlotPoints::from(cut(&p, to))).radius(2.0_f32).filled(true).color(colour(board, &c.name)));
                            }
                            pu.pointer_coordinate()
                        }),
                        _ => {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("rounds").color(DIM).small());
                                for (n, t) in [(1usize, "the latest"), (5, "last 5"), (20, "last 20"), (0, "all")] {
                                    if ui.selectable_label(self.open_window == n, RichText::new(t).small()).clicked() {
                                        self.open_window = n;
                                    }
                                }
                            });
                            let from = if self.open_window == 0 { 0 } else { rs.len().saturating_sub(self.open_window) };
                            let win = &rs[from..];
                            let fams = crate::openings::together(win);
                            let n: usize = fams.iter().map(|f| f.n).sum();
                            let mean = if n > 0 { fams.iter().map(|f| f.mean * f.n as f64).sum::<f64>() / n as f64 } else { f64::NAN };
                            let sc = &oc.scale;
                            let span = match (win.first(), win.last()) {
                                (Some(a), Some(b)) if a.round != b.round => format!("rounds {} to {}", a.round, b.round),
                                (Some(a), _) => format!("round {}", a.round),
                                _ => String::new(),
                            };
                            ui.label(RichText::new(format!("{span}: {} games, {} openings, average {} ({})", commas(n as i64), win.last().map(|r| r.distinct()).unwrap_or(0), sc.fmt(mean), sc.label)).color(FG));
                            egui::ScrollArea::vertical().id_salt("open-table").auto_shrink([false, false]).show(&mut ui, |ui| {
                                egui::Grid::new("open-grid").striped(true).num_columns(6).spacing([16.0, 3.0]).show(ui, |ui| {
                                    for h in ["opening", "share", "games", "mean", "vs the average", "best"] {
                                        ui.label(RichText::new(h).color(DIM).small());
                                    }
                                    ui.end_row();
                                    for f in &fams {
                                        let star = crate::openings::stands_out(f, mean, RARE);
                                        let name = match f.kinds {
                                            Some(k) => format!("{} ({k} openings)", f.name),
                                            None => f.name.clone(),
                                        };
                                        ui.label(RichText::new(format!("{}{name}", if star { "★ " } else { "" })).color(if star { RESEARCH } else { FG }).strong());
                                        ui.label(format!("{:.1}%", 100.0 * f.share));
                                        ui.label(commas(f.n as i64));
                                        ui.label(RichText::new(sc.fmt(f.mean)).color(if star { RESEARCH } else { FG }));
                                        let d = f.mean - mean;
                                        ui.label(RichText::new(format!("{}{}", if d >= 0.0 { "+" } else { "−" }, sc.fmt(d.abs()))).color(if d > 0.0 { TRAIN } else if d < 0.0 { BAD } else { DIM }));
                                        ui.label(sc.fmt(f.best));
                                        ui.end_row();
                                    }
                                });
                                ui.label(RichText::new(format!("★ played in fewer than {:.0}% of the games and scoring above the average. Openings {source}.", RARE * 100.0)).color(DIM).small());
                            });
                            continue;
                        }
                    }
                }
                10 => plot.y_axis_label(score_axis(&runs, "score")).x_axis_label("game (log scale)").x_axis_formatter(log_games).x_grid_spacer(log_grid).include_y(0.0).include_x(0.0).show(&mut ui, |pu| {
                    for c in &runs {
                        pu.points(Points::new(PlotPoints::from(cut(&c.log_dots, lto))).radius(1.2_f32).color(if many { run_col(c, FG).gamma_multiply(0.25) } else { Color32::from_white_alpha(22) }));
                    }
                    for c in &runs {
                        let col = run_col(c, TRAIN);
                        pu.line(lline(&c.log_avg, if many { col.gamma_multiply(0.55) } else { BLUE }).width(1.0_f32));
                        pu.line(lline(&c.log_best, col));
                        pu.points(Points::new(PlotPoints::from(cut(&c.log_marks, lto))).shape(MarkerShape::Diamond).radius(3.5_f32).filled(true).color(col));
                    }
                    if human {
                        for (y, _) in you_lines(&runs) {
                            pu.hline(reference(y));
                        }
                    }
                    // The read-out wants a game, not its logarithm.
                    pu.pointer_coordinate().map(|p| PlotPoint::new(10f64.powf(p.x), p.y))
                }),
                11 | 12 => {
                    if deeps.is_empty() {
                        ui.label(RichText::new(no_log).color(DIM));
                        continue;
                    }
                    let (unit, human_at, solo) = if k == 11 { ("people", HUMAN_PEOPLE, BLUE) } else { ("gold", HUMAN_GOLD, GOLD) };
                    plot.y_axis_label(unit).x_axis_label("tick in the game").x_axis_formatter(ticks).include_x(0.0).include_x(24_000.0).include_y(0.0).show(&mut ui, |pu| {
                        for (c, d) in &deeps {
                            let col = run_col(c, solo);
                            let (best, avg) = if k == 11 { (&d.in_best_people, &d.in_avg_people) } else { (&d.in_best_gold, &d.in_avg_gold) };
                            pu.line(Line::new(PlotPoints::from(best.clone())).color(col).width(2.0_f32));
                            pu.points(Points::new(PlotPoints::from(best.clone())).radius(2.5_f32).filled(true).color(col));
                            pu.line(Line::new(PlotPoints::from(avg.clone())).color(col).width(1.5_f32).style(LineStyle::dashed_loose()));
                        }
                        if human {
                            pu.points(Points::new(PlotPoints::from(vec![[24_000.0, human_at]])).shape(MarkerShape::Asterisk).radius(7.0_f32).color(RESEARCH));
                            pu.hline(reference(human_at));
                        }
                        None
                    })
                }
                13 | 15 | 16 => {
                    let with: Vec<&(&Arc<Charts>, &Arc<Deep>)> = deeps.iter().filter(|(_, d)| !(match k { 13 => &d.act_half, 15 => &d.refused, _ => &d.recheck }).is_empty()).collect();
                    if with.is_empty() {
                        let why = if k == 16 {
                            "No re-checks logged (rechecks.jsonl) for the runs shown."
                        } else if deeps.is_empty() {
                            no_log
                        } else {
                            "Not in the logs of the runs shown: only a plan search logs its plan steps' ticks and refusals (a run that learns by playing has no plan)."
                        };
                        ui.label(RichText::new(why).color(DIM));
                        continue;
                    }
                    let unit = ["tick in the game", "% of steps refused", "% came out different"][match k { 13 => 0, 15 => 1, _ => 2 }];
                    let mut plot = plot.y_axis_label(unit).include_y(0.0);
                    if k == 13 {
                        plot = plot.include_y(24_000.0);
                    }
                    let human_act = board.human_act;
                    plot.show(&mut ui, |pu| {
                        for (c, d) in &with {
                            let col = run_col(c, [TRAIN, BAD, ACCENT][match k { 13 => 0, 15 => 1, _ => 2 }]);
                            match k {
                                13 => {
                                    pu.line(line(&d.act_half, col));
                                    pu.line(line(&d.act_90, col).style(LineStyle::dashed_loose()));
                                }
                                15 => pu.line(line(&d.refused, col)),
                                _ => {
                                    pu.line(line(&d.recheck, col));
                                    pu.points(Points::new(PlotPoints::from(cut(&d.recheck_diff, to))).radius(3.0_f32).filled(true).color(col));
                                }
                            }
                        }
                        if let (true, 13, Some([h, t])) = (human, k, human_act) {
                            pu.hline(reference(h));
                            pu.hline(reference(t).style(LineStyle::dotted_loose()));
                        }
                        pu.pointer_coordinate()
                    })
                }
                14 => plot.y_axis_label("% of your game").include_y(0.0).show(&mut ui, |pu| {
                    for c in &runs {
                        pu.line(line(&c.best_gold, run_col(c, GOLD)).width(2.5_f32));
                        pu.line(line(&c.best_people, run_col(c, BLUE)).width(2.5_f32).style(LineStyle::dashed_loose()));
                        pu.line(line(&c.avg_gold, run_col(c, GOLD).gamma_multiply(0.7)).width(1.0_f32));
                        pu.line(line(&c.avg_people, run_col(c, BLUE).gamma_multiply(0.7)).width(1.0_f32).style(LineStyle::dashed_loose()));
                    }
                    if human {
                        pu.hline(reference(100.0));
                    }
                    pu.pointer_coordinate()
                }),
                17 => plot.y_axis_label("people (at its peak)").include_y(0.0).show(&mut ui, |pu| {
                    for c in &runs {
                        let col = run_col(c, BLUE);
                        pu.line(line(&c.frontier, col));
                        pu.points(Points::new(PlotPoints::from(cut(&c.frontier_marks, to))).radius(3.0_f32).filled(true).color(col));
                        restarts(pu, c);
                    }
                    if human {
                        pu.hline(reference(HUMAN_PEOPLE));
                    }
                    pu.pointer_coordinate()
                }),
                18 | 19 => {
                    let full: Vec<&Arc<Charts>> = runs.iter().filter(|c| c.archive).collect();
                    if full.is_empty() {
                        ui.label(RichText::new(no_archive).color(DIM));
                        continue;
                    }
                    if k == 18 {
                        let shown: Vec<Arc<Charts>> = full.iter().map(|c| (*c).clone()).collect();
                        plot.y_axis_label(score_axis(&shown, "best score so far")).x_axis_label("kinds of town found").x_axis_formatter(thousands).include_x(0.0).include_y(0.0).show(&mut ui, |pu| {
                            for c in &full {
                                pu.line(Line::new(PlotPoints::from(c.best_by_cells.clone())).color(run_col(c, TRAIN)).width(2.0_f32));
                            }
                            if human {
                                for (y, _) in you_lines(&shown) {
                                    pu.hline(reference(y));
                                }
                            }
                            None
                        })
                    } else {
                        plot.y_axis_label("% of the last 300 games").include_y(0.0).show(&mut ui, |pu| {
                            for c in &full {
                                pu.line(line(&c.new_front, run_col(c, TRAIN)));
                                pu.line(line(&c.new_behind, run_col(c, RESEARCH)).style(LineStyle::dashed_loose()));
                                restarts(pu, c);
                            }
                            pu.pointer_coordinate()
                        })
                    }
                }
                20 => plot.x_axis_label("people at the end").y_axis_label("gold at the end").x_axis_formatter(thousands).include_x(0.0).include_y(0.0).show(&mut ui, |pu| {
                    for c in &runs {
                        pu.points(Points::new(PlotPoints::from(c.end_dots.clone())).radius(1.6_f32).color(run_col(c, GOLD).gamma_multiply(if many { 0.5 } else { 0.6 })));
                    }
                    if human {
                        pu.points(Points::new(PlotPoints::from(vec![[HUMAN_PEOPLE, HUMAN_GOLD]])).shape(MarkerShape::Asterisk).radius(8.0_f32).color(RESEARCH));
                    }
                    None
                }),
                21 => plot.y_axis_label(score_axis(&runs, "score gained")).include_y(0.0).show(&mut ui, |pu| {
                    for c in &runs {
                        pu.line(line(&c.per_1000, run_col(c, TRAIN)));
                        restarts(pu, c);
                    }
                    pu.pointer_coordinate()
                }),
                0 => plot.y_axis_label(score_axis(&runs, "score")).include_y(0.0).show(&mut ui, |pu| {
                    for c in &runs {
                        shade_bursts(pu, c, c.best.0, run_col(c, TRAIN), to);
                    }
                    for c in &runs {
                        pu.points(Points::new(PlotPoints::from(cut(&c.dots, to))).radius(1.2_f32).color(if many { run_col(c, FG).gamma_multiply(0.25) } else { Color32::from_white_alpha(22) }));
                    }
                    for c in &runs {
                        let col = run_col(c, TRAIN);
                        pu.line(line(&c.avg_score, if many { col.gamma_multiply(0.55) } else { BLUE }).width(1.0_f32));
                        pu.line(line(&c.best_line, col));
                        let marks: Vec<[f64; 2]> = c.bests.iter().map(|b| [b.0, b.1]).collect();
                        pu.points(Points::new(PlotPoints::from(cut(&marks, to))).shape(MarkerShape::Diamond).radius(3.5_f32).filled(true).color(col));
                        restarts(pu, c);
                    }
                    if human {
                        for (y, _) in you_lines(&runs) {
                            pu.hline(reference(y));
                        }
                    }
                    pu.pointer_coordinate()
                }),
                1 | 2 => {
                    let (unit, human_at) = if k == 1 { ("gold", HUMAN_GOLD) } else { ("people", HUMAN_PEOPLE) };
                    plot.y_axis_label(unit).include_y(0.0).show(&mut ui, |pu| {
                        for c in &runs {
                            let dots = if k == 1 { &c.gold_dots } else { &c.people_dots };
                            pu.points(Points::new(PlotPoints::from(cut(dots, to))).radius(1.2_f32).color(if many { run_col(c, FG).gamma_multiply(0.25) } else { Color32::from_white_alpha(22) }));
                        }
                        for c in &runs {
                            let col = run_col(c, if k == 1 { GOLD } else { BLUE });
                            let avg: Vec<[f64; 2]> = (if k == 1 { &c.avg_gold } else { &c.avg_people }).iter().map(|p| [p[0], p[1] * human_at / 100.0]).collect();
                            pu.line(line(&avg, col));
                            if k == 1 {
                                let best: Vec<[f64; 2]> = c.best_gold.iter().map(|p| [p[0], p[1] * HUMAN_GOLD / 100.0]).collect();
                                pu.line(line(&best, col).style(LineStyle::dashed_loose()).width(1.5_f32));
                            } else {
                                pu.line(line(&c.top_people, col).style(LineStyle::dashed_loose()).width(1.5_f32));
                            }
                            restarts(pu, c);
                        }
                        if human {
                            pu.hline(reference(human_at));
                        }
                        pu.pointer_coordinate()
                    })
                }
                3 | 4 => plot.y_axis_label("% of your game").include_y(0.0).show(&mut ui, |pu| {
                    for c in &runs {
                        let (g, p) = if k == 3 { (&c.best_gold, &c.best_people) } else { (&c.avg_gold, &c.avg_people) };
                        pu.line(line(g, run_col(c, GOLD)));
                        pu.line(line(p, run_col(c, BLUE)).style(LineStyle::dashed_loose()));
                    }
                    if human {
                        pu.hline(reference(100.0));
                    }
                    pu.pointer_coordinate()
                }),
                5..=7 => {
                    let full: Vec<&Arc<Charts>> = runs.iter().filter(|c| if k == 7 { c.full } else { c.archive }).collect();
                    if full.is_empty() {
                        ui.label(RichText::new(if k == 7 { "Only in a run's progress file (train-NAME.csv); the runs shown have none." } else { no_archive }).color(DIM));
                        continue;
                    }
                    let unit = ["% kept", "kinds of town", "games / min"][k - 5];
                    plot.y_axis_label(unit).include_y(0.0).show(&mut ui, |pu| {
                        for c in &full {
                            let pts = [&c.success, &c.cells_line, &c.speed][k - 5];
                            pu.line(line(pts, run_col(c, [TRAIN, RESEARCH, ACCENT][k - 5])));
                            restarts(pu, c);
                        }
                        pu.pointer_coordinate()
                    })
                }
                _ => {
                    let c = &focus;
                    let rows: Vec<(String, f64, String)> = if k == 8 {
                        c.ops.iter().map(|o| (o.0.clone(), o.1, format!("{:.0}% of {}", o.1, commas(o.2 as i64)))).collect()
                    } else {
                        c.best_ops.iter().map(|o| (o.0.clone(), o.2, format!("+{} in {} best{}", c.scale.fmt(o.2), o.1, if o.1 == 1 { "" } else { "s" }))).collect()
                    };
                    if k == 8 && !c.archive {
                        ui.label(RichText::new(no_archive).color(DIM));
                        continue;
                    }
                    if rows.is_empty() {
                        ui.label(RichText::new(if k == 8 { "Only in a run's progress file (train-NAME.csv)." } else { "No new best with its changes recorded yet (a run that learns by playing makes no changes to plans)." }).color(DIM));
                        continue;
                    }
                    let bars: Vec<Bar> = rows
                        .iter()
                        .rev()
                        .enumerate()
                        .map(|(i, o)| Bar::new(i as f64, o.1).width(0.7).name(&o.2).fill(if o.0.starts_with("aim_") { TRAIN.gamma_multiply(0.75) } else { BLUE.gamma_multiply(0.75) }))
                        .collect();
                    let x_unit = if k == 8 { "kept %".to_string() } else { format!("score gained in new bests ({})", c.scale.label) };
                    plot.x_axis_label(x_unit).include_x(0.0).show_grid([true, false]).show_axes([true, false]).show_x(true).show_y(false).show(&mut ui, |pu| {
                        pu.bar_chart(BarChart::new(bars).horizontal().element_formatter(Box::new(|b, _| format!("{}: {}", b.name, b.value))));
                        for (i, o) in rows.iter().rev().enumerate() {
                            pu.text(egui_plot::Text::new(PlotPoint::new(0.0, i as f64), RichText::new(format!(" {}  ({})", o.0, o.2)).size(12.0).color(Color32::WHITE)).anchor(Align2::LEFT_CENTER));
                        }
                        None
                    })
                }
            };
            if resp.response.hovered() {
                if let Some(p) = resp.inner {
                    if over_games || k == 10 {
                        hover = Some(p.x);
                    }
                    tip(&ui, k, p, &runs, board);
                }
            }
        }
        });
        self.hover = hover;
        if layout_changed {
            self.save_layout();
        }
        // A drag let go anywhere ends.
        if self.drag.is_some() && !ui.ctx().input(|i| i.pointer.any_down()) {
            self.drag = None;
        }
    }
}

/// What the lines of chart `k` are, in their colours: (text, colour, dashed).
fn legend_of(k: usize, runs: &[Arc<Charts>], many: bool, human: bool, board: &Board, ins: Option<&Insights>) -> Vec<(String, Color32, bool)> {
    let mut out = Vec::new();
    if let Some(i) = ins {
        let groups = format!("best 5% ({} games, score {:.1} and up)", commas(i.top_n as i64), i.top_cut);
        match k {
            22 | 27 if i.top_n > 0 => {
                out.push((groups, TRAIN, false));
                out.push((format!("the rest ({} games)", commas(i.rest_n as i64)), BLUE, false));
            }
            23 | 24 => {
                let names = if k == 23 { i.caps.as_ref().map(|c| c.0.clone()) } else { i.popularity.as_ref().map(|c| c.0.clone()) };
                let cols = if k == 23 { vec![BLUE, GOLD, FG, BAD] } else { PALETTE.to_vec() };
                for (j, n) in names.unwrap_or_default().iter().enumerate() {
                    out.push((n.clone(), cols[j % cols.len()], false));
                }
                if i.top_n > 0 {
                    out.push((format!("solid: {groups}; dashed: the rest"), Color32::from_white_alpha(140), false));
                }
            }
            26 => out.push((format!("{} games of {} read; blue: share of all children, green: share of them kept", commas(i.games as i64), ins_name(board, i)), Color32::from_white_alpha(140), false)),
            25 => {
                for (j, (n, pts)) in i.refusals.iter().enumerate() {
                    out.push((format!("{n} {:.1}%", pts.last().map(|p| p[1]).unwrap_or(0.0)), PALETTE[(j + 2) % PALETTE.len()], false));
                }
            }
            _ => {}
        }
    }
    let name = |c: &Charts, what: &str| if many { format!("{} {what}", c.name) } else { what.to_string() };
    for c in runs {
        let col = colour(board, &c.name);
        match k {
            0 => {
                out.push((name(c, "best so far ♦"), if many { col } else { TRAIN }, false));
                out.push((name(c, "average"), if many { col.gamma_multiply(0.55) } else { BLUE }, false));
                if !c.bursts.is_empty() {
                    out.push((name(c, &format!("shaded: bursts ({} of {} new bests)", c.burst_bests.0, c.bests.len())), (if many { col } else { TRAIN }).gamma_multiply(0.6), false));
                }
            }
            1 => {
                out.push((name(c, "average gold"), if many { col } else { GOLD }, false));
                out.push((name(c, "gold of the best"), if many { col } else { GOLD }, true));
            }
            2 => {
                out.push((name(c, "average people"), if many { col } else { BLUE }, false));
                out.push((name(c, "largest of the last 300"), if many { col } else { BLUE }, true));
            }
            3 | 4 => {
                out.push((name(c, "gold %"), if many { col } else { GOLD }, false));
                out.push((name(c, "people %"), if many { col } else { BLUE }, true));
            }
            5 | 6 if c.archive => out.push((c.name.clone(), if many { col } else { [TRAIN, RESEARCH, ACCENT][k - 5] }, false)),
            7 if c.full => out.push((c.name.clone(), if many { col } else { [TRAIN, RESEARCH, ACCENT][k - 5] }, false)),
            10 => {
                out.push((name(c, "best so far ♦"), if many { col } else { TRAIN }, false));
                out.push((name(c, "average"), if many { col.gamma_multiply(0.55) } else { BLUE }, false));
                // Flattening as figures: what the last doublings of games bought.
                let last: Vec<String> = c.doublings.iter().rev().take(3).map(|(g, d)| format!("+{d:.1} to game {}", commas(*g as i64))).collect();
                if !last.is_empty() {
                    out.push((name(c, &format!("each doubling: {}", last.join(", "))), if many { col } else { FG }, false));
                }
            }
            11 | 12 => {
                if let Some(d) = board.deep.get(&c.name) {
                    let solo = if k == 11 { BLUE } else { GOLD };
                    let best = d.best_game.map(|g| format!("best game ({})", commas(g))).unwrap_or_else(|| "best game".into());
                    out.push((name(c, &best), if many { col } else { solo }, false));
                    out.push((name(c, "average of the last 300"), if many { col } else { solo }, true));
                }
            }
            13 => {
                if board.deep.get(&c.name).is_some_and(|d| !d.act_half.is_empty()) {
                    out.push((name(c, "half the steps by"), if many { col } else { TRAIN }, false));
                    out.push((name(c, "90% by"), if many { col } else { TRAIN }, true));
                }
            }
            14 => {
                out.push((name(c, "gold %"), if many { col } else { GOLD }, false));
                out.push((name(c, "people %"), if many { col } else { BLUE }, true));
            }
            15 => {
                if board.deep.get(&c.name).is_some_and(|d| !d.refused.is_empty()) {
                    out.push((c.name.clone(), if many { col } else { BAD }, false));
                }
            }
            16 => {
                if let Some(d) = board.deep.get(&c.name).filter(|d| d.rechecks.0 > 0) {
                    out.push((name(c, &format!("{} of {} re-checks different", d.rechecks.1, d.rechecks.0)), if many { col } else { ACCENT }, false));
                }
            }
            17 => out.push((name(c, &format!("largest town so far: {}", c.frontier.last().map(|p| p[1] as i64).unwrap_or(0))), if many { col } else { BLUE }, false)),
            18 if c.archive => out.push((name(c, &format!("{} at {} kinds", c.scale.fmt(c.best.0), commas(c.cells))), if many { col } else { TRAIN }, false)),
            19 if c.archive => {
                out.push((name(c, "new kind, a record"), if many { col } else { TRAIN }, false));
                out.push((name(c, "new kind, behind"), if many { col } else { RESEARCH }, true));
            }
            20 => out.push((name(c, "● a game"), if many { col } else { GOLD }, false)),
            21 => out.push((name(c, &format!("now +{}", c.scale.fmt(c.per_1000.last().map(|p| p[1]).unwrap_or(0.0)))), if many { col } else { TRAIN }, false)),
            28 if c.archive => {
                out.push((name(c, "best so far ♦ / % kept (last 300)"), if many { col } else { TRAIN }, false));
                out.push((name(c, "% kept, slow average (last 3,000)"), if many { col } else { TRAIN }, true));
                out.push((name(c, &format!("bursts: {:.0}% of games, {} of {} new bests", c.burst_bests.1, c.burst_bests.0, c.bests.len())), (if many { col } else { TRAIN }).gamma_multiply(0.6), false));
            }
            29..=32 => {
                let Some(r) = board.rounds.get(&c.name).filter(|r| !r.is_empty()) else { continue };
                match k {
                    29 => {
                        out.push((name(c, "average"), col, false));
                        out.push((name(c, "middle"), col.gamma_multiply(0.6), false));
                        out.push((name(c, "○ his best play"), col, false));
                        if r.iter().any(|x| x.mean_plain.is_finite()) {
                            out.push((name(c, "··· his plain games (no mood)"), col, false));
                        }
                    }
                    30 => {
                        let last = r.iter().rev().map(|x| x.nothing).find(|v| v.is_finite());
                        out.push((name(c, &last.map(|v| format!("does nothing, last round {:.1}%", 100.0 * v)).unwrap_or_else(|| "does nothing".into())), col, false));
                    }
                    31 => {
                        out.push((name(c, "predictor explains"), col, false));
                        out.push((name(c, "share from curiosity"), col, true));
                    }
                    _ => out.push((name(c, "how undecided"), col, false)),
                }
            }

            _ => {}
        }
    }
    if k == 33 {
        if let Some((oc, recorded, rs)) = openings_run(runs, board) {
            let names = crate::openings::most_played(rs, OPEN_BANDS);
            for (j, n) in names.iter().enumerate() {
                out.push((n.clone(), PALETTE[j % PALETTE.len()], false));
            }
            out.push(("the rest".into(), IDLE, false));
            if !recorded {
                out.push((format!("{}: worked out from its log (it records none)", oc.name), Color32::from_white_alpha(120), false));
            }
        }
    }
    if k == 34 {
        for c in runs {
            if let Some((recorded, rs)) = board.openings.get(&c.name) {
                let last = rs.last().map(|r| r.distinct()).unwrap_or(0);
                out.push((name(c, &format!("openings a round, last {last}{}", if *recorded { "" } else { " (from its log)" })), colour(board, &c.name), false));
            }
        }
    }
    if k == 29 {
        let idles: Vec<(&Arc<Charts>, f64)> = runs.iter().filter_map(|c| Some((c, board.rounds.get(&c.name)?.iter().rev().map(|x| x.idle_score).find(|v| v.is_finite())?))).collect();
        if idles.windows(2).all(|w| w[0].1 == w[1].1) {
            if let Some((_, i)) = idles.first() {
                out.push((format!("does nothing at all ({i:.2})"), IDLE, true));
            }
        } else {
            for (c, i) in idles {
                out.push((format!("{} does nothing at all ({})", c.name, c.scale.fmt(i)), colour(board, &c.name).gamma_multiply(0.7), true));
            }
        }
    }
    if k == 32 && runs.iter().any(|c| board.rounds.get(&c.name).is_some_and(|r| !r.is_empty())) {
        out.push((format!("every action alike, fully random ({ALL_ALIKE:.2})"), IDLE, true));
    }
    // The score charts: each run's own scale (said when they differ), your game where it has one.
    let scored: Vec<Arc<Charts>> = match k {
        18 | 28 => runs.iter().filter(|c| c.archive).cloned().collect(),
        29 => runs.iter().filter(|c| board.rounds.get(&c.name).is_some_and(|r| !r.is_empty())).cloned().collect(),
        _ => runs.to_vec(),
    };
    if [0, 10, 18, 21, 28, 29].contains(&k) {
        if human && k != 21 && k != 28 && k != 29 {
            for (_, t) in you_lines(&scored) {
                out.push((t, RESEARCH, true));
            }
        }
        if let Some(n) = mixed_note(&scored) {
            out.push((n, RESEARCH.gamma_multiply(0.8), false));
        }
    }
    if human {
        match k {
            14 => out.push(("your game = 100%".into(), RESEARCH, true)),
            11 => out.push(("you: 304 people at the end ✱ (no checkpoints in your replay)".into(), RESEARCH, true)),
            12 => out.push(("you: 13,017 gold at the end ✱ (no checkpoints in your replay)".into(), RESEARCH, true)),
            13 => {
                if let Some([h, t]) = board.human_act {
                    out.push((format!("you: half your commands by tick {}, 90% by {}", commas(h as i64), commas(t as i64)), RESEARCH, true));
                }
            }
            17 => out.push(("you: 304 people".into(), RESEARCH, true)),
            20 => out.push(("✱ you: 304 people, 13,017 gold".into(), RESEARCH, false)),
            _ => {}
        }
    }
    if k <= 2 && !runs.is_empty() {
        out.push(("dots: each game".to_string(), Color32::from_white_alpha(90), false));
    }
    if human && (1..=4).contains(&k) {
        let t = match k {
            1 => "you: 13,017 gold".to_string(),
            2 => "you: 304 people".to_string(),
            _ => "your game = 100%".to_string(),
        };
        out.push((t, RESEARCH, true));
    }
    if k <= 2 || (5..=7).contains(&k) {
        if runs.iter().any(|c| !c.restarts.is_empty()) {
            out.push(("run started again".into(), Color32::from_white_alpha(90), true));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(chart: usize, span: usize, tall: bool) -> Tile {
        Tile { chart, span, tall }
    }

    #[test]
    fn tiles_flow_into_rows() {
        // 3 columns of 100: a, a wide one that does not fit after two, a tall one.
        let (r, h) = place(&[t(0, 1, false), t(1, 1, false), t(2, 2, false), t(3, 1, true), t(4, 9, false)], 3, 300.0, 50.0);
        assert_eq!(r[0], Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(100.0, 50.0)));
        assert_eq!(r[1].min, egui::pos2(100.0, 0.0));
        assert_eq!(r[2], Rect::from_min_size(egui::pos2(0.0, 50.0), egui::vec2(200.0, 50.0)));
        assert_eq!(r[3], Rect::from_min_size(egui::pos2(200.0, 50.0), egui::vec2(100.0, 100.0)));
        // Wider than the grid: the whole width, on a row of its own below the tall one.
        assert_eq!(r[4], Rect::from_min_size(egui::pos2(0.0, 150.0), egui::vec2(300.0, 50.0)));
        assert_eq!(h, 200.0);
        assert_eq!(place(&[], 3, 300.0, 50.0).1, 0.0);
    }

    #[test]
    fn the_round_under_the_pointer() {
        let run = |name: &str| Arc::new(Charts { name: name.into(), ..Default::default() });
        let runs = vec![run("econ5"), run("econ4")];
        let mut board = Board::default();
        let rounds: Vec<Round> = [128.0, 256.0, 384.0].iter().enumerate().map(|(i, g)| Round { round: i as i64, games: *g, ..Default::default() }).collect();
        board.rounds.insert("econ5".into(), Arc::new(rounds));
        let at = |x: f64| rounds_at(x, &runs, &board).iter().map(|(c, r)| (c.name.clone(), r.round)).collect::<Vec<_>>();
        // The nearest round of the run that has rounds; the plan search has none.
        assert_eq!(at(250.0), vec![("econ5".to_string(), 1)]);
        assert_eq!(at(330.0), vec![("econ5".to_string(), 2)]);
        assert_eq!(at(0.0), vec![("econ5".to_string(), 0)]);
        // Further than a round's games past the last round: nothing.
        assert!(at(384.0 + 129.0).is_empty());
        assert!(rounds_at(200.0, &runs[1..], &board).is_empty());
    }

    #[test]
    fn the_layout_file() {
        let tiles = vec![t(28, 2, false), t(0, 1, true), t(13, 3, false)];
        assert_eq!(parse_layout(&layout_json(&tiles)), Some(tiles));
        // Broken, old, empty or strange files: the default layout instead (None), never a panic.
        for bad in ["", "not json", "{}", "{\"version\":2,\"tiles\":[[0,1,false]]}", "{\"version\":1,\"tiles\":[]}", "{\"version\":1,\"tiles\":[[999,1,false]]}", "{\"version\":1,\"tiles\":7}"] {
            assert_eq!(parse_layout(bad), None, "{bad}");
        }
        // Unknown charts and repeats are dropped, sizes kept in range.
        assert_eq!(parse_layout("{\"version\":1,\"tiles\":[[5,7,true],[5,1,false],[999,1,false],[6]]}"), Some(vec![t(5, 3, true), t(6, 1, false)]));
        assert!(default_tiles().iter().all(|t| t.chart < CHARTS.len()));
        assert!(ORDER.len() == CHARTS.len() && (0..CHARTS.len()).all(|k| ORDER.contains(&k)));
    }

    #[test]
    fn every_chart_is_in_one_group_and_the_menu_greys_what_has_no_data() {
        let mut all: Vec<usize> = GROUPS.iter().flat_map(|g| g.1.iter().copied()).collect();
        all.sort_unstable();
        assert_eq!(all, (0..CHARTS.len()).collect::<Vec<_>>());
        assert_eq!(GROUP_COLS.iter().map(|c| c.len()).sum::<usize>(), GROUPS.len());
        assert!(SETS.iter().all(|s| s.2.iter().all(|&k| k < CHARTS.len())));
        // A plan search (an archive) and a run that learns by playing (rounds).
        let plan = Arc::new(Charts { name: "econ2".into(), archive: true, full: true, ..Default::default() });
        let learn = Arc::new(Charts { name: "econ5".into(), ..Default::default() });
        let mut board = Board::default();
        board.rounds.insert("econ5".into(), Arc::new(vec![Round { round: 0, games: 256.0, ..Default::default() }]));
        let on = |runs: &[Arc<Charts>], k: usize| has_data(k, runs, &board);
        assert!(on(&[plan.clone()], 0) && on(&[learn.clone()], 0));
        assert!(on(&[plan.clone()], 28) && !on(&[learn.clone()], 28), "bursts: a plan search's");
        assert!(!on(&[plan.clone()], 30) && on(&[learn.clone()], 30), "doing nothing: a learning run's");
        assert!(on(&[plan.clone(), learn.clone()], 28) && on(&[plan, learn], 30), "either run has it");
        assert!(!has_data(0, &[], &board));
    }
}
