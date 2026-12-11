//! shc-console: every Stronghold Crusader game window live in one window, every game the trainer
//! played readable in words, and how the training runs are going.
//!
//! Three tabs:
//! * Cameras: the pictures are DWM thumbnails: Windows draws each game's own window into a
//!   rectangle of the console, at the screen's rate, with no capturing and no cost to the games.
//!   Clicks never reach a game. The games sit right behind the console (a layered window, which
//!   Windows does not count as covering them, so they keep drawing).
//! * Replays: saved replays, benchmark records and every game of every training run's log, and
//!   one game told in words (timeline, town, goods, buildings); Play puts it in a game window.
//! * Training: the search's charts, several runs side by side, against the human's game.
//! * Why: why each step of a game's plan is there (shctrain/why.py's file): the line of games it
//!   came through, and what each step is worth today.
//!
//! Everything slow (the manager, the files, the logs) happens off the interface thread.
//!
//! Options: --offline (touch no game and no manager: no pictures, no windows moved, no Play),
//! --demo N (offline, with N made-up cameras), --tab cameras|replays|training|why, --why RUN:GAME, --title TEXT, --open FILE|RUN:ID,
//! --no-hide, --runs DIR, --replays DIR, --play (play the opened game once the manager is up),
//! --menu runs|charts|view (that menu drawn open from the start, for a picture),
//! --shot FILE.bmp (save a picture of the window after a few seconds, then close: implies --offline),
//! --story FILE|RUN:ID [--out FILE] (print one game in words and exit),
//! --series RUN [--index DIR] [--out FILE] (index the run's log as the Training tab does, into its
//! own index folder, and print the last points of each chart's series, the time and the memory).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod local;
mod browse;
mod cams;
mod charts;
mod data;
mod frames;
mod man;
mod names;
mod openings;
mod runs;
mod score;
mod shown;
mod story;
mod train;
mod why;
mod win;

use crate::local::RunFile;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText, Stroke};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use data::{commas, Handle, Shared};

pub const BG: Color32 = Color32::from_rgb(0x12, 0x14, 0x18);
pub const PANEL: Color32 = Color32::from_rgb(0x1a, 0x1d, 0x23);
pub const FG: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
pub const DIM: Color32 = Color32::from_rgb(0x8a, 0x8f, 0x98);
pub const ACCENT: Color32 = Color32::from_rgb(0x4a, 0x7d, 0xf0);
pub const TRAIN: Color32 = Color32::from_rgb(0x7e, 0xe0, 0x8a);
pub const RESEARCH: Color32 = Color32::from_rgb(0xff, 0xc8, 0x61);
pub const BAD: Color32 = Color32::from_rgb(0xff, 0x6b, 0x6b);

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Cameras,
    Replays,
    Training,
    Why,
}

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|k| args.get(k + 1).cloned())
}

fn flag(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}

/// "econ2:46640" -> a log game; anything else is a file.
fn key_of(text: &str) -> browse::Key {
    match text.rsplit_once(':') {
        Some((run, id)) if !run.contains(['\\', '/']) && id.parse::<i64>().is_ok() => browse::Key::Game(run.to_string(), id.parse().unwrap_or(0)),
        _ => browse::Key::File(PathBuf::from(text)),
    }
}

struct Console {
    shared: Handle,
    edge_off: Arc<AtomicBool>,
    hwnd: win::HWND,
    tab: Tab,
    cams: cams::Cams,
    browser: browse::Browser,
    charts_tab: charts::ChartsTab,
    why_tab: why::WhyTab,
    board: train::Handle,
    catalog: runs::Handle,
    /// Which runs are listed (both tabs and the top bar).
    shown: shown::Shown,
    offline: bool,
    /// `--play`: play the opened game once it is read and the manager is up.
    autoplay: bool,
    open: Option<browse::Key>,
    shot: Option<(PathBuf, Instant, bool)>,
}

impl Console {
    fn new(cc: &eframe::CreationContext<'_>) -> Console {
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
        // Whatever acts on a click shows the hand: buttons, tabs, chips, sort headers.
        style.visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
        cc.egui_ctx.set_style(style);

        let demo: usize = arg("--demo").and_then(|n| n.parse().ok()).unwrap_or(0);
        let shot = arg("--shot").map(|p| (PathBuf::from(p), Instant::now(), false));
        let offline = flag("--offline") || demo > 0 || shot.is_some();
        let shared: Handle = Arc::new(Mutex::new(Shared::default()));
        let edge_off = Arc::new(AtomicBool::new(true));
        if !offline {
            let ctx = cc.egui_ctx.clone();
            data::poll(shared.clone(), edge_off.clone(), move || ctx.request_repaint());
        }
        let catalog: runs::Handle = Arc::new(Mutex::new(Arc::new(runs::Catalog::default())));
        let ctx = cc.egui_ctx.clone();
        runs::poll(catalog.clone(), move || ctx.request_repaint());
        let board: train::Handle = Arc::new(Mutex::new(Arc::new(train::Board::default())));
        let ctx = cc.egui_ctx.clone();
        train::poll(board.clone(), catalog.clone(), move || ctx.request_repaint());
        let tab = match arg("--tab").as_deref() {
            // The figures first: the live pictures of the games only when asked for.
            Some("replays") => Tab::Replays,
            Some("cameras") => Tab::Cameras,
            Some("why") => Tab::Why,
            Some(_) => Tab::Training,
            None if flag("--cameras") => Tab::Cameras,
            None => Tab::Training,
        };
        Console {
            shared,
            edge_off,
            hwnd: 0,
            tab,
            cams: cams::Cams::new(offline, demo),
            browser: browse::Browser::new(),
            charts_tab: charts::ChartsTab::new(),
            why_tab: why::WhyTab::new(),
            board,
            catalog,
            shown: shown::Shown::load(),
            offline,
            autoplay: flag("--play"),
            open: arg("--open").map(|k| key_of(&k)),
            shot,
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, s: &Shared) {
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            for (text, t, tip) in [
                ("Training", Tab::Training, "How the search is going, run against run (Ctrl+1)"),
                ("Replays", Tab::Replays, "Every game the trainer played, in words, and Play (Ctrl+2)"),
                ("Cameras", Tab::Cameras, "Every game window, live: shown only while this tab is open (Ctrl+3)"),
                ("Why", Tab::Why, "Why each step of a plan is there: the games it came through, and what it is worth today (Ctrl+4)"),
            ] {
                let label = RichText::new(text).size(16.0).strong();
                if ui.selectable_label(self.tab == t, label).on_hover_text(tip).clicked() {
                    self.tab = t;
                }
            }
            ui.separator();
            if let Some(pid) = s.replay_pid {
                let r = ui.label(RichText::new(format!("▶ replay playing in game {pid}")).color(RESEARCH));
                r.on_hover_text(s.replay_note.as_str());
                if ui.add_enabled(!s.busy, egui::Button::new("■ Stop").small()).on_hover_text("Closes the replay's window").clicked() {
                    data::stop(self.shared.clone(), wake(ui.ctx()));
                }
            } else if s.busy {
                ui.label(RichText::new(&s.replay_note).color(DIM));
            }
            self.right_stats(ui, s);
        });
    }

    /// At the right of the top bar: the training run in figures, and the game windows.
    fn right_stats(&self, ui: &mut egui::Ui, s: &Shared) {
        let board: Arc<train::Board> = self.board.lock().unwrap().clone();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(6.0);
            let playing = s.cams.values().filter(|c| c.playing).count();
            let (text, colour) = if self.offline {
                ("offline: no game is touched".to_string(), RESEARCH)
            } else if s.manager_up {
                (format!("{} windows, {} playing", self.cams.count(), playing), DIM)
            } else {
                ("the game manager is not running".to_string(), RESEARCH)
            };
            ui.label(RichText::new(text).color(colour));
            // The run playing now, in its own words (RUN/now.json, written by the trainer after
            // every game): its round, what it is doing and how far it is, and its pace.
            if let Some(n) = now_playing().filter(|n| self.shown.shows(&n.run)) {
                ui.separator();
                let mut figure = |label: &str, value: String, colour: Color32| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(label).color(DIM));
                    ui.label(RichText::new(value).color(colour).strong());
                };
                // Right to left: the last one written is the leftmost.
                if let Some(c) = board.runs.iter().find(|c| c.name == n.run) {
                    figure("best", format!("{:.2}", c.best.0), TRAIN);
                }
                figure("games so far", commas(n.games), FG);
                figure("/ min", if n.phase == "learning" { "-".to_string() } else { format!("{:.0}", n.per_min) }, FG);
                let doing = match n.phase.as_str() {
                    "learning" => "learning from the round".to_string(),
                    "exam" => format!("exam {} / {}", n.played, n.of),
                    "practice" => format!("practice games {} / {}", n.played, n.of),
                    _ => format!("{} / {} games", n.played, n.of),
                };
                figure(&format!("round {}", n.round), doing, FG);
                ui.label(RichText::new(n.run.clone()).color(TRAIN));
            } else if let Some(c) = board.runs.iter().find(|c| self.shown.shows(&c.name)) {
                // No run is playing: the run written to last of the runs listed.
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

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some((path, since, asked)) = self.shot.clone() else { return };
        let images: Vec<Arc<egui::ColorImage>> = ctx.input(|i| {
            i.raw.events.iter().filter_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }).collect()
        });
        if let Some(img) = images.first() {
            let _ = write_bmp(&path, img);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let wait = arg("--shot-after").and_then(|s| s.parse().ok()).unwrap_or(6.0);
        if !asked && since.elapsed().as_secs_f32() > wait {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            self.shot = Some((path, since, true));
        }
        ctx.request_repaint_after(Duration::from_millis(200));
    }
}

fn write_bmp(path: &std::path::Path, img: &egui::ColorImage) -> std::io::Result<()> {
    let (w, h) = (img.size[0], img.size[1]);
    let row = (w * 3).div_ceil(4) * 4;
    let mut out = Vec::with_capacity(54 + row * h);
    let size = (54 + row * h) as u32;
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 24]);
    for y in (0..h).rev() {
        let start = out.len();
        for x in 0..w {
            let c = img.pixels[y * w + x];
            out.extend_from_slice(&[c.b(), c.g(), c.r()]);
        }
        out.resize(start + row, 0);
    }
    std::fs::write(path, out)
}

fn wake(ctx: &egui::Context) -> impl Fn() + Send + 'static {
    let ctx = ctx.clone();
    move || ctx.request_repaint()
}

impl eframe::App for Console {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.hwnd == 0 && !self.offline {
            if let Ok(h) = frame.window_handle() {
                if let RawWindowHandle::Win32(w) = h.as_raw() {
                    self.hwnd = w.hwnd.get();
                    self.cams.hwnd = self.hwnd;
                    win::make_layered(self.hwnd);
                }
            }
        }
        self.screenshot(ctx);
        // A copy, so that nothing below runs with the lock held (Play and Stop take it themselves).
        let mut s: Shared = self.shared.lock().unwrap().clone();
        if self.cams.demo > 0 {
            self.cams.demo_shared(&mut s);
        }
        let cat: Arc<runs::Catalog> = self.catalog.lock().unwrap().clone();
        if let Some(k) = self.open.take() {
            let ready = match &k {
                browse::Key::File(_) => cat.gen > 0,
                browse::Key::Game(run, id) => cat.run(run).is_some_and(|r| r.done() || r.games.last().is_some_and(|g| g.id >= *id)),
            };
            if ready {
                self.browser.open(k, cat.clone(), wake(ctx));
            } else {
                self.open = Some(k);
            }
        }
        self.cams.scan(&s.roles, s.replay_pid);
        self.cams.tick(&s);
        if !ctx.wants_keyboard_input() {
            let pick = ctx.input(|i| {
                if !i.modifiers.command {
                    None
                } else if i.key_pressed(egui::Key::Num1) {
                    Some(Tab::Training)
                } else if i.key_pressed(egui::Key::Num2) {
                    Some(Tab::Replays)
                } else if i.key_pressed(egui::Key::Num3) {
                    Some(Tab::Cameras)
                } else if i.key_pressed(egui::Key::Num4) {
                    Some(Tab::Why)
                } else {
                    None
                }
            });
            if let Some(t) = pick {
                self.tab = t;
            }
        }
        if self.tab == Tab::Cameras {
            self.cams.keys(ctx, &s);
        }

        egui::TopBottomPanel::top("bar").frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(6.0, 6.0))).show(ctx, |ui| {
            self.top_bar(ui, &s);
            if self.tab == Tab::Cameras {
                ui.add_space(2.0);
                let mut edge = self.edge_off.load(Ordering::Relaxed);
                if self.cams.toolbar(ui, &s, &mut edge) {
                    self.edge_off.store(edge, Ordering::Relaxed);
                }
            }
        });
        let places = egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG))
            .show(ctx, |ui| match self.tab {
                Tab::Cameras => self.cams.ui(ui, &s),
                Tab::Replays => {
                    self.browser.ui(ui, ctx, cat.clone(), &s, &self.shared, self.offline, &mut self.shown);
                    Vec::new() // no camera is shown: every live picture is hidden
                }
                Tab::Training => {
                    let board = self.board.lock().unwrap().clone();
                    self.charts_tab.ui(ui, &board, &mut self.shown);
                    Vec::new()
                }
                Tab::Why => {
                    self.why_tab.ui(ui);
                    Vec::new()
                }
            })
            .inner;
        // "Why" asked for from the Training or the Replays tab.
        if let Some((run, game)) = self.charts_tab.open_why.take().or_else(|| self.browser.open_why.take()) {
            self.why_tab.want(run, game);
            self.tab = Tab::Why;
        }
        if self.autoplay && s.manager_up && !s.busy && !self.offline {
            if let Some(st) = self.browser.loaded_play() {
                self.autoplay = false;
                data::play(self.shared.clone(), st, self.browser.speed, wake(ctx), |pid| {
                    if let Some((_, h)) = win::game_windows().into_iter().find(|&(p, _)| p == pid) {
                        win::to_front(h);
                    }
                });
            }
        }
        self.cams.place(&places, ctx.pixels_per_point());
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.cams.release();
        if !self.offline && self.edge_off.load(Ordering::Relaxed) {
            data::restore_edges(&self.shared); // leave the games as they were found
        }
    }
}

/// `--story`: one game in words, without a window (to check what the Replays tab will show).
fn story_cli(what: &str) -> Result<String, String> {
    let t0 = Instant::now();
    let mut out = String::new();
    let story = match key_of(what) {
        browse::Key::File(p) => {
            let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let src = p.to_string_lossy().to_string();
            let (_, run, _) = runs::kind_of(&p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(), v.get("results").is_some());
            let mut st = if v.get("results").is_some() {
                story::from_bench(&v, &src)
            } else if v.get("genome").is_some() {
                story::from_log(&v, "?", None)
            } else {
                story::from_replay(&v, &src)
            };
            runs::settle(&mut st, score::of_run(&run), None);
            st
        }
        browse::Key::Game(run, id) => {
            let dir = runs::runs_dir().ok_or("no runs folder (--runs DIR)")?.join(&run);
            let cache = std::env::temp_dir().join(format!("shc-console-story-{run}.tsv"));
            let mut ix = runs::Index::open(dir.join(RunFile::Games.name()), cache, score::of_run(&run));
            let had = ix.rows.len();
            ix.update(|_| {})?;
            out.push_str(&format!("index: {} games ({} from the cache) in {:.1} s\n", ix.rows.len(), had, t0.elapsed().as_secs_f32()));
            let row = ix.rows.iter().find(|r| r.id == id).ok_or(format!("no game {id} in {run}"))?;
            let e = runs::read_game(&dir, row)?;
            let replays = runs::replays_dir();
            let setup = std::fs::read(replays.join(format!("bot-{run}.json"))).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).and_then(|v| story::Setup::of_replay(&v));
            let mut st = story::from_log(&e, &run, setup.as_ref());
            let saved = replays.join(format!("{run}-g{id:05}.json"));
            if let Ok(b) = std::fs::read(&saved) {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&b) {
                    let mut rp = story::from_replay(&v, &saved.to_string_lossy());
                    runs::settle(&mut rp, st.scale.clone(), None);
                    st = story::merge(st, &rp);
                }
            }
            runs::with_reasons(&mut st, &dir, &run, id);
            st
        }
    };
    out.push_str(&story.to_text());
    if let Some(p) = &story.play {
        out.push_str(&format!("\nplay: {} commands from {}, seed {}, end {}\n", p.cmds.len(), p.from, p.seed, p.end));
        for c in p.cmds.iter().take(6) {
            out.push_str(&format!("  {c}\n"));
        }
    }
    Ok(out)
}

/// `--series`: what the Training tab would draw for one run, without a window (to check the
/// figures against the log). The index goes to --index DIR (a temporary folder by default), never
/// to the running console's own.
fn series_cli(run: &str) -> Result<String, String> {
    use std::fmt::Write as _;
    let t0 = Instant::now();
    let dir = runs::runs_dir().ok_or("no runs folder (--runs DIR)")?.join(run);
    let cache = arg("--index").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("shc-console-series")).join(format!("{run}.tsv"));
    let mut ix = runs::Index::open(dir.join(RunFile::Games.name()), cache, score::of_run(run));
    let had = ix.rows.len();
    ix.update(|_| {})?;
    let read = t0.elapsed();
    let games = Arc::new(std::mem::take(&mut ix.rows));
    let rechecks = std::fs::read_to_string(dir.join(RunFile::Rechecks.name())).map(|t| train::read_rechecks(&t)).unwrap_or_default();
    let t1 = Instant::now();
    let d = train::deep_of(games.clone(), &rechecks);
    let csv = std::fs::read_to_string(man::dir().join(format!("train-{run}.csv"))).ok();
    let c = train::charts_for(run, csv.as_deref(), &games);
    let built = t1.elapsed();
    let (ws, peak, private) = win::memory();
    let mut out = String::new();
    let mb = |b: usize| b as f64 / 1048576.0;
    let _ = writeln!(out, "{run}: {} games indexed ({had} from the cache) in {:.1} s; charts built in {:.0} ms; progress file: {}", games.len(), read.as_secs_f32(), built.as_secs_f64() * 1000.0, if csv.is_some() { "yes" } else { "no" });
    let _ = writeln!(out, "memory: working set {:.0} MB, peak {:.0} MB, private {:.0} MB", mb(ws), mb(peak), mb(private));
    let tail = |name: &str, s: &[[f64; 2]], out: &mut String| {
        let pts: Vec<String> = s.iter().rev().take(4).rev().map(|p| format!("({:.2}, {:.3})", p[0], p[1])).collect();
        let _ = writeln!(out, "{name:<16} {:>5} pts  {}", s.len(), pts.join(" "));
    };
    tail("act_half", &d.act_half, &mut out);
    tail("act_90", &d.act_90, &mut out);
    tail("refused%", &d.refused, &mut out);
    let _ = writeln!(out, "best game        {:?}", d.best_game);
    tail("in_best_people", &d.in_best_people, &mut out);
    tail("in_best_gold", &d.in_best_gold, &mut out);
    tail("in_avg_people", &d.in_avg_people, &mut out);
    tail("in_avg_gold", &d.in_avg_gold, &mut out);
    tail("recheck%", &d.recheck, &mut out);
    let _ = writeln!(out, "rechecks         {} of {} different", d.rechecks.1, d.rechecks.0);
    tail("log_best", &c.log_best, &mut out);
    let _ = writeln!(out, "doublings        {:?}", c.doublings.iter().map(|(g, d)| format!("{g}:{d:+.2}")).collect::<Vec<_>>());
    tail("best_gold%", &c.best_gold, &mut out);
    tail("best_people%", &c.best_people, &mut out);
    tail("avg_gold%", &c.avg_gold, &mut out);
    tail("avg_people%", &c.avg_people, &mut out);
    tail("frontier", &c.frontier, &mut out);
    let _ = writeln!(out, "frontier records {}", c.frontier_marks.len());
    tail("per_1000", &c.per_1000, &mut out);
    tail("best_by_cells", &c.best_by_cells, &mut out);
    tail("new_front%", &c.new_front, &mut out);
    tail("new_behind%", &c.new_behind, &mut out);
    let _ = writeln!(out, "end_dots         {} pts", c.end_dots.len());
    tail("kept%", &c.success, &mut out);
    tail("kept% slow", &c.success_slow, &mut out);
    let _ = writeln!(out, "bursts           {} covering {:.1}% of games, {} of {} new bests inside: {:?}", c.bursts.len(), c.burst_bests.1, c.burst_bests.0, c.bests.len(), c.bursts.iter().take(12).collect::<Vec<_>>());
    // Openings: recorded (openings.jsonl), else worked out from the log; the latest round's.
    let (recorded, rounds) = match std::fs::read_to_string(dir.join(RunFile::Openings.name())) {
        Ok(t) => (true, openings::read(&t)),
        Err(_) => (false, openings::from_rows(&games)),
    };
    if let Some(r) = rounds.last() {
        let _ = writeln!(out, "openings         {} rounds ({}); round {}: {} games, {} openings, mean {:.2}", rounds.len(), if recorded { "recorded" } else { "from the log" }, r.round, r.n(), r.distinct(), r.mean());
        for f in &r.families {
            let _ = writeln!(out, "  {:5.1}%  {:5}  mean {:6.2}  best {:6.2}  {}{}", 100.0 * f.share, f.n, f.mean, f.best, f.name, f.kinds.map(|k| format!(" ({k} openings)")).unwrap_or_default());
        }
    }
    if let Some(v) = std::fs::read(dir.join(RunFile::Insights.name())).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
        let i = train::read_insights(&v);
        let _ = writeln!(out, "insights         {} games, top cut {:.2} ({} / {})", i.games, i.top_cut, i.top_n, i.rest_n);
        let _ = writeln!(out, "  gold           {:?}", i.gold);
        let _ = writeln!(out, "  caps           {:?}", i.caps.as_ref().map(|c| (&c.0, c.1.iter().map(|v| v.last().copied()).collect::<Vec<_>>(), c.2.iter().map(|v| v.last().copied()).collect::<Vec<_>>())));
        for (r, pts) in &i.refusals {
            tail(&format!("  refused {r}"), pts, &mut out);
        }
        let _ = writeln!(out, "  first_change   {:?}", i.first_change);
    }
    Ok(out)
}

impl browse::Browser {
    /// The opened game's way to play, once it is read.
    fn loaded_play(&self) -> Option<story::Play> {
        self.loaded_story().and_then(|s| s.play.clone())
    }
}

/// What a run says it is doing this minute (the trainer's RUN/now.json).
#[derive(Clone)]
struct Now {
    run: String,
    round: i64,
    phase: String,
    played: i64,
    of: i64,
    games: i64,
    per_min: f64,
}

/// The run that wrote its now.json last, if that was in the last three minutes (a learning step
/// writes nothing while it runs: half an hour). Looked up at most every two seconds.
fn now_playing() -> Option<Now> {
    static LAST: Mutex<Option<(Instant, Option<Now>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some((at, n)) = last.as_ref() {
        if at.elapsed() < Duration::from_secs(2) {
            return n.clone();
        }
    }
    let found = (|| {
        let dir = runs::runs_dir()?;
        let mut best: Option<(f64, Now)> = None;
        for e in std::fs::read_dir(dir).ok()?.flatten() {
            let Ok(text) = std::fs::read_to_string(e.path().join(RunFile::Now.name())) else { continue };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
            let t = v["time"].as_f64().unwrap_or(0.0);
            let n = Now {
                run: v["run"].as_str().unwrap_or("").to_string(),
                round: v["round"].as_i64().unwrap_or(0),
                phase: v["phase"].as_str().unwrap_or("").to_string(),
                played: v["played"].as_i64().unwrap_or(0),
                of: v["of"].as_i64().unwrap_or(0),
                games: v["games"].as_i64().unwrap_or(0),
                per_min: v["per_min"].as_f64().unwrap_or(0.0),
            };
            if best.as_ref().map(|b| t > b.0).unwrap_or(true) {
                best = Some((t, n));
            }
        }
        let (t, n) = best?;
        let age = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64() - t;
        (age < if n.phase == "learning" { 1800.0 } else { 180.0 }).then_some(n)
    })();
    *last = Some((Instant::now(), found.clone()));
    found
}

fn main() -> eframe::Result<()> {
    if let Some(run) = arg("--series") {
        let text = series_cli(&run).unwrap_or_else(|e| format!("error: {e}\n"));
        match arg("--out") {
            Some(p) => {
                let _ = std::fs::write(p, text);
            }
            None => print!("{text}"),
        }
        return Ok(());
    }
    if let Some(what) = arg("--story") {
        let text = story_cli(&what).unwrap_or_else(|e| format!("error: {e}\n"));
        match arg("--out") {
            Some(p) => {
                let _ = std::fs::write(p, text);
            }
            None => print!("{text}"),
        }
        return Ok(());
    }
    let title = arg("--title").unwrap_or_else(|| "Stronghold Crusader: console".to_string());
    let mut viewport = egui::ViewportBuilder::default().with_title(title).with_inner_size([1500.0, 900.0]).with_min_inner_size([1040.0, 700.0]);
    if let Some(size) = arg("--size").and_then(|s| s.split_once('x').and_then(|(w, h)| Some([w.parse::<f32>().ok()?, h.parse::<f32>().ok()?]))) {
        viewport = viewport.with_inner_size(size).with_min_inner_size([400.0, 300.0]);
    }
    if flag("--shot") || arg("--shot").is_some() {
        // A picture for checking the layout: out of the way, no focus taken.
        viewport = viewport.with_active(false).with_taskbar(false);
        if let Some((x, y)) = arg("--at").and_then(|s| s.split_once(',').and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?)))) {
            viewport = viewport.with_position([x, y]);
        }
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native("shc-console", options, Box::new(|cc| Ok(Box::new(Console::new(cc)))))
}
