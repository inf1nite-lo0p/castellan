//! The cameras: every game window live, as DWM thumbnails (Windows draws each game's own window
//! into a rectangle of the console).
//!
//! Anything the console paints where a picture is lies under it (Windows draws the thumbnails over
//! the console's own drawing), so the labels and the zoom readout live in the line above each
//! picture, and nothing here opens a popup or a tooltip that could land on a picture.
//!
//! Mouse, on the console only (nothing reaches a game): click a camera to focus it (large, the
//! others in a strip), click it again or Esc for the grid; the wheel on a picture zooms into it
//! around the mouse and a drag moves the zoomed picture (the console's view of the game, not the
//! game's map); the zoom readout above it (or 0 for all) is the whole picture again.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, Vec2};

use crate::data::{self, commas, Cam, Shared};
use crate::win;
use crate::{ACCENT, DIM, FG, PANEL, RESEARCH, TRAIN};

const HEAD: f32 = 44.0;
const SMALL_HEAD: f32 = 22.0;
const GAP: f32 = 6.0;
const ZOOM_MAX: f32 = 8.0;
/// How long a focused camera stays before Cycle moves on.
const CYCLE: Duration = Duration::from_secs(10);

#[derive(PartialEq, Clone, Copy)]
pub enum Sort {
    Score,
    Gold,
    People,
    Progress,
    Window,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Group {
    All,
    Training,
    Research,
    Free,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Focus {
    /// The camera you clicked.
    Manual,
    /// The playing game with the best score, as it changes.
    Best,
    /// Each camera in turn.
    Cycle,
}

/// The console's view of one game's picture: how far it is zoomed and where its middle is (0..1).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub z: f32,
    pub cx: f32,
    pub cy: f32,
}

impl Default for View {
    fn default() -> View {
        View { z: 1.0, cx: 0.5, cy: 0.5 }
    }
}

impl View {
    fn clamp(mut self) -> View {
        self.z = self.z.clamp(1.0, ZOOM_MAX);
        let h = 0.5 / self.z;
        self.cx = self.cx.clamp(h, 1.0 - h);
        self.cy = self.cy.clamp(h, 1.0 - h);
        self
    }

    /// Zoom by `k` keeping the point under `m` (0..1 across the picture) where it is.
    pub fn zoom_at(self, k: f32, m: Vec2) -> View {
        let px = self.cx + (m.x - 0.5) / self.z;
        let py = self.cy + (m.y - 0.5) / self.z;
        let z = (self.z * k).clamp(1.0, ZOOM_MAX);
        View { z, cx: px - (m.x - 0.5) / z, cy: py - (m.y - 0.5) / z }.clamp()
    }

    /// Move by `d` (a share of the picture's size).
    pub fn pan(self, d: Vec2) -> View {
        View { cx: self.cx - d.x / self.z, cy: self.cy - d.y / self.z, ..self }.clamp()
    }

    /// The part of a `w` x `h` picture it shows.
    pub fn source(&self, w: i32, h: i32) -> win::RECT {
        let (hw, hh) = (0.5 / self.z, 0.5 / self.z);
        win::RECT {
            left: ((self.cx - hw) * w as f32).round() as i32,
            top: ((self.cy - hh) * h as f32).round() as i32,
            right: ((self.cx + hw) * w as f32).round() as i32,
            bottom: ((self.cy + hh) * h as f32).round() as i32,
        }
    }
}

struct Shown {
    hwnd: win::HWND,
    thumb: win::Thumb,
    placed: Option<(win::RECT, Option<win::RECT>)>,
    size: Option<(i32, i32)>,
}

pub struct Cams {
    pub hwnd: win::HWND,
    shown: HashMap<u32, Shown>,
    home: HashMap<win::HWND, (i32, i32)>,
    tucked_at: Option<win::RECT>,
    last_scan: Instant,
    pub hide: bool,
    pub per: usize,
    pub page: usize,
    pub sort: Sort,
    order: Vec<u32>,
    last_sort: Instant,
    pub big: Option<u32>,
    pub group: Group,
    pub focus: Focus,
    last_cycle: Instant,
    views: HashMap<u32, View>,
    pub help: bool,
    /// No games are touched: no pictures, no windows moved (`--offline`); `demo` fake cameras.
    pub offline: bool,
    pub demo: usize,
}

pub fn group(role: Option<&String>) -> Group {
    match role.map(String::as_str) {
        Some(r) if r.starts_with("training") => Group::Training,
        Some(r) if r.starts_with("research") => Group::Research,
        _ => Group::Free,
    }
}

fn group_rank(g: Group) -> u8 {
    match g {
        Group::Training => 0,
        Group::Research => 1,
        _ => 2,
    }
}

fn tag(g: Group) -> (&'static str, Color32) {
    match g {
        Group::Training => ("TRAIN", TRAIN),
        Group::Research => ("RESEARCH", RESEARCH),
        _ => ("FREE", DIM),
    }
}

/// What a role says beyond its group: "training econ2" -> "econ2".
fn role_detail(role: Option<&String>) -> String {
    role.and_then(|r| r.split_once(' ')).map(|(_, rest)| rest.to_string()).unwrap_or_default()
}

/// The columns that give `n` cells of `aspect` (width / height of the picture, plus a `head`
/// line above it) in `area` the largest pictures.
pub fn fit(n: usize, area: Rect, head: f32, aspect: f32) -> Vec<Rect> {
    let n = n.max(1);
    let mut best = (1usize, 0.0f32);
    for cols in 1..=n {
        let rows = n.div_ceil(cols);
        let (cw, ch) = (area.width() / cols as f32, area.height() / rows as f32);
        let w = (cw - 2.0 * GAP).min((ch - head - 2.0 * GAP) * aspect);
        if w > best.1 {
            best = (cols, w);
        }
    }
    let cols = best.0;
    let rows = n.div_ceil(cols);
    let (cw, ch) = (area.width() / cols as f32, area.height() / rows as f32);
    (0..n).map(|k| Rect::from_min_size(egui::pos2(area.min.x + (k % cols) as f32 * cw, area.min.y + (k / cols) as f32 * ch), egui::vec2(cw, ch))).collect()
}

/// Where the focused camera and the strip of the others go: the strip on the right when the
/// area is wide, below when it is tall.
pub fn focus_layout(others: usize, area: Rect) -> (Rect, Vec<Rect>) {
    if others == 0 {
        return (area, Vec::new());
    }
    if area.width() / area.height().max(1.0) > 1.45 {
        let w = (area.width() * 0.24).clamp(200.0, 440.0);
        let big = Rect::from_min_max(area.min, egui::pos2(area.max.x - w, area.max.y));
        let strip = Rect::from_min_max(egui::pos2(area.max.x - w, area.min.y), area.max);
        (big, fit(others, strip, SMALL_HEAD, 4.0 / 3.0))
    } else {
        let h = (area.height() * 0.25).clamp(120.0, 240.0);
        let big = Rect::from_min_max(area.min, egui::pos2(area.max.x, area.max.y - h));
        let strip = Rect::from_min_max(egui::pos2(area.min.x, area.max.y - h), area.max);
        (big, fit(others, strip, SMALL_HEAD, 4.0 / 3.0))
    }
}

impl Cams {
    pub fn new(offline: bool, demo: usize) -> Cams {
        let args: Vec<String> = std::env::args().collect();
        Cams {
            hwnd: 0,
            shown: HashMap::new(),
            home: HashMap::new(),
            tucked_at: None,
            last_scan: Instant::now() - Duration::from_secs(10),
            hide: !args.iter().any(|a| a == "--no-hide") && !offline,
            per: 0,
            page: 0,
            sort: Sort::Window,
            order: if demo > 0 { (1..=demo as u32).collect() } else { Vec::new() },
            last_sort: Instant::now() - Duration::from_secs(10),
            big: None,
            group: Group::All,
            focus: match args.iter().position(|a| a == "--focus").and_then(|k| args.get(k + 1)).map(String::as_str) {
                Some("best") => Focus::Best,
                Some("cycle") => Focus::Cycle,
                _ => Focus::Manual,
            },
            last_cycle: Instant::now(),
            views: HashMap::new(),
            help: false,
            offline,
            demo,
        }
    }

    /// Fake cameras for `--demo N` (layouts and labels can be looked at without any game).
    pub fn demo_shared(&self, s: &mut Shared) {
        for k in 1..=self.demo as u32 {
            let role = match k % 4 {
                0 => "research units".to_string(),
                3 => String::new(),
                _ => "training econ3".to_string(),
            };
            if !role.is_empty() {
                s.roles.insert(k, role);
            }
            let tick = (k as i64 * 3_917) % data::END;
            let (gold, people) = (1_500 + k as i64 * 611, 20 + k as i64 * 13);
            s.cams.insert(
                k,
                Cam {
                    core: k as i64 % 8,
                    playing: k % 5 != 0,
                    note: "main menu".into(),
                    tick,
                    gold,
                    people,
                    housing: people + 8,
                    popularity: Some((60 + k as i64, if k % 2 == 0 { -2 } else { 3 })),
                    detail: "tax 2   rations normal   food 140   wood 96   stone 20".into(),
                    ..Default::default()
                },
            );
            let c = s.cams.get_mut(&k).expect("just put");
            c.scale = crate::score::of_run(data::run_of_role(s.roles.get(&k)).unwrap_or(""));
            match data::live_score(&c.scale, c, &HashMap::new()) {
                Ok(v) => c.score = Some(v),
                Err(why) => c.score_note = why,
            }
        }
        s.manager_up = true;
    }

    /// Which game windows exist: a live picture for each (not for a replay's own window), and
    /// the games kept right behind the console.
    pub fn scan(&mut self, roles: &HashMap<u32, String>, replay_pid: Option<u32>) {
        if self.offline || self.hwnd == 0 || self.last_scan.elapsed() < Duration::from_millis(1000) {
            return;
        }
        self.last_scan = Instant::now();
        let away = |pid: u32| replay_pid == Some(pid) || roles.get(&pid).is_some_and(|r| r.starts_with("replay"));
        let now: Vec<(u32, win::HWND)> = win::game_windows().into_iter().filter(|&(p, _)| !away(p)).collect();
        let gone: Vec<u32> = self.shown.iter().filter(|(p, s)| !now.contains(&(**p, s.hwnd))).map(|(p, _)| *p).collect();
        for pid in gone {
            if let Some(s) = self.shown.remove(&pid) {
                self.bring_back(s.hwnd); // a replay's window, or one that closed
            }
            self.views.remove(&pid);
        }
        let mut fresh = false;
        for (pid, hwnd) in now {
            if !self.shown.contains_key(&pid) {
                if let Some(thumb) = win::Thumb::new(self.hwnd, hwnd) {
                    thumb.place(None, None);
                    self.shown.insert(pid, Shown { hwnd, thumb, placed: None, size: None });
                    fresh = true;
                }
            }
        }
        for s in self.shown.values_mut() {
            s.size = win::client_size(s.hwnd);
        }
        let at = win::window_rect(self.hwnd);
        // (Not while the console itself is minimised: its place is then far off the screen, and a
        // game window someone is using, with the plan editor for one, would be taken away there.)
        if self.hide && !win::minimised(self.hwnd) && (fresh || self.tucked_at != Some(at)) {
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

    pub fn set_hide(&mut self) {
        if self.hide {
            self.tucked_at = None; // tucked on the next scan
            self.last_scan = Instant::now() - Duration::from_secs(10);
        } else {
            for hwnd in self.home.keys().copied().collect::<Vec<_>>() {
                self.bring_back(hwnd);
            }
        }
    }

    /// Put every game back where it was (the console is closing).
    pub fn release(&mut self) {
        for hwnd in self.home.keys().copied().collect::<Vec<_>>() {
            self.bring_back(hwnd);
        }
    }

    pub fn count(&self) -> usize {
        self.order.len()
    }

    /// Every couple of seconds: the order, and who has the focus in Best and Cycle.
    pub fn tick(&mut self, s: &Shared) {
        if self.last_sort.elapsed() > Duration::from_millis(2000) {
            self.last_sort = Instant::now();
            self.resort(&s.cams, &s.roles);
            if self.focus == Focus::Best {
                // Scores are compared only on one scale: the one most of the playing games are on (a
                // tie: the one of the game shown large).
                let scored: Vec<(u32, f64, &Cam)> = self.visible(s).into_iter().filter_map(|p| s.cams.get(&p).filter(|c| c.playing).and_then(|c| Some((p, c.score?, c)))).collect();
                let big_scale = self.big.and_then(|b| s.cams.get(&b)).map(|c| c.scale.clone());
                let count = |c: &Cam| scored.iter().filter(|x| x.2.scale.same(&c.scale)).count() * 2 + big_scale.as_ref().is_some_and(|b| b.same(&c.scale)) as usize;
                let on = scored.iter().max_by_key(|x| count(x.2)).map(|x| x.2.scale.clone());
                let lead = scored.iter().filter(|x| on.as_ref().is_some_and(|o| o.same(&x.2.scale))).map(|x| (x.0, x.1)).max_by(|a, b| a.1.total_cmp(&b.1));
                let now = self.big.and_then(|b| s.cams.get(&b).filter(|c| c.playing && on.as_ref().is_some_and(|o| o.same(&c.scale)))).and_then(|c| c.score);
                if let Some((p, sc)) = lead {
                    // Hold on to the camera shown unless another is clearly ahead.
                    if now.is_none_or(|n| sc > n + 0.5) {
                        self.big = Some(p);
                    }
                }
            }
        }
        if self.focus == Focus::Cycle && self.last_cycle.elapsed() > CYCLE {
            self.last_cycle = Instant::now();
            let vis = self.visible(s);
            if !vis.is_empty() {
                let k = self.big.and_then(|b| vis.iter().position(|p| *p == b)).map(|k| k + 1).unwrap_or(0);
                self.big = Some(vis[k % vis.len()]);
            }
        }
    }

    fn resort(&mut self, cams: &HashMap<u32, Cam>, roles: &HashMap<u32, String>) {
        let sort = self.sort;
        let key = |p: &u32| -> f64 {
            let c = cams.get(p);
            match (sort, c) {
                (Sort::Window, _) => -(*p as f64),
                (_, Some(c)) if c.playing => match sort {
                    Sort::Score => c.score.unwrap_or(-1.0),
                    Sort::Gold => c.gold as f64,
                    Sort::People => c.people as f64,
                    _ => c.tick as f64,
                },
                _ => -1.0,
            }
        };
        // By score: the games of one scale together (scores of different scales are not compared).
        let scale = |p: &u32| if sort == Sort::Score { cams.get(p).map(|c| (c.scale.kind.clone(), c.scale.label.clone())).unwrap_or_default() } else { Default::default() };
        self.order.sort_by(|a, b| {
            group_rank(group(roles.get(a)))
                .cmp(&group_rank(group(roles.get(b))))
                .then_with(|| scale(a).cmp(&scale(b)))
                .then_with(|| (-key(a)).partial_cmp(&-key(b)).unwrap_or(std::cmp::Ordering::Equal))
        });
    }

    pub fn resort_now(&mut self) {
        self.last_sort = Instant::now() - Duration::from_secs(10);
    }

    /// The cameras the group filter lets through, in order.
    fn visible(&self, s: &Shared) -> Vec<u32> {
        self.order.iter().copied().filter(|p| self.group == Group::All || group(s.roles.get(p)) == self.group).collect()
    }

    pub fn group_count(&self, s: &Shared, g: Group) -> usize {
        self.order.iter().filter(|p| g == Group::All || group(s.roles.get(p)) == g).count()
    }

    pub fn pages(&self, s: &Shared) -> usize {
        if self.per == 0 {
            1
        } else {
            self.visible(s).len().div_ceil(self.per).max(1)
        }
    }

    /// The second line of the top bar, on the Cameras tab: what to show and how.
    pub fn toolbar(&mut self, ui: &mut egui::Ui, s: &Shared, edge: &mut bool) -> bool {
        let mut edge_changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.add_space(4.0);
            for (text, g, colour) in [("All", Group::All, FG), ("Training", Group::Training, TRAIN), ("Research", Group::Research, RESEARCH), ("Free", Group::Free, DIM)] {
                let n = self.group_count(s, g);
                let label = RichText::new(format!("{text} {n}")).color(if self.group == g { Color32::WHITE } else { colour });
                if ui.selectable_label(self.group == g, label).on_hover_text("Show only these windows (by what the trainer and agents marked them for)").clicked() {
                    self.group = g;
                    self.page = 0;
                }
            }
            ui.separator();
            ui.label(RichText::new("Per page").color(DIM));
            for (text, n) in [("All", 0usize), ("1", 1), ("2", 2), ("4", 4), ("6", 6), ("9", 9)] {
                if ui.selectable_label(self.per == n && self.big.is_none(), text).clicked() {
                    self.per = n;
                    self.page = 0;
                    self.big = None;
                    self.focus = Focus::Manual;
                }
            }
            if self.per > 0 && self.big.is_none() {
                let pages = self.pages(s);
                if ui.small_button("◀").on_hover_text("Previous page (←)").clicked() {
                    self.page = (self.page + pages - 1) % pages;
                }
                ui.label(format!("{} / {}", self.page.min(pages - 1) + 1, pages));
                if ui.small_button("▶").on_hover_text("Next page (→)").clicked() {
                    self.page = (self.page + 1) % pages;
                }
            }
            ui.separator();
            ui.label(RichText::new("Sort").color(DIM));
            for (text, v) in [("Score", Sort::Score), ("Gold", Sort::Gold), ("People", Sort::People), ("Progress", Sort::Progress), ("Window", Sort::Window)] {
                if ui.selectable_label(self.sort == v, text).clicked() {
                    self.sort = v;
                    self.resort_now();
                }
            }
            ui.separator();
            ui.label(RichText::new("Focus").color(DIM));
            for (text, v, tip) in [
                ("Click", Focus::Manual, "The camera you click is shown large"),
                ("Best", Focus::Best, "The playing game with the best score is shown large, and follows the lead as it changes (among the games on the scale most of them are on: each run counts its own score)"),
                ("Cycle", Focus::Cycle, "Each camera in turn is shown large for 10 seconds"),
            ] {
                if ui.selectable_label(self.focus == v, text).on_hover_text(tip).clicked() {
                    self.focus = v;
                    self.last_cycle = Instant::now() - CYCLE;
                    self.resort_now();
                    if v == Focus::Manual {
                        self.big = None;
                    }
                }
            }
            ui.separator();
            if ui.checkbox(&mut self.hide, "Games behind").on_hover_text("Keep the game windows right behind this window. Untick to get them back on the desktop.").changed() {
                self.set_hide();
            }
            if ui.checkbox(edge, "No edge scroll").on_hover_text("Stop the games scrolling their map when the mouse is near a window edge.").changed() {
                edge_changed = true;
            }
            if ui.selectable_label(self.help, "?").on_hover_text("How the cameras work").clicked() {
                self.help = !self.help;
            }
        });
        edge_changed
    }

    /// The cameras: returns where each shown game's picture goes (points), and the part of it.
    pub fn ui(&mut self, ui: &mut egui::Ui, s: &Shared) -> Vec<(u32, Rect, View)> {
        if self.help {
            egui::TopBottomPanel::bottom("cam-help").frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(12.0, 8.0))).show_inside(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let tip = |ui: &mut egui::Ui, k: &str, v: &str| {
                        ui.label(RichText::new(k).strong());
                        ui.label(RichText::new(v).color(DIM));
                        ui.add_space(10.0);
                    };
                    tip(ui, "Click", "a camera: shown large, the rest in a strip; again or Esc: the grid.");
                    tip(ui, "Wheel", "on a picture: zoom into it around the mouse.");
                    tip(ui, "Drag", "a zoomed picture: look around in it.");
                    tip(ui, "2.0× ⟲", "above a zoomed picture, or 0 for all: the whole picture again.");
                    tip(ui, "← →", "pages.");
                    tip(ui, "Ctrl+1 / 2 / 3", "Training, Replays, Cameras.");
                    ui.label(
                        RichText::new("The console only shows the games: clicks, the wheel and drags change what the console shows, never a game. A minimised game has no picture (Windows does not draw it).")
                            .color(DIM)
                            .small(),
                    );
                });
            });
        }
        let area = ui.available_rect_before_wrap();
        let mut out = Vec::new();
        let vis = self.visible(s);
        if vis.is_empty() {
            let text = if self.offline && self.demo == 0 {
                "Offline: the console is not looking at any game window.".to_string()
            } else if self.order.is_empty() {
                "No game windows are open. The console fills in by itself when games start.".to_string()
            } else {
                "No window of this kind is open.".to_string()
            };
            ui.painter().text(area.center(), Align2::CENTER_CENTER, text, FontId::proportional(18.0), DIM);
            return out;
        }
        if self.big.is_some_and(|b| !vis.contains(&b)) {
            self.big = None;
        }
        let mut cells: Vec<(u32, Rect, bool)> = Vec::new();
        if let Some(big) = self.big {
            let others: Vec<u32> = vis.iter().copied().filter(|p| *p != big).collect();
            let (main, strip) = focus_layout(others.len(), area);
            cells.push((big, main, false));
            for (p, r) in others.iter().zip(strip) {
                cells.push((*p, r, true));
            }
        } else {
            let pages = self.pages(s);
            self.page = self.page.min(pages - 1);
            let shown: Vec<u32> = if self.per == 0 { vis.clone() } else { vis.iter().copied().skip(self.page * self.per).take(self.per).collect() };
            for (p, r) in shown.iter().zip(fit(shown.len(), area, HEAD, 4.0 / 3.0)) {
                cells.push((*p, r, false));
            }
        }
        let mut clicked = None;
        for (pid, cell, small) in cells {
            let (pic, view) = self.camera(ui, s, pid, cell, small, &mut clicked);
            out.push((pid, pic, view));
        }
        if let Some(pid) = clicked {
            self.focus = Focus::Manual;
            self.big = if self.big == Some(pid) { None } else { Some(pid) };
        }
        out
    }

    /// One camera: its line(s) above, the picture's place, the mouse on it.
    fn camera(&mut self, ui: &mut egui::Ui, s: &Shared, pid: u32, cell: Rect, small: bool, clicked: &mut Option<u32>) -> (Rect, View) {
        let head = if small { SMALL_HEAD } else { HEAD };
        let inner = cell.shrink(GAP);
        let p = ui.painter_at(cell);
        let role = s.roles.get(&pid);
        let g = group(role);
        let (tag, colour) = tag(g);
        let cam = s.cams.get(&pid);
        let shown = self.shown.get(&pid);
        let minimised = shown.is_some_and(|sh| win::minimised(sh.hwnd));
        let aspect = shown.and_then(|sh| sh.size).map(|(w, h)| w as f32 / h as f32).unwrap_or(4.0 / 3.0);

        // The picture: as large as fits under the line(s) above it.
        let room = Rect::from_min_max(egui::pos2(inner.left(), inner.top() + head), inner.max);
        let w = room.width().min(room.height() * aspect).max(8.0);
        let pic = Rect::from_center_size(room.center(), egui::vec2(w, w / aspect));
        let headline = Rect::from_min_max(egui::pos2(pic.left(), inner.top()), egui::pos2(pic.right(), pic.top()));
        let mut view = self.views.get(&pid).copied().unwrap_or_default();

        // The line above: click to focus, like the picture.
        let hr = ui.interact(headline, ui.id().with(("cam-head", pid)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if hr.hovered() || self.big == Some(pid) {
            p.rect_filled(headline.expand2(egui::vec2(2.0, 0.0)), 4.0, Color32::from_white_alpha(if self.big == Some(pid) { 14 } else { 8 }));
        }
        // A bar in the group's colour, and how far the game is.
        p.rect_filled(Rect::from_min_size(egui::pos2(headline.left(), headline.top() + 2.0), egui::vec2(3.0, head - 8.0)), 1.0, colour);
        let x0 = headline.left() + 9.0;
        let right = headline.right() - 4.0;
        let mut parts: Vec<(String, Color32, f32, u8)> = vec![(tag.into(), colour, 12.0, 9)];
        let detail = role_detail(role);
        if !detail.is_empty() {
            parts.push((detail, colour, 12.0, 4));
        }
        match cam {
            Some(c) if c.playing => {
                // The score on its run's scale, and what it is; a score known only at the end says so.
                match c.score {
                    Some(v) => {
                        parts.push((format!("{:.*}", c.scale.decimals.min(1), v), FG, if small { 13.0 } else { 15.0 }, 8));
                        parts.push((c.scale.short.clone(), DIM, 12.0, 2));
                    }
                    None => parts.push((format!("{}: at the end", c.scale.short), DIM, 12.0, 8)),
                }
                parts.push((format!("{} gold", commas(c.gold)), FG, 13.0, 7));
                parts.push((format!("{}/{} people", c.people, c.housing), FG, 13.0, 6));
                if let Some((pop, d)) = c.popularity {
                    parts.push((format!("pop {pop} ({}{d})", if d > 0 { "+" } else { "" }), if d < 0 { RESEARCH } else { DIM }, 13.0, 3));
                }
                parts.push((format!("game {pid} · core {}", c.core), DIM, 12.0, 1));
            }
            Some(c) => parts.push((format!("{} · game {pid}", c.note), DIM, 13.0, 5)),
            None => parts.push((format!("game {pid}"), DIM, 13.0, 5)),
        }
        if view.z > 1.01 {
            parts.push((format!("{:.1}× ⟲", view.z), ACCENT, 12.0, 8));
        }
        // Drop the least wanted until the line fits.
        let width = |parts: &[(String, Color32, f32, u8)]| -> f32 {
            parts.iter().map(|(t, c, sz, _)| ui.painter().layout_no_wrap(t.clone(), FontId::proportional(*sz), *c).size().x + 12.0).sum()
        };
        while parts.len() > 1 && x0 + width(&parts) > right {
            let k = parts.iter().enumerate().min_by_key(|(_, x)| x.3).map(|(k, _)| k).unwrap_or(parts.len() - 1);
            parts.remove(k);
        }
        let mut x = x0;
        let mut zoom_at = None;
        for (t, c, sz, _) in &parts {
            let r = p.text(egui::pos2(x, headline.top() + if *sz > 14.0 { 1.0 } else { 3.0 }), Align2::LEFT_TOP, t, FontId::proportional(*sz), *c);
            if *c == ACCENT {
                p.rect_stroke(r.expand(2.0), 3.0, Stroke::new(1.0_f32, ACCENT.gamma_multiply(0.6)));
                zoom_at = Some(r.expand(2.0));
            }
            x = r.right() + 12.0;
        }
        if !small {
            if let Some(c) = cam.filter(|c| c.playing) {
                // (A score not known while playing: why, beside the town's figures.)
                let line = if c.score.is_none() && !c.score_note.is_empty() { format!("{}   · {}: {}", c.detail, c.scale.label, c.score_note) } else { c.detail.clone() };
                p.text(egui::pos2(x0, headline.top() + 22.0), Align2::LEFT_TOP, line, FontId::proportional(12.0), DIM);
            }
        }
        if let Some(c) = cam.filter(|c| c.playing) {
            let f = (c.tick as f32 / data::END as f32).clamp(0.0, 1.0);
            let y = pic.top() - 2.0;
            p.line_segment([egui::pos2(pic.left(), y), egui::pos2(pic.right(), y)], Stroke::new(2.0_f32, Color32::from_white_alpha(18)));
            p.line_segment([egui::pos2(pic.left(), y), egui::pos2(pic.left() + f * pic.width(), y)], Stroke::new(2.0_f32, colour.gamma_multiply(0.85)));
        }
        if hr.clicked() {
            *clicked = Some(pid);
        }
        if let Some(z) = zoom_at {
            // The zoom readout is a button: the whole picture again.
            if ui.interact(z, ui.id().with(("cam-zoom", pid)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                view = View::default();
            }
        }

        // The picture's place: black under it (the game's picture covers it), or why there is none.
        p.rect_filled(pic, 0.0, Color32::BLACK);
        if self.big == Some(pid) {
            p.rect_stroke(pic.expand(1.0), 0.0, Stroke::new(1.0_f32, ACCENT));
        }
        if minimised {
            p.text(pic.center(), Align2::CENTER_CENTER, "minimised: Windows draws no picture of it", FontId::proportional(13.0), DIM);
        } else if shown.is_none() {
            let why = if self.demo > 0 { "demo camera (no game)" } else { "no picture" };
            p.text(pic.center(), Align2::CENTER_CENTER, why, FontId::proportional(13.0), DIM);
        }
        // The mouse on the picture: click to focus, wheel to zoom, drag to look around.
        let r = ui.interact(pic, ui.id().with(("cam-pic", pid)), Sense::click_and_drag());
        if r.hovered() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel.abs() > 0.1 {
                if let Some(m) = r.hover_pos() {
                    let at = (m - pic.min) / pic.size();
                    view = view.zoom_at((wheel * 0.004).exp(), at);
                }
            }
        }
        if r.dragged() && view.z > 1.0 {
            view = view.pan(r.drag_delta() / pic.size());
        }
        if r.clicked() {
            *clicked = Some(pid);
        }
        if view == View::default() {
            self.views.remove(&pid);
        } else {
            self.views.insert(pid, view);
        }
        (pic, view)
    }

    pub fn whole(&mut self) {
        self.views.clear();
    }

    /// Put each live picture where its camera is (pixels of the window), hide the rest.
    pub fn place(&mut self, places: &[(u32, Rect, View)], scale: f32) {
        for (pid, shown) in self.shown.iter_mut() {
            let want = places.iter().find(|(p, _, _)| p == pid).filter(|_| !win::minimised(shown.hwnd)).map(|(_, r, v)| {
                let dest = win::RECT {
                    left: (r.left() * scale).round() as i32,
                    top: (r.top() * scale).round() as i32,
                    right: (r.right() * scale).round() as i32,
                    bottom: (r.bottom() * scale).round() as i32,
                };
                (dest, shown.size.map(|(w, h)| v.source(w, h)))
            });
            if want != shown.placed {
                shown.thumb.place(want.map(|w| w.0), want.and_then(|w| w.1));
                shown.placed = want;
            }
        }
    }

    pub fn keys(&mut self, ctx: &egui::Context, s: &Shared) {
        if ctx.wants_keyboard_input() {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.big = None;
            self.focus = Focus::Manual;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num0) && !i.modifiers.ctrl) {
            self.whole();
        }
        if self.per > 0 && self.big.is_none() {
            let pages = self.pages(s);
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.page = (self.page + 1) % pages;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.page = (self.page + pages - 1) % pages;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Pos2;

    #[test]
    fn zoom_keeps_the_point_under_the_mouse() {
        let v = View::default().zoom_at(2.0, egui::vec2(0.75, 0.25));
        // The point under the mouse was (0.75, 0.25) of the game; it still is.
        assert!((v.cx + (0.75 - 0.5) / v.z - 0.75).abs() < 1e-5);
        assert!((v.cy + (0.25 - 0.5) / v.z - 0.25).abs() < 1e-5);
        let r = v.source(1024, 768);
        assert_eq!((r.right - r.left, r.bottom - r.top), (512, 384));
        assert!(r.left >= 0 && r.top >= 0 && r.right <= 1024 && r.bottom <= 768);
        // Zooming out past whole is whole; panning stops at the edges.
        assert_eq!(v.zoom_at(0.1, egui::vec2(0.5, 0.5)), View::default());
        let p = v.pan(egui::vec2(-5.0, 5.0));
        assert_eq!(p.source(1024, 768).right, 1024);
        assert_eq!(p.source(1024, 768).top, 0);
    }

    #[test]
    fn layouts_fill_the_area() {
        let area = Rect::from_min_size(Pos2::ZERO, egui::vec2(1500.0, 850.0));
        for n in [1, 2, 3, 4, 6, 9, 12, 16] {
            let cells = fit(n, area, HEAD, 4.0 / 3.0);
            assert_eq!(cells.len(), n);
            assert!(cells.iter().all(|c| area.expand(0.5).contains_rect(*c)), "{n}");
        }
        // 12 windows on a wide screen: 4 across, 3 down.
        let cells = fit(12, area, HEAD, 4.0 / 3.0);
        assert!((cells[3].left() - 1125.0).abs() < 1.0 && (cells[4].top() - 283.3).abs() < 1.0, "{:?}", cells[3]);
        // Focus with 11 others: the strip on the right of a wide area, under a tall one.
        let (big, strip) = focus_layout(11, area);
        assert!(big.width() > 1000.0 && strip.iter().all(|c| c.left() >= big.right() - 0.5));
        let tall = Rect::from_min_size(Pos2::ZERO, egui::vec2(900.0, 1000.0));
        let (big, strip) = focus_layout(5, tall);
        assert!(strip.iter().all(|c| c.top() >= big.bottom() - 0.5));
    }
}
