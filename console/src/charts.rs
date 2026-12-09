//! The Training tab: how the search is going, for one run or several side by side, against the
//! human's game (score 100 = 13,017 gold and 304 people).
//!
//! Every chart shows all of its data until you zoom (Ctrl+wheel, or a box dragged with the right
//! button); the charts over games share their x axis and cursor, so zooming one zooms them all,
//! and a read-out above them gives each shown run's game under the cursor in figures. Double-click
//! a chart or press "Whole runs" to see everything again. A chart's title makes it the only one.

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText};
use egui_plot::{Bar, BarChart, GridMark, HLine, Line, LineStyle, MarkerShape, Plot, PlotPoint, PlotPoints, Points, VLine};

use crate::data::commas;
use crate::train::{Board, Charts, Rec, HUMAN_GOLD, HUMAN_PEOPLE};
use crate::{ACCENT, DIM, FG, PANEL, RESEARCH, TRAIN};

const PALETTE: [Color32; 6] = [
    Color32::from_rgb(0x7e, 0xe0, 0x8a),
    Color32::from_rgb(0x6a, 0xa8, 0xff),
    Color32::from_rgb(0xff, 0x7e, 0xb6),
    Color32::from_rgb(0x5f, 0xd4, 0xd0),
    Color32::from_rgb(0xb7, 0x9c, 0xff),
    Color32::from_rgb(0xf2, 0x9e, 0x6b),
];
const GOLD: Color32 = Color32::from_rgb(0xf2, 0xc1, 0x4e);
const BLUE: Color32 = Color32::from_rgb(0x6a, 0xa8, 0xff);

/// The charts there are: (title, what it shows, over games: shares the x axis).
const CHARTS: [(&str, &str, bool); 10] = [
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
];
const DEFAULT: [usize; 6] = [0, 1, 2, 5, 6, 7];

pub struct ChartsTab {
    /// The runs shown; None until the first runs are known (then: the two written to last).
    shown: Option<BTreeSet<String>>,
    pub human: bool,
    charts: BTreeSet<usize>,
    /// One chart large.
    only: Option<usize>,
    /// Only the games of the newest shown run (the others cut to its length).
    newest_range: bool,
    /// Bumped to show every chart whole again.
    fit: u32,
    /// The game under the cursor (on any chart over games).
    hover: Option<f64>,
}

/// A run's colour: by its place in the list (the run written to last first: green, then blue...),
/// so the two runs compared most are the two most different colours.
fn colour(board: &Board, name: &str) -> Color32 {
    PALETTE[board.runs.iter().position(|c| c.name == name).unwrap_or(0) % PALETTE.len()]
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

fn readout(c: &Charts, r: &Rec) -> String {
    let got = match r.got {
        2 => "  kept: a new kind of town",
        1 => "  kept: better than its kind",
        0 => "  not kept",
        _ => "",
    };
    let cells = if r.cells > 0.0 { format!("  {} kinds of town", commas(r.cells as i64)) } else { String::new() };
    let when = clock(r.time);
    format!(
        "{} game {}: score {:.2}  {} gold  {} people (largest {}){got}{cells}{}{}",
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
        ChartsTab { shown: None, human: true, charts: DEFAULT.into_iter().collect(), only: None, newest_range: false, fit: 0, hover: None }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, board: &Arc<Board>) {
        let area = ui.available_rect_before_wrap().shrink(10.0);
        if board.runs.is_empty() {
            ui.painter().text(area.center(), Align2::CENTER_CENTER, "No training run has written its progress yet.", FontId::proportional(18.0), DIM);
            return;
        }
        let shown = self.shown.get_or_insert_with(|| board.runs.iter().take(2).map(|c| c.name.clone()).collect());
        if !board.runs.iter().any(|c| shown.contains(&c.name)) {
            shown.insert(board.runs[0].name.clone());
        }
        let runs: Vec<Arc<Charts>> = board.runs.iter().filter(|c| shown.contains(&c.name)).cloned().collect();
        let many = runs.len() > 1;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::LEFT)));
        let ui = &mut child;

        // Which runs (a chip each, in the colour of its lines), the range, the human line.
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Runs").color(DIM));
            for c in board.runs.iter() {
                let on = shown.contains(&c.name);
                let col = colour(board, &c.name);
                let text = RichText::new(format!("■ {}{}  {}", c.name, if c.live { " live" } else { "" }, commas(c.games as i64))).color(if on { Color32::WHITE } else { col.gamma_multiply(0.7) });
                let tip = format!("{} games, best {:.2}{}. Click to show or hide.", commas(c.games as i64), c.best.0, if c.full { "" } else { " (from its log: no kept share, kinds of town or speed)" });
                let r = ui.add(egui::SelectableLabel::new(on, text)).on_hover_text(tip);
                if on {
                    ui.painter().rect_stroke(r.rect, 4.0, egui::Stroke::new(1.5_f32, col));
                }
                if r.clicked() {
                    if on && shown.len() > 1 {
                        shown.remove(&c.name);
                    } else {
                        shown.insert(c.name.clone());
                    }
                }
            }
            ui.separator();
            ui.checkbox(&mut self.human, "Human line").on_hover_text("Your game: score 100 = 13,017 gold and 304 people");
            if many {
                ui.checkbox(&mut self.newest_range, "Only as far as the newest run").on_hover_text("Cut the other runs to the newest run's games, so a young run is not squeezed against an old one");
            }
            if ui.button("Whole runs").on_hover_text("Every chart shows all of its data again (also: double-click a chart)").clicked() {
                self.fit += 1;
            }
        });
        // Which charts.
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Charts").color(DIM));
            for (k, (title, _, _)) in CHARTS.iter().enumerate() {
                let on = self.charts.contains(&k);
                if ui.selectable_label(on, RichText::new(*title).small()).clicked() {
                    if on && self.charts.len() > 1 {
                        self.charts.remove(&k);
                    } else {
                        self.charts.insert(k);
                    }
                    self.only = None;
                }
            }
            if self.only.is_some() && ui.button("◀ All charts").clicked() {
                self.only = None;
            }
        });
        ui.add_space(2.0);

        // The figures: one row a run.
        egui::Grid::new("run-figures").spacing([26.0, 1.0]).show(ui, |ui| {
            for h in ["run", "games", "best score (you = 100)", "best town", "since the best", "speed", "kinds of town"] {
                ui.label(RichText::new(h).color(DIM).small());
            }
            ui.end_row();
            for c in &runs {
                let col = colour(board, &c.name);
                ui.label(RichText::new(format!("■ {}{}", c.name, if c.live { "  live" } else { "" })).color(col).size(16.0));
                ui.label(RichText::new(commas(c.games as i64)).size(16.0));
                ui.label(RichText::new(format!("{:.2}", c.best.0)).color(if c.best.0 >= 100.0 { RESEARCH } else { FG }).size(16.0).strong());
                ui.label(format!("{} gold, {} people (game {})", commas(c.best.1), c.best.2, commas(c.best.3)));
                ui.label(commas(c.since_best as i64));
                ui.label(if c.per_min > 0.0 { format!("{:.0} games / min", c.per_min) } else { "-".into() });
                ui.label(if c.full { commas(c.cells) } else { "-".into() });
                ui.end_row();
            }
        });
        // The read-out: each shown run's game under the cursor.
        let lines: Vec<(String, Color32)> = match self.hover {
            Some(x) => runs.iter().filter_map(|c| c.at(x).filter(|r| (r.id - x).abs() < 0.02 * c.games.max(50) as f64).map(|r| (readout(c, r), colour(board, &c.name)))).collect(),
            None => Vec::new(),
        };
        egui::Frame::none().fill(PANEL).rounding(4.0).inner_margin(egui::Margin::symmetric(8.0, 4.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(if many { 38.0 } else { 20.0 });
            if lines.is_empty() {
                ui.label(RichText::new("Point at a chart for the game there in figures.  Drag: move · Ctrl+wheel or a right-button box: zoom (the charts over games follow) · double-click: whole again").color(DIM).small());
            }
            for (t, c) in &lines {
                ui.label(RichText::new(t).color(*c).small());
            }
        });
        ui.add_space(4.0);

        // The charts, as large as the room allows.
        let list: Vec<usize> = match self.only {
            Some(k) => vec![k],
            None => self.charts.iter().copied().collect(),
        };
        let room = Rect::from_min_max(ui.cursor().min, area.max);
        let n = list.len().max(1);
        let cols = if n == 1 { 1 } else if room.width() >= 1250.0 && n >= 3 { 3 } else if n == 4 || room.width() < 1250.0 { 2 } else { 3 };
        let cols = cols.min(n);
        let rows = n.div_ceil(cols);
        // A chart is never squeezed below a readable height: the charts scroll instead.
        let (cw, ch) = (room.width() / cols as f32, (room.height() / rows as f32).max(290.0));
        let roomy = ch >= 330.0;
        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(room.height());
        let mut hover = None;
        let mut scroll_ui = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::top_down(egui::Align::LEFT)));
        scroll = scroll.id_salt("charts-scroll");
        scroll.show(&mut scroll_ui, |ui| {
        let (grid, _) = ui.allocate_exact_size(egui::vec2(room.width() - 4.0, rows as f32 * ch), egui::Sense::hover());
        let newest = runs.iter().filter(|c| c.live).map(|c| c.games as f64).next().or_else(|| runs.iter().map(|c| c.games as f64).reduce(f64::min));
        let to = if self.newest_range && many { newest.map(|g| g + 1.0) } else { None };
        let focus = runs.iter().find(|c| c.full).unwrap_or(&runs[0]).clone();
        for (slot, &k) in list.iter().enumerate() {
            let cell = Rect::from_min_size(grid.min + egui::vec2((slot % cols) as f32 * cw, (slot / cols) as f32 * ch), egui::vec2(cw, ch)).shrink(6.0);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(cell).layout(egui::Layout::top_down(egui::Align::LEFT)));
            let (title, about, over_games) = CHARTS[k];
            let title = if !over_games && many { format!("{title} ({})", focus.name) } else { title.to_string() };
            ui.horizontal(|ui| {
                let r = ui.add(egui::Label::new(RichText::new(&title).strong().size(16.0)).selectable(false).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
                let r = r.on_hover_text(format!("{about}\n\n{}", if self.only.is_some() { "Click: back to all the charts" } else { "Click: only this chart, large" }));
                if r.clicked() {
                    self.only = if self.only.is_some() { None } else { Some(k) };
                }
                ui.label(RichText::new(if self.only.is_some() { "◀" } else { "⛶" }).color(DIM));
            });
            if roomy {
                ui.add(egui::Label::new(RichText::new(about).color(DIM).size(12.0)).wrap());
            }
            // A legend of our own, above the plot: it never covers the lines.
            let legend = legend_of(k, &runs, many, self.human, board);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for (text, c, dashed) in &legend {
                    ui.label(RichText::new(format!("{} {text}", if *dashed { "- -" } else { "——" })).color(*c).small());
                }
            });
            let h = ui.available_height().max(60.0);
            let id = ("chart", k, self.fit);
            let mut plot = Plot::new(id).height(h).show_background(false).allow_scroll(false).allow_boxed_zoom(true).allow_double_click_reset(true).y_axis_formatter(thousands).y_axis_min_width(40.0);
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
            let resp = match k {
                0 => plot.y_axis_label("score (you = 100)").include_y(0.0).show(&mut ui, |pu| {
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
                        pu.hline(reference(100.0));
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
                    let full: Vec<&Arc<Charts>> = runs.iter().filter(|c| c.full).collect();
                    if full.is_empty() {
                        ui.label(RichText::new("Only in a run's progress file (train-NAME.csv); the runs shown have none.").color(DIM));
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
                        c.best_ops.iter().map(|o| (o.0.clone(), o.2, format!("+{:.2} in {} best{}", o.2, o.1, if o.1 == 1 { "" } else { "s" }))).collect()
                    };
                    if rows.is_empty() {
                        ui.label(RichText::new(if k == 8 { "Only in a run's progress file (train-NAME.csv)." } else { "No new best with its changes recorded yet." }).color(DIM));
                        continue;
                    }
                    let bars: Vec<Bar> = rows
                        .iter()
                        .rev()
                        .enumerate()
                        .map(|(i, o)| Bar::new(i as f64, o.1).width(0.7).name(&o.2).fill(if o.0.starts_with("aim_") { TRAIN.gamma_multiply(0.75) } else { BLUE.gamma_multiply(0.75) }))
                        .collect();
                    let x_unit = if k == 8 { "kept %" } else { "score gained in new bests" };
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
                    hover = Some(p.x);
                }
            }
        }
        });
        self.hover = hover;
    }
}

/// What the lines of chart `k` are, in their colours: (text, colour, dashed).
fn legend_of(k: usize, runs: &[Arc<Charts>], many: bool, human: bool, board: &Board) -> Vec<(String, Color32, bool)> {
    let mut out = Vec::new();
    let name = |c: &Charts, what: &str| if many { format!("{} {what}", c.name) } else { what.to_string() };
    for c in runs {
        let col = colour(board, &c.name);
        match k {
            0 => {
                out.push((name(c, "best so far ♦"), if many { col } else { TRAIN }, false));
                out.push((name(c, "average"), if many { col.gamma_multiply(0.55) } else { BLUE }, false));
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
            5..=7 if c.full => out.push((c.name.clone(), if many { col } else { [TRAIN, RESEARCH, ACCENT][k - 5] }, false)),
            _ => {}
        }
    }
    if k <= 2 && !runs.is_empty() {
        out.push(("dots: each game".to_string(), Color32::from_white_alpha(90), false));
    }
    if human && k <= 4 {
        let t = match k {
            1 => "you: 13,017 gold".to_string(),
            2 => "you: 304 people".to_string(),
            _ => "you = 100".to_string(),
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
