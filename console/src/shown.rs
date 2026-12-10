//! Which runs the console lists: one setting for the Training tab's run chips, the Replays tab's
//! run buttons (and its "All") and the top bar. A hidden run's files are never touched: it is only
//! not listed, and "Runs ⏷" shows it again.
//!
//! Kept in %LOCALAPPDATA%\shc-console\shown-runs.json, beside training-layout.json:
//! {"version": 1, "hidden": ["econ3", "econ4"]}. A run not named there is shown, so a new run
//! shows up by itself; no file (or one that does not read) shows every run.

use std::collections::BTreeSet;
use std::path::PathBuf;

use eframe::egui::{self, Color32, RichText};

use crate::DIM;

pub struct Shown {
    hidden: BTreeSet<String>,
    /// Bumped at each change (lists made from it know to be made again).
    pub gen: u64,
    /// Where it is kept (None: nowhere, for the tests).
    file: Option<PathBuf>,
}

/// The file: {"version": 1, "hidden": [names]}.
pub fn to_json(hidden: &BTreeSet<String>) -> String {
    serde_json::json!({ "version": 1, "hidden": hidden.iter().collect::<Vec<_>>() }).to_string()
}

/// A file's hidden runs; None when it does not read (then every run is shown).
pub fn parse(text: &str) -> Option<BTreeSet<String>> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    if v["version"].as_u64() != Some(1) {
        return None;
    }
    Some(v["hidden"].as_array()?.iter().filter_map(|n| n.as_str()).map(str::to_string).collect())
}

fn path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    base.join("shc-console").join("shown-runs.json")
}

impl Shown {
    pub fn load() -> Shown {
        let hidden = std::fs::read_to_string(path()).ok().and_then(|t| parse(&t)).unwrap_or_default();
        Shown { hidden, gen: 1, file: Some(path()) }
    }

    /// Every run shown, kept nowhere.
    #[cfg(test)]
    pub fn unsaved() -> Shown {
        Shown { hidden: BTreeSet::new(), gen: 1, file: None }
    }

    pub fn shows(&self, name: &str) -> bool {
        !self.hidden.contains(name)
    }

    pub fn set(&mut self, name: &str, on: bool) {
        let changed = if on { self.hidden.remove(name) } else { self.hidden.insert(name.to_string()) };
        if changed {
            self.gen += 1;
            if let Some(p) = &self.file {
                if let Some(d) = p.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(p, to_json(&self.hidden));
            }
        }
    }

    /// "Runs ⏷": every run found (name, colour, a note), a tick each to list it or not.
    pub fn menu(&mut self, ui: &mut egui::Ui, open: &mut bool, runs: &[(String, Color32, String)]) {
        let hidden = runs.iter().filter(|r| !self.shows(&r.0)).count();
        let label = if hidden > 0 { format!("Runs ({} hidden)", hidden) } else { "Runs".to_string() };
        dropdown(ui, "runs-menu", &label, open, "Which runs are listed here and on the other tabs (nothing is deleted)", |ui| {
            ui.set_max_width(380.0);
            ui.label(RichText::new("Listed runs (a hidden run's files stay where they are)").color(DIM).small());
            ui.add_space(2.0);
            for (name, col, note) in runs {
                let mut on = self.shows(name);
                let text = RichText::new(format!("■ {name}")).color(if on { *col } else { DIM });
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut on, text).changed() {
                        self.set(name, on);
                    }
                    if !note.is_empty() {
                        ui.label(RichText::new(note).color(DIM).small());
                    }
                });
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                if ui.small_button("Show all").clicked() {
                    for (name, _, _) in runs {
                        self.set(name, true);
                    }
                }
            });
        });
    }
}

/// A button "LABEL ⏷" with a panel under it while `open`: the button or Esc closes it, and so does
/// a click anywhere outside the panel.
pub fn dropdown(ui: &mut egui::Ui, id: &str, label: &str, open: &mut bool, hover: &str, body: impl FnOnce(&mut egui::Ui)) {
    let r = ui.add(egui::Button::new(format!("{label} ⏷")).selected(*open)).on_hover_text(hover);
    if r.clicked() {
        *open = !*open;
    }
    if !*open {
        return;
    }
    let area = egui::Area::new(egui::Id::new(("dropdown", id)))
        .order(egui::Order::Foreground)
        .fixed_pos(r.rect.left_bottom() + egui::vec2(0.0, 4.0))
        .constrain(true)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(ui.ctx().screen_rect().width() - 40.0);
                body(ui);
            });
        });
    let outside = ui.input(|i| i.pointer.any_click() && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !r.rect.contains(p)));
    if outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *open = false;
    }
}

/// `--menu NAME`: that menu drawn open from the start (to take a picture of it).
pub fn opened(name: &str) -> bool {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == "--menu").and_then(|k| args.get(k + 1)).is_some_and(|m| m == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shown_runs_file() {
        let h: BTreeSet<String> = ["econ3", "econ4"].iter().map(|s| s.to_string()).collect();
        assert_eq!(parse(&to_json(&h)), Some(h));
        assert_eq!(parse("{\"version\":1,\"hidden\":[]}"), Some(BTreeSet::new()));
        // Broken or strange files: every run shown (None), never a panic; non-names are passed over.
        for bad in ["", "not json", "{}", "{\"version\":2,\"hidden\":[\"a\"]}", "{\"version\":1,\"hidden\":7}"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(parse("{\"version\":1,\"hidden\":[\"a\",3,null]}").map(|s| s.len()), Some(1));
    }
}
