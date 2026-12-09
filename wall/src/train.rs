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
    /// Every game, for the read-outs (in id order).
    pub recs: Vec<Rec>,
    /// Gold and people of each game (thinned like `dots`).
    pub gold_dots: Series,
    pub people_dots: Series,
    /// Each new best: (game, score, its changes).
    pub bests: Vec<(f64, f64, String)>,
    /// Games at which the run was started again (resumed), or stood still for a long time.
    pub restarts: Vec<f64>,
    /// What made the bests: (change, new bests it was part of, score gained in them).
    pub best_ops: Vec<(String, usize, f64)>,
}

/// One game, as the progress file (or the log's index) has it.
#[derive(Clone, Debug, Default)]
pub struct Rec {
    pub id: f64,
    /// Unix seconds (0: not known: a game from before the run was last started).
    pub time: f64,
    pub score: f64,
    pub gold: f64,
    pub people: f64,
    pub peak: f64,
    /// 2: a new kind of town, 1: a better one of its kind, 0: not kept, -1: not known.
    pub got: i8,
    pub cells: f64,
    pub ops: String,
}

impl Charts {
    /// The game nearest to `id`.
    pub fn at(&self, id: f64) -> Option<&Rec> {
        if self.recs.is_empty() {
            return None;
        }
        let k = self.recs.partition_point(|r| r.id < id);
        let a = k.saturating_sub(1);
        let b = k.min(self.recs.len() - 1);
        Some(if (self.recs[a].id - id).abs() <= (self.recs[b].id - id).abs() { &self.recs[a] } else { &self.recs[b] })
    }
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
    peak: f64,
    people: f64,
    got: bool,
    got_code: i8,
    cells: f64,
    ops: Vec<String>,
}

/// The progress file's lines, its columns found by their names in the header (columns added
/// later are passed over; id, score, gold and people are needed, the rest is optional).
fn read(text: &str) -> Vec<Row> {
    let mut lines = text.lines();
    let head: Vec<&str> = lines.next().unwrap_or("").split(',').map(str::trim).collect();
    let col = |name: &str| head.iter().position(|h| *h == name);
    let (Some(id), Some(score), Some(gold), Some(people)) = (col("id"), col("score"), col("gold"), col("people")) else {
        return Vec::new();
    };
    let (time, peak, got, cells, ops) = (col("time"), col("peak"), col("got"), col("cells"), col("ops"));
    lines
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            let num = |k: Option<usize>| k.and_then(|k| f.get(k)).and_then(|v| v.trim().parse::<f64>().ok());
            Some(Row {
                id: num(Some(id))?,
                time: num(time).unwrap_or(0.0),
                score: num(Some(score))?,
                gold: num(Some(gold))?,
                people: num(Some(people))?,
                peak: num(peak).unwrap_or(-1.0),
                got: num(got).unwrap_or(0.0) as i8 != 0,
                got_code: num(got).unwrap_or(0.0) as i8,
                cells: num(cells).unwrap_or(0.0),
                ops: ops.and_then(|k| f.get(k)).map(|o| o.split('|').filter(|s| !s.is_empty()).map(str::to_string).collect()).unwrap_or_default(),
            })
        })
        .collect()
}

fn charts_of(name: String, rows: &[Row], full: bool) -> Charts {
    let mut c = Charts { name, games: rows.len(), full, ..Default::default() };
    let n = rows.len();
    if n == 0 {
        return c;
    }
    let thin = n.div_ceil(1200).max(1);
    let thin_dots = n.div_ceil(4000).max(1);
    let (mut best, mut sum, mut sum_g, mut sum_p, mut wins) = (-1.0f64, 0.0, 0.0, 0.0, 0usize);
    let mut last_best = 0usize;
    for (i, r) in rows.iter().enumerate() {
        c.recs.push(Rec {
            id: r.id,
            time: r.time,
            score: r.score,
            gold: r.gold,
            people: r.people,
            peak: if r.peak >= 0.0 { r.peak } else { r.people },
            got: if full { r.got_code } else { -1 },
            cells: r.cells,
            ops: r.ops.join(" "),
        });
        if i > 0 && r.time > 0.0 && (rows[i - 1].time == 0.0 || r.time - rows[i - 1].time > 900.0) {
            c.restarts.push(r.id);
        }
        if r.score > best {
            if best >= 0.0 {
                let gain = r.score - best;
                for o in &r.ops {
                    match c.best_ops.iter_mut().find(|b| &b.0 == o) {
                        Some(b) => {
                            b.1 += 1;
                            b.2 += gain;
                        }
                        None => c.best_ops.push((o.clone(), 1, gain)),
                    }
                }
            }
            c.bests.push((r.id, r.score, r.ops.join(" ")));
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
            c.gold_dots.push([r.id, r.gold]);
            c.people_dots.push([r.id, r.people]);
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
    c.best_ops.sort_by(|a, b| b.2.total_cmp(&a.2));
    c.best_ops.truncate(18);
    c
}

fn from_index(games: &[runs::GameRow]) -> Vec<Row> {
    games
        .iter()
        .filter(|g| g.id >= 0)
        .map(|g| Row { id: g.id as f64, time: 0.0, score: g.score as f64, gold: g.gold as f64, people: g.people as f64, peak: g.peak as f64, got: false, got_code: 0, cells: 0.0, ops: g.ops.split(' ').filter(|o| !o.is_empty()).map(str::to_string).collect() })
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
                            let mut c = charts_of(run.clone(), &read(&text), true);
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
                    let mut c = charts_of(r.name.clone(), &from_index(&r.games), false);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_progress_file_by_its_header() {
        // Columns in another order, one unknown, and a restart (time 0 before it).
        let text = "id,score,gold,people,extra,time,got,cells,ops,peak\n0,5,2900,4,x,0,2,1,random,10\n1,6,3000,5,x,0,0,1,tweak,10\n2,7,3100,6,y,1700000000,1,2,aim_food|resite,12\n3,6.5,3000,6,y,1700000003,0,2,,12\nbad line\n";
        let rows = read(text);
        assert_eq!(rows.len(), 4);
        let c = charts_of("r".into(), &rows, true);
        assert_eq!(c.games, 4);
        assert_eq!(c.best.0, 7.0);
        assert_eq!(c.bests.iter().map(|b| b.0).collect::<Vec<_>>(), vec![0.0, 1.0, 2.0]);
        assert_eq!(c.restarts, vec![2.0]);
        let r = c.at(2.4).unwrap();
        assert_eq!((r.id, r.gold, r.peak, r.got, r.ops.as_str()), (2.0, 3100.0, 12.0, 1, "aim_food resite"));
        assert_eq!(c.best_ops[0].0, "tweak");
        assert!(c.best_ops.iter().any(|b| b.0 == "resite" && b.1 == 1));
        // Without the needed columns: nothing, rather than wrong numbers.
        assert!(read("a,b\n1,2\n").is_empty());
    }
}
