//! The training charts: read from the trainer's progress files (one short line a game,
//! `train-NAME.csv` in the manager's folder), off the interface thread; a run with no progress
//! file left (an old one) is charted from the index of its log (runs.rs), without the parts only
//! the progress file has (what the archive kept, kinds of town, speed).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::{man, runs};

pub const HUMAN_GOLD: f64 = 13_017.0;
pub const HUMAN_PEOPLE: f64 = 304.0;
/// Games in a moving average.
pub const WINDOW: usize = 300;
/// Games the "what works" chart looks back over.
pub const RECENT: usize = 3000;

type Series = Vec<[f64; 2]>;

#[derive(Default)]
pub struct Charts {
    pub name: String,
    /// From the progress file (else from the log's index: no kept share, kinds of town or speed).
    pub full: bool,
    pub modified: Option<SystemTime>,
    pub games: usize,
    pub best: (f64, i64, i64, i64),
    pub per_min: f64,
    pub live: bool,
    pub since_best: usize,
    pub cells: i64,
    pub dots: Series,
    pub best_line: Series,
    pub avg_score: Series,
    pub best_gold: Series,
    pub best_people: Series,
    pub avg_gold: Series,
    pub avg_people: Series,
    pub top_people: Series,
    pub success: Series,
    pub cells_line: Series,
    pub speed: Series,
    /// (operator, share of its games the archive kept, games), most used first.
    pub ops: Vec<(String, f64, usize)>,
}

/// Every run there is a chart of, the one written to last first.
#[derive(Default)]
pub struct Board {
    pub runs: Vec<Arc<Charts>>,
}

pub type Handle = Arc<Mutex<Arc<Board>>>;

struct Row {
    id: f64,
    time: f64,
    score: f64,
    gold: f64,
    people: f64,
    got: bool,
    cells: f64,
    ops: Vec<String>,
}

fn read(text: &str) -> Vec<Row> {
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.splitn(9, ',').collect();
            if f.len() < 9 {
                return None;
            }
            Some(Row {
                id: f[0].parse().ok()?,
                time: f[1].parse().ok()?,
                score: f[2].parse().ok()?,
                gold: f[3].parse().ok()?,
                people: f[4].parse().ok()?,
                got: f[6] != "0",
                cells: f[7].parse().ok()?,
                ops: f[8].split('|').filter(|s| !s.is_empty()).map(str::to_string).collect(),
            })
        })
        .collect()
}

fn charts_of(name: String, rows: &[Row]) -> Charts {
    let mut c = Charts { name, games: rows.len(), ..Default::default() };
    let n = rows.len();
    if n == 0 {
        return c;
    }
    let thin = n.div_ceil(1200).max(1);
    let thin_dots = n.div_ceil(4000).max(1);
    let (mut best, mut sum, mut sum_g, mut sum_p, mut wins) = (-1.0f64, 0.0, 0.0, 0.0, 0usize);
    let mut last_best = 0usize;
    for (i, r) in rows.iter().enumerate() {
        if r.score > best {
            best = r.score;
            last_best = i;
            c.best = (r.score, r.gold as i64, r.people as i64, r.id as i64);
            for (line, v) in [(&mut c.best_line, r.score), (&mut c.best_gold, 100.0 * r.gold / HUMAN_GOLD), (&mut c.best_people, 100.0 * r.people / HUMAN_PEOPLE)] {
                if let Some(&[_, was]) = line.last() {
                    line.push([r.id, was]); // a step, not a slope
                }
                line.push([r.id, v]);
            }
        }
        sum += r.score;
        sum_g += r.gold;
        sum_p += r.people;
        wins += r.got as usize;
        if i >= WINDOW {
            let o = &rows[i - WINDOW];
            sum -= o.score;
            sum_g -= o.gold;
            sum_p -= o.people;
            wins -= o.got as usize;
        }
        let w = (i + 1).min(WINDOW) as f64;
        if i % thin_dots == 0 {
            c.dots.push([r.id, r.score]);
        }
        if i + 1 >= WINDOW.min(n) && (i % thin == 0 || i + 1 == n) {
            c.avg_score.push([r.id, sum / w]);
            c.avg_gold.push([r.id, 100.0 * sum_g / w / HUMAN_GOLD]);
            c.avg_people.push([r.id, 100.0 * sum_p / w / HUMAN_PEOPLE]);
            c.success.push([r.id, 100.0 * wins as f64 / w]);
            c.cells_line.push([r.id, r.cells]);
            let from = i + 1 - (i + 1).min(WINDOW);
            c.top_people.push([r.id, rows[from..=i].iter().map(|r| r.people).fold(0.0, f64::max)]);
            // Games a minute, where the clock was noted on both ends of the window.
            if let Some(k) = (from..i).find(|&k| rows[k].time > 0.0) {
                if r.time - rows[k].time > 20.0 {
                    c.speed.push([r.id, 60.0 * (i - k) as f64 / (r.time - rows[k].time)]);
                }
            }
        }
    }
    let end = rows[n - 1].id;
    for line in [&mut c.best_line, &mut c.best_gold, &mut c.best_people] {
        if let Some(&[_, v]) = line.last() {
            line.push([end, v]);
        }
    }
    c.since_best = n - 1 - last_best;
    c.cells = rows[n - 1].cells as i64;
    c.per_min = c.speed.last().map(|p| p[1]).unwrap_or(0.0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    c.live = now - rows[n - 1].time < 60.0;
    let mut ops: HashMap<&str, (usize, usize)> = HashMap::new();
    for r in &rows[n - n.min(RECENT)..] {
        for o in &r.ops {
            let e = ops.entry(o.as_str()).or_default();
            e.0 += 1;
            e.1 += r.got as usize;
        }
    }
    let mut ops: Vec<(String, f64, usize)> = ops.into_iter().filter(|(_, (n, _))| *n >= 20).map(|(k, (n, w))| (k.to_string(), 100.0 * w as f64 / n as f64, n)).collect();
    ops.sort_by(|a, b| b.1.total_cmp(&a.1));
    ops.truncate(18);
    c.ops = ops;
    c
}

fn from_index(games: &[runs::GameRow]) -> Vec<Row> {
    games
        .iter()
        .filter(|g| g.id >= 0)
        .map(|g| Row { id: g.id as f64, time: 0.0, score: g.score as f64, gold: g.gold as f64, people: g.people as f64, got: false, cells: 0.0, ops: Vec::new() })
        .collect()
}

/// Keep the charts up to date until the program ends: every progress file, and the runs of the
/// catalog that have none.
pub fn poll(handle: Handle, catalog: runs::Handle, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let mut seen: HashMap<String, (u64, Option<SystemTime>, bool)> = HashMap::new();
        let mut charts: HashMap<String, Arc<Charts>> = HashMap::new();
        loop {
            let mut changed = false;
            let mut csv: Vec<String> = Vec::new();
            if let Ok(rd) = std::fs::read_dir(man::dir()) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    let Some(run) = name.strip_prefix("train-").and_then(|n| n.strip_suffix(".csv")).map(str::to_string) else { continue };
                    let Ok(m) = e.metadata() else { continue };
                    csv.push(run.clone());
                    let key = (m.len(), m.modified().ok(), true);
                    if seen.get(&run) != Some(&key) {
                        if let Ok(text) = std::fs::read_to_string(e.path()) {
                            let mut c = charts_of(run.clone(), &read(&text));
                            c.full = true;
                            c.modified = key.1;
                            charts.insert(run.clone(), Arc::new(c));
                            seen.insert(run, key);
                            changed = true;
                        }
                    }
                }
            }
            let cat = catalog.lock().unwrap().clone();
            for r in &cat.runs {
                if csv.contains(&r.name) {
                    continue;
                }
                let key = (r.games.len() as u64, r.modified, false);
                if seen.get(&r.name) != Some(&key) {
                    let mut c = charts_of(r.name.clone(), &from_index(&r.games));
                    c.live = r.live();
                    c.modified = r.modified;
                    charts.insert(r.name.clone(), Arc::new(c));
                    seen.insert(r.name.clone(), key);
                    changed = true;
                }
            }
            if changed {
                let mut all: Vec<Arc<Charts>> = charts.values().filter(|c| c.games > 0).cloned().collect();
                all.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.name.cmp(&b.name)));
                *handle.lock().unwrap() = Arc::new(Board { runs: all });
                wake();
            }
            std::thread::sleep(Duration::from_millis(3000));
        }
    });
}
