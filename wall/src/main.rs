//! shc-wall: every Stronghold Crusader game window live in one window, and the replays.
//!
//! The pictures are DWM thumbnails: Windows draws each game's own window into a rectangle of the
//! wall, at the screen's rate, with no capturing and no cost to the games. Clicks never reach a
//! game. The games sit right behind the wall (a layered window, which Windows does not count as
//! covering them, so they keep drawing). Everything slow (the manager, the replay files) happens
//! off the interface thread.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod data;
mod man;
mod train;
mod win;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use data::{commas, Cam, Handle, Replay, Shared};

const BG: Color32 = Color32::from_rgb(0x12, 0x14, 0x18);
const PANEL: Color32 = Color32::from_rgb(0x1a, 0x1d, 0x23);
const FG: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
const DIM: Color32 = Color32::from_rgb(0x8a, 0x8f, 0x98);
const ACCENT: Color32 = Color32::from_rgb(0x4a, 0x7d, 0xf0);
const TRAIN: Color32 = Color32::from_rgb(0x7e, 0xe0, 0x8a);
const RESEARCH: Color32 = Color32::from_rgb(0xff, 0xc8, 0x61);
const HEAD: f32 = 40.0;
const STRIP: f32 = 170.0;

#[derive(PartialEq, Clone, Copy)]
enum Sort {
    Score,
    Gold,
    People,
    Progress,
    Window,
}

#[derive(PartialEq, Clone, Copy)]
enum Order {
    Newest,
    Score,
    People,
    Gold,
}

struct Shown {
    hwnd: win::HWND,
    thumb: win::Thumb,
    placed: Option<win::RECT>,
}

struct Wall {
    shared: Handle,
    edge_off: Arc<AtomicBool>,
    hwnd: win::HWND,
    shown: HashMap<u32, Shown>,
    home: HashMap<win::HWND, (i32, i32)>,
    tucked_at: Option<win::RECT>,
    last_scan: Instant,
    hide: bool,
    per: usize,
    page: usize,
    sort: Sort,
    order: Vec<u32>,
    last_sort: Instant,
    big: Option<u32>,
    // replays
    panel: bool,
    query: String,
    kind: &'static str,
    by: Order,
    chosen: Option<String>,
    speed: i64,
    /// `--play`: start the newest replay once the list is read (for testing the Play button's path).
    autoplay: bool,
    /// The training charts are shown, not the cameras.
    training: bool,
    charts: train::Handle,
}

fn group(role: Option<&String>) -> u8 {
    match role.map(String::as_str) {
        Some(r) if r.starts_with("training") => 0,
        Some(r) if r.starts_with("research") => 1,
        _ => 2,
    }
}

impl Wall {
    fn new(cc: &eframe::CreationContext<'_>) -> Wall {
        let mut v = egui::Visuals::dark();
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = BG;
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        v.override_text_color = Some(FG);
        cc.egui_ctx.set_visuals(v);
        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        for (_, f) in style.text_styles.iter_mut() {
            f.size = (f.size * 1.12).round();
        }
        cc.egui_ctx.set_style(style);

        let shared: Handle = Arc::new(Mutex::new(Shared::default()));
        let edge_off = Arc::new(AtomicBool::new(true));
        let ctx = cc.egui_ctx.clone();
        data::poll(shared.clone(), edge_off.clone(), move || ctx.request_repaint());
        let charts: train::Handle = Arc::new(Mutex::new(Arc::new(train::Charts::default())));
        let ctx = cc.egui_ctx.clone();
        train::poll(charts.clone(), move || ctx.request_repaint());
        Wall {
            training: std::env::args().any(|a| a == "--training"),
            charts,
            shared,
            edge_off,
            hwnd: 0,
            shown: HashMap::new(),
            home: HashMap::new(),
            tucked_at: None,
            last_scan: Instant::now() - Duration::from_secs(10),
            hide: !std::env::args().any(|a| a == "--no-hide"),
            per: 0,
            page: 0,
            sort: Sort::Window,
            order: Vec::new(),
            last_sort: Instant::now() - Duration::from_secs(10),
            big: None,
            panel: true,
            query: String::new(),
            kind: "all",
            by: Order::Newest,
            chosen: None,
            speed: 300,
            autoplay: std::env::args().any(|a| a == "--play"),
        }
    }

    /// Which game windows exist: a live picture for each (not for a replay's own window), and
    /// the games kept right behind the wall.
    fn scan(&mut self, roles: &HashMap<u32, String>, replay_pid: Option<u32>) {
        let away = |pid: u32| replay_pid == Some(pid) || roles.get(&pid).is_some_and(|r| r.starts_with("replay"));
        let now: Vec<(u32, win::HWND)> = win::game_windows().into_iter().filter(|&(p, _)| !away(p)).collect();
        let gone: Vec<u32> = self.shown.iter().filter(|(p, s)| !now.contains(&(**p, s.hwnd))).map(|(p, _)| *p).collect();
        for pid in gone {
            if let Some(s) = self.shown.remove(&pid) {
                self.bring_back(s.hwnd); // a replay's window, or one that closed
            }
        }
        let mut fresh = false;
        for (pid, hwnd) in now {
            if !self.shown.contains_key(&pid) {
                if let Some(thumb) = win::Thumb::new(self.hwnd, hwnd) {
                    thumb.place(None);
                    self.shown.insert(pid, Shown { hwnd, thumb, placed: None });
                    fresh = true;
                }
            }
        }
        let at = win::window_rect(self.hwnd);
        if self.hide && (fresh || self.tucked_at != Some(at)) {
            for s in self.shown.values() {
                if win::minimised(s.hwnd) {
                    continue;
                }
                let r = win::window_rect(s.hwnd);
                self.home.entry(s.hwnd).or_insert((r.left, r.top));
                win::tuck(s.hwnd, self.hwnd, at.left + 8, at.top + 8);
            }
            self.tucked_at = Some(at);
        }
        self.order.retain(|p| self.shown.contains_key(p));
        let mut new: Vec<u32> = self.shown.keys().copied().filter(|p| !self.order.contains(p)).collect();
        new.sort_unstable();
        self.order.extend(new);
    }

    fn bring_back(&mut self, hwnd: win::HWND) {
        if let Some((x, y)) = self.home.remove(&hwnd) {
            if win::alive(hwnd) {
                win::tuck(hwnd, 1, x, y);
            }
        }
    }

    fn set_hide(&mut self) {
        if self.hide {
            self.tucked_at = None; // tucked on the next scan
            self.last_scan = Instant::now() - Duration::from_secs(10);
        } else {
            for hwnd in self.home.keys().copied().collect::<Vec<_>>() {
                self.bring_back(hwnd);
            }
        }
    }

    fn resort(&mut self, cams: &HashMap<u32, Cam>, roles: &HashMap<u32, String>) {
        let key = |p: &u32| -> f64 {
            let c = cams.get(p);
            let playing = c.is_some_and(|c| c.playing);
            match (self.sort, c) {
                (Sort::Window, _) => -(*p as f64),
                (_, Some(c)) if playing => match self.sort {
                    Sort::Score => c.score,
                    Sort::Gold => c.gold as f64,
                    Sort::People => c.people as f64,
                    _ => c.tick as f64,
                },
                _ => -1.0,
            }
        };
        self.order.sort_by(|a, b| (group(roles.get(a)), -key(a)).partial_cmp(&(group(roles.get(b)), -key(b))).unwrap_or(std::cmp::Ordering::Equal));
    }

    fn pages(&self) -> usize {
        if self.per == 0 { 1 } else { self.order.len().div_ceil(self.per).max(1) }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, s: &Shared) {
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            if ui.selectable_label(self.panel, "☰ Replays").on_hover_text("Show or hide the replay list").clicked() {
                self.panel = !self.panel;
            }
            ui.separator();
            if ui.selectable_label(!self.training, "Cameras").clicked() {
                self.training = false;
            }
            if ui.selectable_label(self.training, "Training").on_hover_text("Charts of how the search is going").clicked() {
                self.training = true;
            }
            ui.separator();
            if self.training {
                self.right_stats(ui, s);
                return;
            }
            ui.label(RichText::new("Show").color(DIM));
            for (text, n) in [("All", 0usize), ("1", 1), ("2", 2), ("3", 3), ("4", 4), ("6", 6)] {
                if ui.selectable_label(self.per == n && self.big.is_none(), text).clicked() {
                    self.per = n;
                    self.page = 0;
                    self.big = None;
                }
            }
            if self.per > 0 && self.big.is_none() {
                let pages = self.pages();
                if ui.button("◀").clicked() {
                    self.page = (self.page + pages - 1) % pages;
                }
                ui.label(format!("{} / {}", self.page + 1, pages));
                if ui.button("▶").clicked() {
                    self.page = (self.page + 1) % pages;
                }
            }
            ui.separator();
            ui.label(RichText::new("Sort").color(DIM));
            for (text, v) in [("Score", Sort::Score), ("Gold", Sort::Gold), ("People", Sort::People), ("Progress", Sort::Progress), ("Window", Sort::Window)] {
                if ui.selectable_label(self.sort == v, text).clicked() {
                    self.sort = v;
                    self.last_sort = Instant::now() - Duration::from_secs(10);
                }
            }
            ui.separator();
            if ui.checkbox(&mut self.hide, "Games behind the wall").on_hover_text("Keep the game windows right behind this window. Untick to get them back on the desktop.").changed() {
                self.set_hide();
            }
            let mut edge = self.edge_off.load(Ordering::Relaxed);
            if ui.checkbox(&mut edge, "No edge scrolling").on_hover_text("Stop the games scrolling their map when the mouse is near a window edge.").changed() {
                self.edge_off.store(edge, Ordering::Relaxed);
            }
            self.right_stats(ui, s);
        });
    }

    /// At the right of the top bar: the training run in figures, and the game windows.
    fn right_stats(&self, ui: &mut egui::Ui, s: &Shared) {
        let c: Arc<train::Charts> = self.charts.lock().unwrap().clone();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(6.0);
            let playing = s.cams.values().filter(|c| c.playing).count();
            let text = if s.manager_up { format!("{} windows, {} playing", self.shown.len(), playing) } else { "the game manager is not running".to_string() };
            ui.label(RichText::new(text).color(if s.manager_up { DIM } else { RESEARCH }));
            if c.games > 0 {
                ui.separator();
                let mut figure = |label: &str, value: String, colour: Color32| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(label).color(DIM));
                    ui.label(RichText::new(value).color(colour).strong());
                };
                // Right to left: the last one written is the leftmost.
                if c.live && c.per_min > 0.0 {
                    figure("/ min", format!("{:.0}", c.per_min), FG);
                }
                figure("since best", commas(c.since_best as i64), FG);
                figure("best", format!("{:.2}", c.best.0), TRAIN);
                figure("games", commas(c.games as i64), FG);
                ui.label(RichText::new(format!("{}{}", c.name, if c.live { "" } else { " (stopped)" })).color(if c.live { TRAIN } else { DIM }));
            }
        });
    }

    fn replay_panel(&mut self, ui: &mut egui::Ui, s: &Shared, ctx: &egui::Context) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.heading("Replays");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{} files", s.replays.len())).color(DIM));
            });
        });
        ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Search: game number, 'most gold', 'bread'...").desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            for (text, k) in [("All", "all"), ("Records", "record"), ("Latest best", "best"), ("Yours", "human")] {
                if ui.selectable_label(self.kind == k, text).clicked() {
                    self.kind = k;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Order").color(DIM));
            for (text, v) in [("Newest", Order::Newest), ("Score", Order::Score), ("People", Order::People), ("Gold", Order::Gold)] {
                if ui.selectable_label(self.by == v, text).clicked() {
                    self.by = v;
                }
            }
        });
        let q = self.query.to_lowercase();
        let mut list: Vec<&Replay> = s
            .replays
            .iter()
            .filter(|r| self.kind == "all" || r.kind == self.kind)
            .filter(|r| q.is_empty() || r.title.to_lowercase().contains(&q) || r.file.to_lowercase().contains(&q))
            .collect();
        match self.by {
            Order::Newest => list.sort_by(|a, b| b.modified.cmp(&a.modified)),
            Order::Score => list.sort_by(|a, b| b.score.total_cmp(&a.score)),
            Order::People => list.sort_by(|a, b| b.people.cmp(&a.people)),
            Order::Gold => list.sort_by(|a, b| b.gold.cmp(&a.gold)),
        }
        if self.chosen.as_ref().is_none_or(|c| !list.iter().any(|r| &r.file == c)) {
            self.chosen = list.first().map(|r| r.file.clone());
        }
        let chosen = list.iter().find(|r| Some(&r.file) == self.chosen.as_ref()).map(|r| (*r).clone());

        // Play: at the bottom, always in view.
        let mut play: Option<Replay> = None;
        egui::TopBottomPanel::bottom("play").frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(0.0, 8.0))).show_inside(ui, |ui| {
            if let Some(r) = &chosen {
                ui.label(RichText::new(&r.title).strong());
                ui.label(RichText::new(format!("score {:.2}   {} gold   {} people", r.score, commas(r.gold), r.people)).color(DIM));
            } else {
                ui.label(RichText::new("No replay matches.").color(DIM));
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("Speed").color(DIM));
                for v in [50, 90, 200, 300, 400, 500, 1000] {
                    if ui.selectable_label(self.speed == v, v.to_string()).clicked() {
                        self.speed = v;
                    }
                }
                ui.add(egui::DragValue::new(&mut self.speed).range(20..=100_000).speed(5.0));
            });
            ui.horizontal(|ui| {
                let can = chosen.is_some() && !s.busy && s.manager_up;
                let b = egui::Button::new(RichText::new(if s.busy { "  Starting...  " } else { "  ▶  Play  " }).strong().color(Color32::WHITE)).fill(ACCENT);
                if ui.add_enabled(can, b).on_hover_text("Opens a game window of its own and plays the replay there").clicked() {
                    play = chosen.clone();
                }
                if ui.add_enabled(s.replay_pid.is_some() && !s.busy, egui::Button::new("  ■  Stop  ")).on_hover_text("Closes the replay's window").clicked() {
                    data::stop(self.shared.clone(), wake(ctx));
                }
            });
            if !s.replay_note.is_empty() {
                ui.label(RichText::new(&s.replay_note).color(DIM).small());
            }
        });

        ui.separator();
        let row = 44.0;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, row, list.len(), |ui, range| {
            for r in &list[range] {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row), Sense::click());
                let on = Some(&r.file) == self.chosen.as_ref();
                let p = ui.painter_at(rect);
                if on {
                    p.rect_filled(rect.shrink2(egui::vec2(0.0, 1.0)), 5.0, ACCENT.gamma_multiply(0.55));
                } else if resp.hovered() {
                    p.rect_filled(rect.shrink2(egui::vec2(0.0, 1.0)), 5.0, Color32::from_white_alpha(12));
                }
                let colour = match r.kind {
                    "best" => TRAIN,
                    "human" => RESEARCH,
                    _ => FG,
                };
                p.text(rect.left_top() + egui::vec2(8.0, 4.0), Align2::LEFT_TOP, format!("{:.2}", r.score), FontId::proportional(16.0), colour);
                p.text(rect.left_top() + egui::vec2(72.0, 5.0), Align2::LEFT_TOP, short(&r.title), FontId::proportional(14.0), FG);
                p.text(
                    rect.left_top() + egui::vec2(72.0, 24.0),
                    Align2::LEFT_TOP,
                    format!("{}   ·   {} gold   {} people   {}", win::local_time(r.modified), commas(r.gold), r.people, r.file),
                    FontId::proportional(12.0),
                    DIM,
                );
                if resp.clicked() {
                    self.chosen = Some(r.file.clone());
                }
                if resp.double_clicked() && !s.busy && s.manager_up {
                    play = Some((*r).clone());
                }
            }
        });
        if self.autoplay && s.manager_up {
            if let Some(r) = list.first() {
                self.autoplay = false;
                play = Some((*r).clone());
            }
        }
        if let Some(r) = play {
            self.chosen = Some(r.file.clone());
            data::play(self.shared.clone(), r.path, self.speed, wake(ctx), |pid| {
                if let Some((_, h)) = win::game_windows().into_iter().find(|&(p, _)| p == pid) {
                    win::to_front(h);
                }
            });
        }
    }

    /// The cameras: returns where each shown game's picture goes (points).
    fn cameras(&mut self, ui: &mut egui::Ui, s: &Shared) -> Vec<(u32, Rect)> {
        let area = ui.available_rect_before_wrap();
        let mut out = Vec::new();
        if self.order.is_empty() {
            ui.painter().text(area.center(), Align2::CENTER_CENTER, "No game windows are open.", FontId::proportional(18.0), DIM);
            return out;
        }
        if self.big.is_some_and(|b| !self.order.contains(&b)) {
            self.big = None;
        }
        let mut clicked = None;
        let mut cells: Vec<(u32, Rect)> = Vec::new();
        if let Some(big) = self.big {
            let others: Vec<u32> = self.order.iter().copied().filter(|p| *p != big).collect();
            let strip = if others.is_empty() { 0.0 } else { STRIP.min(area.height() * 0.3) };
            cells.push((big, Rect::from_min_max(area.min, egui::pos2(area.max.x, area.max.y - strip))));
            let w = if others.is_empty() { 0.0 } else { (area.width() / others.len() as f32).min(strip * 1.6) };
            for (i, p) in others.iter().enumerate() {
                cells.push((*p, Rect::from_min_size(egui::pos2(area.min.x + i as f32 * w, area.max.y - strip), egui::vec2(w, strip))));
            }
        } else {
            let pages = self.pages();
            self.page = self.page.min(pages - 1);
            let shown: Vec<u32> = if self.per == 0 { self.order.clone() } else { self.order.iter().copied().skip(self.page * self.per).take(self.per).collect() };
            let n = shown.len().max(1);
            // The column count that gives the largest pictures.
            let mut best = (1usize, 0.0f32);
            for cols in 1..=n {
                let rows = n.div_ceil(cols);
                let (cw, ch) = (area.width() / cols as f32, area.height() / rows as f32);
                let w = (cw - 12.0).min((ch - HEAD - 10.0) * 4.0 / 3.0);
                if w > best.1 {
                    best = (cols, w);
                }
            }
            let cols = best.0;
            let rows = n.div_ceil(cols);
            let (cw, ch) = (area.width() / cols as f32, area.height() / rows as f32);
            for (i, p) in shown.iter().enumerate() {
                cells.push((*p, Rect::from_min_size(egui::pos2(area.min.x + (i % cols) as f32 * cw, area.min.y + (i / cols) as f32 * ch), egui::vec2(cw, ch))));
            }
        }
        for (pid, cell) in cells {
            let resp = ui.interact(cell, ui.id().with(("cam", pid)), Sense::click());
            let small = cell.height() < STRIP + 1.0 && self.big.is_some() && self.big != Some(pid);
            let head = if small { 22.0 } else { HEAD };
            let inner = cell.shrink(6.0);
            let p = ui.painter_at(cell);
            if resp.hovered() {
                p.rect_filled(cell.shrink(2.0), 6.0, Color32::from_white_alpha(10));
            }
            let role = s.roles.get(&pid);
            let (tag, colour) = match group(role) {
                0 => ("TRAIN", TRAIN),
                1 => ("RESEARCH", RESEARCH),
                _ => ("FREE", DIM),
            };
            let cam = s.cams.get(&pid);
            let mut x = inner.left();
            let mut put = |text: String, c: Color32, size: f32, y: f32| {
                let g = p.text(egui::pos2(x, inner.top() + y), Align2::LEFT_TOP, text, FontId::proportional(size), c);
                x = g.right() + 12.0;
            };
            put(tag.to_string(), colour, 12.0, 2.0);
            match cam {
                Some(c) if c.playing => {
                    put(format!("{:.1}", c.score), FG, 15.0, 0.0);
                    put(format!("{} gold", commas(c.gold)), FG, 13.0, 1.0);
                    put(format!("{}/{} people", c.people, c.housing), FG, 13.0, 1.0);
                    if !small {
                        if let Some((pop, d)) = c.popularity {
                            put(format!("pop {pop} ({}{d})", if d > 0 { "+" } else { "" }), if d < 0 { RESEARCH } else { DIM }, 13.0, 1.0);
                        }
                        put(format!("{}%", (c.tick * 100 / data::END).min(100)), DIM, 13.0, 1.0);
                        put(format!("game {pid} · core {}", c.core), DIM, 12.0, 2.0);
                    }
                }
                Some(c) => put(format!("{} · game {pid}", c.note), DIM, 13.0, 1.0),
                None => put(format!("game {pid}"), DIM, 13.0, 1.0),
            }
            if !small {
                if let Some(c) = cam.filter(|c| c.playing) {
                    p.text(egui::pos2(inner.left(), inner.top() + 20.0), Align2::LEFT_TOP, &c.detail, FontId::proportional(12.0), DIM);
                }
            }
            // The picture: 4:3, as large as fits under the text.
            let room = Rect::from_min_max(egui::pos2(inner.left(), inner.top() + head), inner.max);
            let w = room.width().min(room.height() * 4.0 / 3.0).max(8.0);
            let pic = Rect::from_center_size(room.center(), egui::vec2(w, w * 0.75));
            p.rect_filled(pic, 0.0, Color32::BLACK);
            if self.big == Some(pid) {
                p.rect_stroke(pic.expand(1.0), 0.0, Stroke::new(1.0_f32, ACCENT));
            }
            out.push((pid, pic));
            if resp.clicked() {
                clicked = Some(pid);
            }
        }
        if let Some(pid) = clicked {
            self.big = if self.big == Some(pid) { None } else { Some(pid) };
        }
        out
    }
}

impl Wall {
    fn training_tab(&mut self, ui: &mut egui::Ui) {
        use egui_plot::{Bar, BarChart, Legend, Line, Plot, PlotPoints, Points};
        let c: Arc<train::Charts> = self.charts.lock().unwrap().clone();
        let area = ui.available_rect_before_wrap().shrink(10.0);
        if c.games == 0 {
            ui.painter().text(area.center(), Align2::CENTER_CENTER, "No training run has written its progress yet.", FontId::proportional(18.0), DIM);
            return;
        }
        // The headline figures.
        let head = 62.0;
        let p = ui.painter_at(area);
        let figures: [(String, String); 6] = [
            ("run".into(), format!("{}{}", c.name, if c.live { "  (live)" } else { "  (stopped)" })),
            ("games played".into(), commas(c.games as i64)),
            ("best score (you = 100)".into(), format!("{:.2}", c.best.0)),
            ("best town".into(), format!("{} gold, {} people", commas(c.best.1), c.best.2)),
            ("games since the last best".into(), commas(c.since_best as i64)),
            ("speed".into(), if c.per_min > 0.0 { format!("{:.0} games / min", c.per_min) } else { "-".into() }),
        ];
        let w = area.width() / figures.len() as f32;
        for (i, (label, value)) in figures.iter().enumerate() {
            let at = area.left_top() + egui::vec2(i as f32 * w, 0.0);
            p.text(at, Align2::LEFT_TOP, label, FontId::proportional(12.0), DIM);
            let colour = if i == 0 && c.live { TRAIN } else { FG };
            p.text(at + egui::vec2(0.0, 18.0), Align2::LEFT_TOP, value, FontId::proportional(21.0), colour);
        }
        // Six charts, three across.
        let grid = Rect::from_min_max(area.min + egui::vec2(0.0, head), area.max);
        let (cw, ch) = (grid.width() / 3.0, grid.height() / 2.0);
        let line = |pts: &Vec<[f64; 2]>, name: &str, colour: Color32| Line::new(PlotPoints::from(pts.clone())).name(name).color(colour).width(2.0_f32);
        let gold = Color32::from_rgb(0xf2, 0xc1, 0x4e);
        let blue = Color32::from_rgb(0x6a, 0xa8, 0xff);
        let titles = [
            ("Score", "Every game is a dot. The line on top is the best so far; the middle line the average of the last 300."),
            ("The best town", "Gold and people of the best plan so far, as a share of your game (100 = yours)."),
            ("A typical game", "Average gold and people of the last 300 games (share of your game), and the largest town among them."),
            ("Games that found something", "Share of the last 300 games that the archive kept: a new kind of town, or a better one of its kind."),
            ("Kinds of town found", "Different kinds of town in the archive (by size reached and goods made). Flat means nothing new is turning up."),
            ("What works", "For each kind of change: the share of games using it that were kept (last 3,000 games). 'aim_' ones are aimed at a readout."),
        ];
        for (i, (title, about)) in titles.iter().enumerate() {
            let cell = Rect::from_min_size(grid.min + egui::vec2((i % 3) as f32 * cw, (i / 3) as f32 * ch), egui::vec2(cw, ch)).shrink(6.0);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(cell).layout(egui::Layout::top_down(egui::Align::LEFT)));
            ui.label(RichText::new(*title).strong().size(16.0));
            ui.add(egui::Label::new(RichText::new(*about).color(DIM).size(12.0)).wrap());
            let plot = Plot::new(("chart", i))
                .height(ui.available_height())
                .allow_scroll(false)
                .allow_boxed_zoom(true)
                .show_background(false)
                .legend(Legend::default().text_style(egui::TextStyle::Small));
            match i {
                0 => plot.x_axis_label("game").include_y(0.0).show(&mut ui, |pu| {
                    pu.points(Points::new(PlotPoints::from(c.dots.clone())).radius(1.2_f32).color(Color32::from_white_alpha(46)).name("each game"));
                    pu.line(line(&c.avg_score, "average", blue));
                    pu.line(line(&c.best_line, "best so far", TRAIN));
                }),
                1 => plot.legend(Legend::default().position(egui_plot::Corner::RightBottom)).x_axis_label("game").include_y(0.0).show(&mut ui, |pu| {
                    pu.line(line(&c.best_gold, "gold %", gold));
                    pu.line(line(&c.best_people, "people %", blue));
                }),
                2 => plot.legend(Legend::default().position(egui_plot::Corner::RightBottom)).x_axis_label("game").include_y(0.0).show(&mut ui, |pu| {
                    pu.line(line(&c.avg_gold, "average gold %", gold));
                    pu.line(line(&c.avg_people, "average people %", blue));
                    pu.line(line(&c.top_people.iter().map(|p| [p[0], 100.0 * p[1] / 304.0]).collect(), "largest town %", TRAIN).width(1.0_f32));
                }),
                3 => plot.x_axis_label("game").include_y(0.0).show(&mut ui, |pu| {
                    pu.line(line(&c.success, "kept %", TRAIN));
                }),
                4 => plot.x_axis_label("game").include_y(0.0).show(&mut ui, |pu| {
                    pu.line(line(&c.cells_line, "kinds of town", RESEARCH));
                }),
                _ => {
                    let names: Vec<String> = c.ops.iter().rev().map(|o| format!("{} ({})", o.0, o.2)).collect();
                    let bars: Vec<Bar> = c
                        .ops
                        .iter()
                        .rev()
                        .enumerate()
                        .map(|(k, o)| Bar::new(k as f64, o.1).width(0.7).fill(if o.0.starts_with("aim_") { TRAIN.gamma_multiply(0.8) } else { blue.gamma_multiply(0.8) }))
                        .collect();
                    plot.x_axis_label("kept %")
                        .include_x(0.0)
                        .show_grid([true, false])
                        .show_axes([true, false])
                        .show_x(false)
                        .show_y(false)
                        .legend(Legend::default().position(egui_plot::Corner::RightBottom))
                        .show(&mut ui, |pu| {
                            pu.bar_chart(BarChart::new(bars).horizontal());
                            for (k, name) in names.iter().enumerate() {
                                pu.text(egui_plot::Text::new(egui_plot::PlotPoint::new(0.15, k as f64), RichText::new(name).size(12.0).color(Color32::WHITE)).anchor(Align2::LEFT_CENTER));
                            }
                        })
                }
            };
        }
    }
}

fn short(title: &str) -> String {
    // "econ2 game 1764: most people at the end 40 (2,607 gold, 40 people)" -> without the tail.
    let t = title.split(" (").next().unwrap_or(title);
    t.strip_prefix("Bot ").unwrap_or(t).to_string()
}

fn wake(ctx: &egui::Context) -> impl Fn() + Send + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

impl eframe::App for Wall {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.hwnd == 0 {
            if let Ok(h) = frame.window_handle() {
                if let RawWindowHandle::Win32(w) = h.as_raw() {
                    self.hwnd = w.hwnd.get();
                    win::make_layered(self.hwnd);
                }
            }
        }
        // A copy, so that nothing below runs with the lock held (Play and Stop take it themselves).
        let s: Shared = self.shared.lock().unwrap().clone();
        if self.hwnd != 0 && self.last_scan.elapsed() > Duration::from_millis(1000) {
            self.last_scan = Instant::now();
            self.scan(&s.roles, s.replay_pid);
        }
        if self.last_sort.elapsed() > Duration::from_millis(2000) {
            self.last_sort = Instant::now();
            self.resort(&s.cams, &s.roles);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.big = None;
        }
        if self.per > 0 && self.big.is_none() && !ctx.wants_keyboard_input() {
            let pages = self.pages();
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.page = (self.page + 1) % pages;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.page = (self.page + pages - 1) % pages;
            }
        }

        egui::TopBottomPanel::top("bar").frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(6.0, 6.0))).show(ctx, |ui| self.top_bar(ui, &s));
        if self.panel {
            egui::SidePanel::left("replays")
                .resizable(true)
                .default_width(400.0)
                .width_range(300.0..=700.0)
                .frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(10.0, 4.0)))
                .show(ctx, |ui| self.replay_panel(ui, &s, ctx));
        }
        let places = egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG))
            .show(ctx, |ui| {
                if self.training {
                    self.training_tab(ui);
                    Vec::new() // no camera is shown: every live picture is hidden
                } else {
                    self.cameras(ui, &s)
                }
            })
            .inner;

        // Put each live picture where its camera is (pixels of the window), hide the rest.
        let scale = ctx.pixels_per_point();
        for (pid, shown) in self.shown.iter_mut() {
            let want = places.iter().find(|(p, _)| p == pid).filter(|_| !win::minimised(shown.hwnd)).map(|(_, r)| win::RECT {
                left: (r.left() * scale).round() as i32,
                top: (r.top() * scale).round() as i32,
                right: (r.right() * scale).round() as i32,
                bottom: (r.bottom() * scale).round() as i32,
            });
            if want != shown.placed {
                shown.thumb.place(want);
                shown.placed = want;
            }
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for hwnd in self.home.keys().copied().collect::<Vec<_>>() {
            self.bring_back(hwnd);
        }
        if self.edge_off.load(Ordering::Relaxed) {
            data::restore_edges(&self.shared); // leave the games as they were found
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Stronghold Crusader: camera wall").with_inner_size([1500.0, 900.0]).with_min_inner_size([1040.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native("shc-wall", options, Box::new(|cc| Ok(Box::new(Wall::new(cc)))))
}
