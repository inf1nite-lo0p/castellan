//! This PC's settings and the names of the files the console reads, each in one place.
//!
//! Settings come from the repository's `local.env` (NAME=value lines; `tools/setup.sh` writes it,
//! `trainer/shcbot/local.py` is the trainer's reader of the same file); a variable of the same
//! name in the environment wins. File names are an enum, so a file is named once: a rename is one
//! edit here, and a name that does not exist does not compile.
use std::path::{Path, PathBuf};

/// A setting of `local.env`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// The trainer's runs\train folder as Windows sees it.
    Runs,
    /// The repository's replays folder, when it is not beside the program.
    Replays,
    /// Where the console keeps its indexes, when not under %LOCALAPPDATA%.
    Index,
}

impl Setting {
    pub const fn name(self) -> &'static str {
        match self {
            Setting::Runs => "SHC_RUNS",
            Setting::Replays => "SHC_REPLAYS",
            Setting::Index => "SHC_INDEX",
        }
    }

    /// The setting's value: the environment's, else the file's.
    pub fn get(self) -> Option<String> {
        std::env::var(self.name()).ok().filter(|v| !v.is_empty()).or_else(|| from_file(self.name()))
    }
}

/// The repository's root: the nearest folder above the program that holds `local.env` or the
/// workspace's `Cargo.lock` beside a `console` folder.
pub fn repo() -> Option<PathBuf> {
    let mut at = std::env::current_exe().ok();
    while let Some(p) = at {
        if p.join(LOCAL_ENV).is_file() || (p.join("console").is_dir() && p.join("trainer").is_dir()) {
            return Some(p);
        }
        at = p.parent().map(Path::to_path_buf);
    }
    None
}

const LOCAL_ENV: &str = "local.env";

fn from_file(name: &str) -> Option<String> {
    let text = std::fs::read_to_string(repo()?.join(LOCAL_ENV)).ok()?;
    parse(&text, name)
}

/// One NAME=value line of a settings file (`#` starts a comment).
fn parse(text: &str, name: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == name)
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// A file of a training run's folder (written by the trainer: `trainer/shctrain`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunFile {
    /// Every game: seed, actions, score. One JSON line a game.
    Games,
    /// One line a round of a learning run.
    Rounds,
    /// The run's settings, with how its score is counted.
    Settings,
    /// Games played again to check a score.
    Rechecks,
    /// The families the run's games fall into by what is built first.
    Openings,
    /// The trainer's notes on a run's charts.
    Insights,
    /// The town at checkpoints, one gzip member a game.
    Frames,
    /// The tax income of each tax setting, a line a game.
    Taxed,
    /// What the trainer is doing right now.
    Now,
    /// The games a plan search kept as milestones.
    Milestones,
    /// A plan search's best game.
    Best,
}

impl RunFile {
    pub const fn name(self) -> &'static str {
        match self {
            RunFile::Games => "games.jsonl",
            RunFile::Rounds => "rounds.jsonl",
            RunFile::Settings => "settings.json",
            RunFile::Rechecks => "rechecks.jsonl",
            RunFile::Openings => "openings.jsonl",
            RunFile::Insights => "insights.json",
            RunFile::Frames => "frames.jsonl.gz",
            RunFile::Taxed => "taxed.jsonl",
            RunFile::Now => "now.json",
            RunFile::Milestones => "milestones.jsonl",
            RunFile::Best => "best.json",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_settings_file_is_read_by_name() {
        let text = "# a comment\nSHC_RUNS = \\\\wsl.localhost\\x\\runs\\train\nEMPTY=\n#SHC_INDEX=no\n";
        assert_eq!(parse(text, "SHC_RUNS").as_deref(), Some(r"\\wsl.localhost\x\runs\train"));
        assert_eq!(parse(text, "EMPTY"), None);
        assert_eq!(parse(text, "SHC_INDEX"), None);
    }
}
