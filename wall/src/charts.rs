//! The Training tab: how the search is going, for one run or several side by side, against the
//! human's game (score 100 = 13,017 gold and 304 people).

use std::collections::BTreeSet;
use std::sync::Arc;

use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText};
use egui_plot::{Bar, BarChart, HLine, Legend, Line, LineStyle, Plot, PlotPoints, Points};

use crate::data::commas;
use crate::train::{Board, Charts, HUMAN_GOLD, HUMAN_PEOPLE};
use crate::{DIM, FG, RESEARCH, TRAIN};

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

#[derive(Default)]
pub struct ChartsTab {
    /// The runs shown; None until the first runs are known (then: the two written to last).
    shown: Option<BTreeSet<String>>,
    pub human: bool,
}

/// A run's colour: by its place among all the runs' names, so it stays the same as runs come.
fn colour(board: &Board, name: &str) -> Color32 {
    let mut names: Vec<&str> = board.runs.iter().map(|c| c.name.as_str()).collect();
    names.sort_unstable();
    PALETTE[names.iter().position(|n| *n == name).unwrap_or(0) % PALETTE.len()]
}

impl ChartsTab {
    pub fn new() -> ChartsTab {
        ChartsTab { shown: None, human: true }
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
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::LEFT)));
        let ui = &mut ui;

        // Which runs: a chip each (the colour of its lines), and the human line.
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Runs").color(DIM));
            for c in board.runs.iter() {
                let on = shown.contains(&c.name);
                let col = colour(board, &c.name);
                let text = RichText::new(format!("■ {}{}", c.name, if c.live { " (live)" } else { "" })).color(if on { col } else { DIM });
                let tip = format!("{} games, best {:.2}{}", commas(c.games as i64), c.best.0, if c.full { "" } else { " (from its log: no kept share, kinds of town or speed)" });
                if ui.selectable_label(on, text).on_hover_text(tip).clicked() {
                    if on && shown.len() > 1 {
                        shown.remove(&c.name);
                    } else {
                        shown.insert(c.name.clone());
                    }
                }
            }
            ui.separator();
            ui.checkbox(&mut self.human, "Human line").on_hover_text("Your game: score 100 = 13,017 gold and 304 people");
        });
        ui.add_space(4.0);

        // The figures: one row a run.
        egui::Grid::new("run-figures").spacing([26.0, 2.0]).show(ui, |ui| {
            for h in ["run", "games", "best score (you = 100)", "best town", "since the best", "speed"] {
                ui.label(RichText::new(h).color(DIM).small());
            }
            ui.end_row();
            for c in &runs {
                let col = colour(board, &c.name);
                ui.label(RichText::new(format!("■ {}{}", c.name, if c.live { "  live" } else { "" })).color(col).size(17.0));
                ui.label(RichText::new(commas(c.games as i64)).size(17.0));
                ui.label(RichText::new(format!("{:.2}", c.best.0)).color(if c.best.0 >= 100.0 { RESEARCH } else { FG }).size(17.0).strong());
                ui.label(RichText::new(format!("{} gold, {} people (game {})", commas(c.best.1), c.best.2, commas(c.best.3))).size(15.0));
                ui.label(RichText::new(commas(c.since_best as i64)).size(15.0));
                ui.label(RichText::new(if c.per_min > 0.0 { format!("{:.0} games / min", c.per_min) } else { "-".into() }).size(15.0));
                ui.end_row();
            }
        });
        ui.add_space(6.0);

        // Six charts, three across.
        let grid = Rect::from_min_max(ui.cursor().min, area.max);
        let (cw, ch) = (grid.width() / 3.0, grid.height() / 2.0);
        let full: Vec<&Arc<Charts>> = runs.iter().filter(|c| c.full).collect();
        let focus = full.first().copied().unwrap_or(&runs[0]);
        let titles = [
            ("Score", "Every game is a dot (of the first run). The top lines are the best so far; the thin ones the average of the last 300."),
            ("The best town", "Gold and people of the best plan so far, as a share of your game (100 = yours). Gold solid, people dashed."),
            ("A typical game", "Average gold and people of the last 300 games (share of your game). Gold solid, people dashed."),
            ("Games that found something", "Share of the last 300 games that the archive kept: a new kind of town, or a better one of its kind."),
            ("Kinds of town found", "Different kinds of town in the archive. Flat means nothing new is turning up."),
            ("What works", "For each kind of change: the share of games using it that were kept (last 3,000 games). 'aim_' ones are aimed at a readout."),
        ];
        let human = self.human;
        for (i, (title, about)) in titles.iter().enumerate() {
            let cell = Rect::from_min_size(grid.min + egui::vec2((i % 3) as f32 * cw, (i / 3) as f32 * ch), egui::vec2(cw, ch)).shrink(6.0);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(cell).layout(egui::Layout::top_down(egui::Align::LEFT)));
            let t = if i == 5 && many { format!("{title} ({})", focus.name) } else { title.to_string() };
            ui.label(RichText::new(t).strong().size(16.0));
            ui.add(egui::Label::new(RichText::new(*about).color(DIM).size(12.0)).wrap());
            let plot = Plot::new(("chart", i)).height(ui.available_height()).allow_scroll(false).allow_boxed_zoom(true).show_background(false).legend(Legend::default().text_style(egui::TextStyle::Small));
            let line = |pts: &Vec<[f64; 2]>, name: String, c: Color32| Line::new(PlotPoints::from(pts.clone())).name(name).color(c).width(2.0_f32);
            let reference = |name: &str| HLine::new(100.0).name(name.to_string()).color(RESEARCH.gamma_multiply(0.8)).style(LineStyle::dashed_loose()).width(1.5_f32);
            let label = |c: &Charts, what: &str| if many { format!("{} {what}", c.name) } else { what.to_string() };
            match i {
                0 => {
                    plot.x_axis_label("game").include_y(0.0).show(&mut ui, |pu| {
                        pu.points(Points::new(PlotPoints::from(runs[0].dots.clone())).radius(1.2_f32).color(Color32::from_white_alpha(40)).name(label(&runs[0], "each game")));
                        for c in &runs {
                            let col = if many { colour(board, &c.name) } else { TRAIN };
                            pu.line(line(&c.avg_score, label(c, "average"), if many { col.gamma_multiply(0.6) } else { BLUE }).width(1.0_f32));
                            pu.line(line(&c.best_line, label(c, "best so far"), col));
                        }
                        if human {
                            pu.hline(reference("human = 100"));
                        }
                    });
                }
                1 | 2 => {
                    plot.legend(Legend::default().position(egui_plot::Corner::RightBottom).text_style(egui::TextStyle::Small)).x_axis_label("game").include_y(0.0).show(&mut ui, |pu| {
                        for c in &runs {
                            let (g, p) = if i == 1 { (&c.best_gold, &c.best_people) } else { (&c.avg_gold, &c.avg_people) };
                            let (gc, pc) = if many { (colour(board, &c.name), colour(board, &c.name)) } else { (GOLD, BLUE) };
                            pu.line(line(g, label(c, "gold %"), gc));
                            pu.line(line(p, label(c, "people %"), pc).style(LineStyle::dashed_loose()));
                            if i == 2 && !many {
                                pu.line(line(&c.top_people.iter().map(|p| [p[0], 100.0 * p[1] / HUMAN_PEOPLE]).collect(), "largest town %".into(), TRAIN).width(1.0_f32));
                            }
                        }
                        if human {
                            pu.hline(reference(&format!("human = 100 ({} gold, {} people)", commas(HUMAN_GOLD as i64), HUMAN_PEOPLE)));
                        }
                    });
                }
                3 | 4 => {
                    if full.is_empty() {
                        ui.label(RichText::new("Only in a run's progress file (train-NAME.csv); the runs shown have none.").color(DIM));
                        continue;
                    }
                    plot.x_axis_label("game").include_y(0.0).show(&mut ui, |pu| {
                        for c in &full {
                            let col = if many { colour(board, &c.name) } else if i == 3 { TRAIN } else { RESEARCH };
                            let pts = if i == 3 { &c.success } else { &c.cells_line };
                            pu.line(line(pts, label(c, if i == 3 { "kept %" } else { "kinds of town" }), col));
                        }
                    });
                }
                _ => {
                    let c = focus;
                    if !c.full || c.ops.is_empty() {
                        ui.label(RichText::new("Only in a run's progress file (train-NAME.csv).").color(DIM));
                        continue;
                    }
                    let names: Vec<String> = c.ops.iter().rev().map(|o| format!("{} ({})", o.0, o.2)).collect();
                    let bars: Vec<Bar> = c
                        .ops
                        .iter()
                        .rev()
                        .enumerate()
                        .map(|(k, o)| Bar::new(k as f64, o.1).width(0.7).fill(if o.0.starts_with("aim_") { TRAIN.gamma_multiply(0.8) } else { BLUE.gamma_multiply(0.8) }))
                        .collect();
                    plot.x_axis_label("kept %").include_x(0.0).show_grid([true, false]).show_axes([true, false]).show_x(false).show_y(false).show(&mut ui, |pu| {
                        pu.bar_chart(BarChart::new(bars).horizontal());
                        for (k, name) in names.iter().enumerate() {
                            pu.text(egui_plot::Text::new(egui_plot::PlotPoint::new(0.15, k as f64), RichText::new(name).size(12.0).color(Color32::WHITE)).anchor(Align2::LEFT_CENTER));
                        }
                    });
                }
            }
        }
    }
}
