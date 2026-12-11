//! The training charts: read from the trainer's progress files (one short line a game,
//! `train-NAME.csv` in the manager's folder), off the interface thread; a run with no progress
//! file left (an old one) is charted from the index of its log (runs.rs), without the parts only
//! the progress file has (what the archive kept, kinds of town, speed).

use crate::local::RunFile;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::{man, runs};

/// Your game's gold and people (the "% of your game" charts).
pub const HUMAN_GOLD: f64 = crate::score::YOUR_GOLD;
pub const HUMAN_PEOPLE: f64 = crate::score::YOUR_PEOPLE;
/// Games in a moving average.
pub const WINDOW: usize = 300;
/// Games the "what works" chart looks back over.
pub const RECENT: usize = 3000;
/// Games the "progress per 1,000 games" chart looks back over.
pub const SLOPE: usize = 1000;
/// Games in the people-against-gold scatter.
pub const SCATTER: usize = 2000;
/// The least time between two rebuilds of a run's log charts (a live run adds a game a second).
pub const DEEP_EVERY: Duration = Duration::from_secs(8);

type Series = Vec<[f64; 2]>;

#[derive(Default, Clone)]
pub struct Charts {
    pub name: String,
    /// How the run counts its score (its settings.json block).
    pub scale: Arc<crate::score::Scale>,
    /// A plan search's progress file: what its archive kept and the kinds of town (a run that
    /// learns by playing writes none of it: its kept share and kinds are all zero).
    pub archive: bool,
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
    /// The score chart on a log axis of games: x = log10(game) (game 0 at 0).
    pub log_dots: Series,
    pub log_best: Series,
    pub log_avg: Series,
    pub log_marks: Series,
    /// Score the best gained in each doubling of games: (games at its end, gain), oldest first.
    pub doublings: Vec<(f64, f64)>,
    /// The largest town (peak people) so far, a step line; and each new record.
    pub frontier: Series,
    pub frontier_marks: Series,
    /// Score the best gained over the last 1,000 games.
    pub per_1000: Series,
    /// The best score so far against the kinds of town found then (progress file only).
    pub best_by_cells: Series,
    /// Share of the last 300 games that kept a new kind of town that also set a record (people or
    /// score), and a new kind that did not (progress file only).
    pub new_front: Series,
    pub new_behind: Series,
    /// People (x) and gold (y) at the end of the last 2,000 games.
    pub end_dots: Series,
    /// The kept share's slow average (last 3,000 games), %, beside `success` (progress file only).
    pub success_slow: Series,
    /// Bursts: stretches of games (first, last) where the kept share ran well above its slow
    /// average (see `bursts_of`).
    pub bursts: Vec<(f64, f64)>,
    /// New bests inside the bursts, and the share of games the bursts cover (%).
    pub burst_bests: (usize, f64),
}

/// Games in the kept share's slow average.
pub const SLOW: usize = 3000;

/// Bursts of finding: game i is in one when the share of the last 300 games the archive kept is
/// at least 1.5 times its average over the last 3,000 and at least 1 point above it (from game 600
/// on). Stretches less than 150 games apart are joined; stretches shorter than 100 games dropped.
/// `kept[i]`: game i was kept. Returns (first, last) indexes.
pub fn bursts_of(kept: &[bool]) -> Vec<(usize, usize)> {
    let (mut fast, mut slow) = (0usize, 0usize);
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for i in 0..kept.len() {
        fast += kept[i] as usize;
        slow += kept[i] as usize;
        if i >= WINDOW {
            fast -= kept[i - WINDOW] as usize;
        }
        if i >= SLOW {
            slow -= kept[i - SLOW] as usize;
        }
        if i < 2 * WINDOW {
            continue;
        }
        let f = 100.0 * fast as f64 / WINDOW as f64;
        let s = 100.0 * slow as f64 / (i + 1).min(SLOW) as f64;
        if f >= 1.5 * s && f - s >= 1.0 {
            match runs.last_mut() {
                Some(r) if i - r.1 < 150 => r.1 = i,
                _ => runs.push((i, i)),
            }
        }
    }
    runs.retain(|r| r.1 - r.0 + 1 >= 100);
    runs
}

/// x of a game on a log axis.
pub fn log_x(id: f64) -> f64 {
    id.max(1.0).log10()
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

/// What only a run's log has (runs.rs keeps it in its index), and its re-checks.
#[derive(Default)]
pub struct Deep {
    /// The ticks by which half and 90% of a game's lane steps had run, average of the last 300.
    pub act_half: Series,
    pub act_90: Series,
    /// Share of a plan's steps the game refused (failed / steps), average of the last 300, %.
    pub refused: Series,
    /// Inside a game (x = tick): the best game's people and gold at each checkpoint, and the
    /// average of the last 300 games.
    pub best_game: Option<i64>,
    pub in_best_people: Series,
    pub in_best_gold: Series,
    pub in_avg_people: Series,
    pub in_avg_gold: Series,
    /// Re-checks (rechecks.jsonl, x = the game they came after): the share so far that came out
    /// different, %; each one that did; and (all, different).
    pub recheck: Series,
    pub recheck_diff: Series,
    pub rechecks: (usize, usize),
    /// The index, for the read-outs.
    pub games: Arc<Vec<runs::GameRow>>,
}

impl Deep {
    pub fn game(&self, id: i64) -> Option<&runs::GameRow> {
        // In id order but for the lines that did not read (id -1): then a search through all.
        match self.games.binary_search_by_key(&id, |g| g.id) {
            Ok(k) => Some(&self.games[k]),
            Err(_) => self.games.iter().find(|g| g.id == id),
        }
    }
}

/// A run's log charts, from its index. Games that lack a figure (older logs) add no point there.
pub fn deep_of(games: Arc<Vec<runs::GameRow>>, rechecks: &[(f64, bool)]) -> Deep {
    let mut d = Deep::default();
    // (His own games: practice games are not his play.)
    let rows: Vec<&runs::GameRow> = games.iter().filter(|g| g.id >= 0 && !g.practice).collect();
    let n = rows.len();
    let thin = n.div_ceil(1200).max(1);
    // A moving average over the last 300 games that have the figure.
    struct Avg {
        vals: std::collections::VecDeque<f64>,
        sum: f64,
    }
    impl Avg {
        fn add(&mut self, v: f64) -> f64 {
            self.vals.push_back(v);
            self.sum += v;
            if self.vals.len() > WINDOW {
                self.sum -= self.vals.pop_front().unwrap_or(0.0);
            }
            self.sum / self.vals.len() as f64
        }
    }
    let mut avgs: Vec<Avg> = (0..3).map(|_| Avg { vals: Default::default(), sum: 0.0 }).collect();
    for (i, g) in rows.iter().enumerate() {
        let show = i % thin == 0 || i + 1 == n;
        let x = g.id as f64;
        if g.act[0] >= 0 && g.act[1] >= 0 {
            let (h, t) = (avgs[0].add(g.act[0] as f64), avgs[1].add(g.act[1] as f64));
            if show {
                d.act_half.push([x, h]);
                d.act_90.push([x, t]);
            }
        }
        if g.steps > 0 && g.failed >= 0 {
            let v = avgs[2].add(100.0 * g.failed as f64 / g.steps as f64);
            if show {
                d.refused.push([x, v]);
            }
        }
    }
    // The best game (the first of the highest score) with its checkpoints.
    let has = |g: &&&runs::GameRow| g.checks.iter().any(|c| c[1] >= 0);
    if let Some(b) = rows.iter().filter(has).fold(None::<&&runs::GameRow>, |a, g| if a.is_none_or(|a| g.score > a.score) { Some(g) } else { a }) {
        d.best_game = Some(b.id);
        for (k, c) in b.checks.iter().enumerate() {
            let t = ((k + 1) as i64 * runs::CHECK_TICKS) as f64;
            if c[1] >= 0 {
                d.in_best_people.push([t, c[1] as f64]);
                d.in_best_gold.push([t, c[0] as f64]);
            }
        }
    }
    let last: Vec<&&runs::GameRow> = rows.iter().rev().filter(has).take(WINDOW).collect();
    for k in 0..runs::CHECKS {
        let t = ((k + 1) as i64 * runs::CHECK_TICKS) as f64;
        let at: Vec<[i32; 2]> = last.iter().map(|g| g.checks[k]).filter(|c| c[1] >= 0).collect();
        if !at.is_empty() {
            let m = at.len() as f64;
            d.in_avg_people.push([t, at.iter().map(|c| c[1] as f64).sum::<f64>() / m]);
            d.in_avg_gold.push([t, at.iter().map(|c| c[0] as f64).sum::<f64>() / m]);
        }
    }
    let mut diff = 0usize;
    for (k, &(after, differs)) in rechecks.iter().enumerate() {
        diff += differs as usize;
        let share = 100.0 * diff as f64 / (k + 1) as f64;
        d.recheck.push([after, share]);
        if differs {
            d.recheck_diff.push([after, share]);
        }
    }
    d.rechecks = (rechecks.len(), diff);
    d.games = games;
    d
}

/// rechecks.jsonl: (the game it came after, whether it came out different from what was logged),
/// in the order of the games.
pub fn read_rechecks(text: &str) -> Vec<(f64, bool)> {
    let mut out: Vec<(f64, bool)> = text
        .lines()
        .filter_map(|l| {
            let v: serde_json::Value = serde_json::from_str(l).ok()?;
            let (was, now) = (v["was"].as_array()?, v["score"].as_array()?);
            // Gold and people (the score follows from them).
            let tail = |a: &Vec<serde_json::Value>| a.iter().rev().take(2).map(|x| x.as_f64()).collect::<Option<Vec<f64>>>();
            Some((v["after"].as_f64()?, tail(was)? != tail(now)?))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// The human's game: the ticks by which half and 90% of its commands had run.
pub fn human_act(replay: &serde_json::Value) -> Option<[f64; 2]> {
    let mut t: Vec<i64> = replay["results"].as_array()?.iter().filter_map(|r| r["tick"].as_i64()).collect();
    t.sort_unstable();
    if t.is_empty() {
        return None;
    }
    Some([runs::tick_share(&t, 50) as f64, runs::tick_share(&t, 90) as f64])
}

/// What tools/insights.py found in a run's detail (insights.json beside its log). Every part is
/// optional: a run without frames has only `first_change`.
#[derive(Default, Debug)]
pub struct Insights {
    pub games: usize,
    pub top_cut: f64,
    pub top_n: usize,
    pub rest_n: usize,
    /// (labels, top 5%, the rest): average gold per game by where it came from (+) and went (-).
    pub gold: Option<(Vec<String>, Vec<f64>, Vec<f64>)>,
    /// (series, top, rest), each a value per checkpoint (NaN: not known): x = INSIGHT_TICKS.
    pub caps: Option<(Vec<String>, Vec<Vec<f64>>, Vec<Vec<f64>>)>,
    pub popularity: Option<(Vec<String>, Vec<Vec<f64>>, Vec<Vec<f64>>)>,
    /// (building kinds, per game in the top 5%, per game in the rest).
    pub buildings: Option<(Vec<String>, Vec<f64>, Vec<f64>)>,
    /// (reason, share of steps refused for it over games, %).
    pub refusals: Vec<(String, Series)>,
    /// (band of ticks, children, % kept, % a new kind, new bests).
    pub first_change: Vec<(String, usize, f64, f64, usize)>,
}

/// The checkpoints of the insights' series.
pub fn insight_ticks() -> Vec<f64> {
    (1..=runs::CHECKS).map(|k| (k as i64 * runs::CHECK_TICKS) as f64).collect()
}

/// insights.json, as tools/insights.py writes it. Whatever does not read is left out.
pub fn read_insights(v: &serde_json::Value) -> Insights {
    use serde_json::Value;
    let nums = |v: &Value| -> Vec<f64> { v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default() };
    let strs = |v: &Value| -> Vec<String> { v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default() };
    let table = |v: &Value, names: &str| -> Option<(Vec<String>, Vec<Vec<f64>>, Vec<Vec<f64>>)> {
        let s = strs(&v[names]);
        let t: Vec<Vec<f64>> = v["top"].as_array()?.iter().map(nums).collect();
        let r: Vec<Vec<f64>> = v["rest"].as_array()?.iter().map(nums).collect();
        (!s.is_empty() && t.len() == s.len() && r.len() == s.len()).then_some((s, t, r))
    };
    let pair = |v: &Value, names: &str| -> Option<(Vec<String>, Vec<f64>, Vec<f64>)> {
        let (s, t, r) = (strs(&v[names]), nums(&v["top"]), nums(&v["rest"]));
        (!s.is_empty() && t.len() == s.len() && r.len() == s.len()).then_some((s, t, r))
    };
    let mut refusals = Vec::new();
    let r = &v["refusals"];
    let xs = nums(&r["games"]);
    for (name, ys) in strs(&r["reasons"]).into_iter().zip(r["shares"].as_array().map(|a| a.iter().map(nums).collect::<Vec<_>>()).unwrap_or_default()) {
        if ys.len() == xs.len() {
            refusals.push((name, xs.iter().zip(ys).map(|(x, y)| [*x, y]).collect()));
        }
    }
    let first_change = v["first_change"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|b| {
                    Some((b["band"].as_str()?.to_string(), b["children"].as_u64()? as usize, b["kept"].as_f64().unwrap_or(f64::NAN), b["new_kind"].as_f64().unwrap_or(f64::NAN), b["new_bests"].as_u64().unwrap_or(0) as usize))
                })
                .collect()
        })
        .unwrap_or_default();
    Insights {
        games: v["games"].as_u64().unwrap_or(0) as usize,
        top_cut: v["top_cut"].as_f64().unwrap_or(f64::NAN),
        top_n: v["top_n"].as_u64().unwrap_or(0) as usize,
        rest_n: v["rest_n"].as_u64().unwrap_or(0) as usize,
        gold: pair(&v["gold"], "labels"),
        caps: table(&v["caps"], "series"),
        popularity: table(&v["popularity"], "series"),
        buildings: pair(&v["buildings"], "kinds"),
        refusals,
        first_change,
    }
}

/// One round of a run that learns by playing (rounds.jsonl, one line a round, written by
/// trainer/shctrain/rl.py): a round plays its games, then learns once. A figure the line lacks is
/// NaN (`greedy`: None when that extra game was not played).
#[derive(Clone, Debug, Default)]
pub struct Round {
    pub round: i64,
    /// Games played by the end of the round: the x of the charts over games.
    pub games: f64,
    pub time: f64,
    /// Average and middle score of the round's games.
    pub mean: f64,
    pub median: f64,
    /// The round's best game: [score, gold, people].
    pub top: Option<[f64; 3]>,
    /// One extra game taking his first choice every time ("his best play"): [score, gold, people].
    pub greedy: Option<[f64; 3]>,
    /// Share (0..1) of the round's decisions that were "do nothing".
    pub nothing: f64,
    /// What a game that does nothing at all scores.
    pub idle_score: f64,
    /// How much of the games' outcomes the predictor explains (1 all, 0 none, can be negative).
    pub value_fit: f64,
    /// How much of what he learned from was the curiosity bonus (0 none).
    pub bonus_share: f64,
    /// How spread his choices are (ln of the actions: all alike).
    pub entropy: f64,
    /// With moods: the average of his plain games and of the games played in a mood (the safety
    /// net judges by the plain ones).
    pub mean_plain: f64,
    pub mean_mood: f64,
    /// A game's moves: made, chosen with no ground (dropped), refused by the game.
    pub moves: f64,
    pub dropped: f64,
    pub refused: f64,
    /// Learning: times the pace was halved (it moved too far), steps taken, how far it moved.
    pub halved: f64,
    pub steps: f64,
    pub kl: f64,
    /// The army goal: the average gold and people, the share of games with a mercenary post,
    /// idle peasants, and what held the games back (post, gold, people: games each).
    pub gold: f64,
    pub people: f64,
    pub post: f64,
    pub idle: f64,
    pub short: Option<[f64; 3]>,
    /// Practice games of the round (branches): how many, how many were forced as asked, how many
    /// could not be (no tile), and their mean score. Not in `mean`.
    pub branches: Option<[f64; 4]>,
}

/// rounds.jsonl. A line that does not read (the last one while it is being written) is passed
/// over; a line needs its round and games, every other figure may be missing.
pub fn read_rounds(text: &str) -> Vec<Round> {
    let mut out: Vec<Round> = text
        .lines()
        .filter_map(|l| {
            let v: serde_json::Value = serde_json::from_str(l.trim()).ok()?;
            let num = |k: &str| v[k].as_f64().unwrap_or(f64::NAN);
            let three = |k: &str| -> Option<[f64; 3]> {
                let a = v[k].as_array()?;
                Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
            };
            Some(Round {
                round: v["round"].as_i64()?,
                games: v["games"].as_f64()?,
                time: num("time"),
                mean: num("mean"),
                median: num("median"),
                top: three("top"),
                greedy: three("greedy"),
                nothing: num("nothing"),
                idle_score: num("idle_score"),
                value_fit: num("value_fit"),
                bonus_share: num("bonus_share"),
                entropy: num("entropy"),
                mean_plain: num("mean_plain"),
                mean_mood: num("mean_mood"),
                moves: num("moves"),
                dropped: num("dropped"),
                refused: num("refused"),
                halved: num("halved"),
                steps: num("steps"),
                kl: num("kl"),
                gold: num("gold"),
                people: num("people"),
                post: num("post"),
                idle: num("idle"),
                branches: v["branches"].as_object().map(|m| ["n", "forced", "not_possible", "mean"].map(|k| m.get(k).and_then(|x| x.as_f64()).unwrap_or(f64::NAN))),
                short: v["short"].as_object().map(|m| ["post", "gold", "people"].map(|k| m.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0))),
            })
        })
        .collect();
    out.sort_by(|a, b| a.games.total_cmp(&b.games));
    out
}

/// Every run there is a chart of, the one written to last first.
#[derive(Default)]
pub struct Board {
    pub runs: Vec<Arc<Charts>>,
    /// Each run's log charts (by name), for the runs the index has read.
    pub deep: HashMap<String, Arc<Deep>>,
    /// The human's game: the ticks by which half and 90% of its commands had run.
    pub human_act: Option<[f64; 2]>,
    /// Each run's insights.json (by name), when there is one.
    pub insights: HashMap<String, Arc<Insights>>,
    /// Each run's rounds.jsonl (by name): only runs that learn by playing have one.
    pub rounds: HashMap<String, Arc<Vec<Round>>>,
    /// Each run's openings by round (by name): (recorded by the trainer in openings.jsonl, else
    /// worked out from its log; the rounds).
    pub openings: HashMap<String, (bool, Arc<Vec<crate::openings::Round>>)>,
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
                ops: ops.and_then(|k| f.get(k)).map(|o| plan_ops(o.split('|'))).unwrap_or_default(),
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
    c.archive = full && rows.iter().any(|r| r.cells > 0.0 || r.got);
    let thin = n.div_ceil(1200).max(1);
    let thin_dots = n.div_ceil(4000).max(1);
    let (mut best, mut sum, mut sum_g, mut sum_p, mut wins) = (-1.0f64, 0.0, 0.0, 0.0, 0usize);
    let mut last_best = 0usize;
    let mut best_at: Vec<f64> = Vec::with_capacity(n);
    let mut top = -1.0f64;
    // Each game's kept new kind: 1 at the frontier (a record in people or score), 2 behind it.
    let mut new_kind: Vec<u8> = Vec::with_capacity(n);
    let (mut front, mut behind) = (0usize, 0usize);
    for (i, r) in rows.iter().enumerate() {
        let peak = if r.peak >= 0.0 { r.peak } else { r.people };
        let record = r.score > best || peak > top;
        let nk = if full && r.got_code == 2 { if record { 1 } else { 2 } } else { 0 };
        new_kind.push(nk);
        front += (nk == 1) as usize;
        behind += (nk == 2) as usize;
        if i >= WINDOW {
            front -= (new_kind[i - WINDOW] == 1) as usize;
            behind -= (new_kind[i - WINDOW] == 2) as usize;
        }
        if peak > top {
            if let Some(&[_, was]) = c.frontier.last() {
                c.frontier.push([r.id, was]);
            }
            c.frontier.push([r.id, peak]);
            c.frontier_marks.push([r.id, peak]);
            top = peak;
        }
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
            if let Some(&[_, was]) = c.log_best.last() {
                c.log_best.push([log_x(r.id), was]);
            }
            c.log_best.push([log_x(r.id), r.score]);
            c.log_marks.push([log_x(r.id), r.score]);
        }
        best_at.push(best);
        if full && r.cells > 0.0 {
            match c.best_by_cells.last().copied() {
                None => c.best_by_cells.push([r.cells, best]),
                Some([x, y]) if x == r.cells => {
                    if y != best {
                        c.best_by_cells.push([r.cells, best]);
                    }
                }
                Some([_, y]) => {
                    c.best_by_cells.push([r.cells, y]); // a step, not a slope
                    if y != best {
                        c.best_by_cells.push([r.cells, best]);
                    }
                }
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
        // On the log axis the first games are spread wide: all of the first 1,000 there.
        if i % thin_dots == 0 || i < 1000 {
            c.log_dots.push([log_x(r.id), r.score]);
        }
        if i + SCATTER >= n {
            c.end_dots.push([r.people, r.gold]);
        }
        if i % thin_dots == 0 {
            c.dots.push([r.id, r.score]);
            c.gold_dots.push([r.id, r.gold]);
            c.people_dots.push([r.id, r.people]);
        }
        if i + 1 >= WINDOW.min(n) && (i % thin == 0 || i + 1 == n) {
            c.avg_score.push([r.id, sum / w]);
            c.log_avg.push([log_x(r.id), sum / w]);
            if full {
                c.new_front.push([r.id, 100.0 * front as f64 / w]);
                c.new_behind.push([r.id, 100.0 * behind as f64 / w]);
            }
            if i >= SLOPE {
                c.per_1000.push([r.id, best - best_at[i - SLOPE]]);
            }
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
    for line in [&mut c.best_line, &mut c.best_gold, &mut c.best_people, &mut c.frontier] {
        if let Some(&[_, v]) = line.last() {
            line.push([end, v]);
        }
    }
    if let Some(&[_, v]) = c.log_best.last() {
        c.log_best.push([log_x(end), v]);
    }
    // The doublings, back from the newest game: best at n games against best at n/2.
    let mut m = n;
    while m >= 200 {
        c.doublings.push((rows[m - 1].id, best_at[m - 1] - best_at[m / 2 - 1]));
        m /= 2;
    }
    c.doublings.reverse();
    if full {
        let kept: Vec<bool> = rows.iter().map(|r| r.got).collect();
        let b = bursts_of(&kept);
        let covered: usize = b.iter().map(|r| r.1 - r.0 + 1).sum();
        let inside = c.bests.iter().filter(|x| b.iter().any(|r| x.0 >= rows[r.0].id && x.0 <= rows[r.1].id)).count();
        c.burst_bests = (inside, 100.0 * covered as f64 / n as f64);
        c.bursts = b.into_iter().map(|r| (rows[r.0].id, rows[r.1].id)).collect();
        let mut slow = 0usize;
        for (i, r) in rows.iter().enumerate() {
            slow += r.got as usize;
            if i >= SLOW {
                slow -= rows[i - SLOW].got as usize;
            }
            if i + 1 >= WINDOW.min(n) && (i % thin == 0 || i + 1 == n) {
                c.success_slow.push([r.id, 100.0 * slow as f64 / (i + 1).min(SLOW) as f64]);
            }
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

/// A game's changes to its plan (a plan search's operators); a game a network played made none
/// ("policy", or its words "round 12 · 34 moves: ..." in the log).
fn plan_ops<'a>(ops: impl Iterator<Item = &'a str>) -> Vec<String> {
    ops.filter(|o| !o.is_empty() && *o != "policy").map(str::to_string).collect()
}

fn from_index(games: &[runs::GameRow]) -> Vec<Row> {
    games
        .iter()
        .filter(|g| g.id >= 0 && !g.practice)
        .map(|g| Row { id: g.id as f64, time: 0.0, score: g.score as f64, gold: g.gold as f64, people: g.people as f64, peak: g.peak as f64, got: false, got_code: 0, cells: 0.0, ops: if g.ops.starts_with("round ") { Vec::new() } else { plan_ops(g.ops.split(' ')) } })
        .collect()
}

/// One run's charts as the Training tab makes them: from its progress file when there is one,
/// else from its log's index.
pub fn charts_for(name: &str, csv: Option<&str>, games: &[runs::GameRow]) -> Charts {
    let mut c = match csv {
        Some(text) => charts_of(name.to_string(), &read(text), true),
        None => charts_of(name.to_string(), &from_index(games), false),
    };
    c.scale = crate::score::of_run(name);
    c
}

/// Keep the charts up to date until the program ends: every progress file, and the runs of the
/// catalog that have none.
pub fn poll(handle: Handle, catalog: runs::Handle, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let mut seen: HashMap<String, (u64, Option<SystemTime>, bool)> = HashMap::new();
        let mut charts: HashMap<String, Arc<Charts>> = HashMap::new();
        // The log charts: (rows, rechecks file (len, time)) they were made of, and when.
        let mut deep_seen: HashMap<String, ((usize, u64, Option<SystemTime>), std::time::Instant)> = HashMap::new();
        let mut deep: HashMap<String, Arc<Deep>> = HashMap::new();
        let mut insights: HashMap<String, (Option<SystemTime>, Arc<Insights>)> = HashMap::new();
        let mut rounds: HashMap<String, (Option<(u64, Option<SystemTime>)>, Arc<Vec<Round>>)> = HashMap::new();
        let mut openings: HashMap<String, (Option<(u64, Option<SystemTime>)>, (bool, Arc<Vec<crate::openings::Round>>))> = HashMap::new();
        let human = runs::runs_dir()
            .and_then(|r| r.parent().map(|p| p.join("bot").join("human-play-2-13017g.json")))
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| human_act(&v));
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
                            c.scale = crate::score::of_run(&run);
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
                    c.scale = crate::score::of_run(&r.name);
                    c.live = r.live();
                    c.modified = r.modified;
                    charts.insert(r.name.clone(), Arc::new(c));
                    seen.insert(r.name.clone(), key);
                    changed = true;
                }
            }
            // insights.json (tools/insights.py), read again when it changes.
            for r in &cat.runs {
                let p = r.dir.join(RunFile::Insights.name());
                let m = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
                if m.is_some() && insights.get(&r.name).map(|x| x.0) != Some(m) {
                    if let Some(v) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
                        insights.insert(r.name.clone(), (m, Arc::new(read_insights(&v))));
                        changed = true;
                    }
                }
            }
            // rounds.jsonl (a run that learns by playing), read again when it grows or changes.
            for r in &cat.runs {
                let m = std::fs::metadata(r.dir.join(RunFile::Rounds.name())).ok();
                let key = m.as_ref().map(|m| (m.len(), m.modified().ok()));
                if key.is_some() && rounds.get(&r.name).map(|x| x.0) != Some(key) {
                    if let Ok(text) = std::fs::read_to_string(r.dir.join(RunFile::Rounds.name())) {
                        rounds.insert(r.name.clone(), (key, Arc::new(read_rounds(&text))));
                        changed = true;
                    }
                }
            }
            // openings.jsonl (a run that records its openings), read again when it grows or changes.
            for r in &cat.runs {
                let m = std::fs::metadata(r.dir.join(RunFile::Openings.name())).ok();
                let key = m.as_ref().map(|m| (m.len(), m.modified().ok()));
                if key.is_some() && openings.get(&r.name).map(|x| x.0) != Some(key) {
                    if let Ok(text) = std::fs::read_to_string(r.dir.join(RunFile::Openings.name())) {
                        openings.insert(r.name.clone(), (key, (true, Arc::new(crate::openings::read(&text)))));
                        changed = true;
                    }
                }
            }
            // The log charts: at most every few seconds a run (a live run adds a game a second),
            // and at once when a run is first seen or its index is done reading.
            for r in &cat.runs {
                let rf = std::fs::metadata(r.dir.join(RunFile::Rechecks.name())).ok();
                let key = (r.games.len(), rf.as_ref().map(|m| m.len()).unwrap_or(0), rf.and_then(|m| m.modified().ok()));
                let due = match deep_seen.get(&r.name) {
                    None => true,
                    Some((k, at)) => *k != key && (at.elapsed() >= DEEP_EVERY || (!r.reading && r.games.len() != k.0 && !r.live())),
                };
                if due && !r.games.is_empty() {
                    let rechecks = std::fs::read_to_string(r.dir.join(RunFile::Rechecks.name())).map(|t| read_rechecks(&t)).unwrap_or_default();
                    deep.insert(r.name.clone(), Arc::new(deep_of(r.games.clone(), &rechecks)));
                    // A run that does not record its openings: worked out from its log.
                    if openings.get(&r.name).is_none_or(|o| !o.1 .0) {
                        let worked = crate::openings::from_rows(&r.games);
                        if !worked.is_empty() {
                            openings.insert(r.name.clone(), (None, (false, Arc::new(worked))));
                        }
                    }
                    deep_seen.insert(r.name.clone(), (key, std::time::Instant::now()));
                    changed = true;
                }
            }
            // A run whose files are gone (moved to the archive) leaves the list.
            let before = charts.len();
            charts.retain(|n, _| csv.contains(n) || cat.runs.iter().any(|r| &r.name == n));
            seen.retain(|n, _| charts.contains_key(n));
            changed |= charts.len() != before;
            // A run whose block changed (written by a resume): its charts take the new one.
            for c in charts.values_mut() {
                let now = crate::score::of_run(&c.name);
                if *now != *c.scale {
                    Arc::make_mut(c).scale = now;
                    changed = true;
                }
            }
            // Live: its file was written in the last 90 seconds (looked at every round, so a run
            // that stopped stops saying live).
            for c in charts.values_mut() {
                let live = c.modified.and_then(|m| m.elapsed().ok()).map(|d| d.as_secs() < 90).unwrap_or(false);
                if c.full && c.live != live {
                    Arc::make_mut(c).live = live;
                    changed = true;
                }
            }
            if changed {
                let mut all: Vec<Arc<Charts>> = charts.values().filter(|c| c.games > 0).cloned().collect();
                // A fixed order (never by which run was written to last): families of runs (the
                // name up to its first '-') from the last name down, a family's runs by name.
                let family = |n: &str| n.split('-').next().unwrap_or("").to_string();
                all.sort_by(|a, b| family(&b.name).cmp(&family(&a.name)).then(a.name.cmp(&b.name)));
                *handle.lock().unwrap() = Arc::new(Board { runs: all, deep: deep.clone(), human_act: human, insights: insights.iter().map(|(k, v)| (k.clone(), v.1.clone())).collect(), rounds: rounds.iter().map(|(k, v)| (k.clone(), v.1.clone())).collect(), openings: openings.iter().map(|(k, v)| (k.clone(), v.1.clone())).collect() });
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

    fn game(id: i64, score: f32, act: [i32; 2], failed: i32, steps: i32, people: [i32; 10]) -> runs::GameRow {
        let mut checks = [[-1; 2]; runs::CHECKS];
        for (k, p) in people.iter().enumerate() {
            if *p >= 0 {
                checks[k] = [100 * p, *p];
            }
        }
        runs::GameRow { id, off: 0, len: 0, score, gold: 0, people: 0, peak: 0, failed, parent: -1, ops: "".into(), steps, act, checks, extra: Box::new([]), opening: "".into(), practice: false }
    }

    #[test]
    fn the_log_charts() {
        let none = [-1; 10];
        let games = Arc::new(vec![
            game(0, 5.0, [-1, -1], -1, -1, none), // an old line: no figures
            game(1, 9.0, [100, 400], 1, 4, [10, 20, 30, 30, 30, 30, 30, 30, 30, 30]),
            game(2, 7.0, [300, 800], 3, 4, [2, 4, 6, 6, 6, 6, 6, 6, 6, 8]),
            runs::GameRow { id: -1, ..game(-1, 0.0, [-1, -1], 0, 0, none) }, // a line that did not read
        ]);
        let d = deep_of(games, &[(1.0, false), (2.0, true)]);
        assert_eq!(d.act_half, vec![[1.0, 100.0], [2.0, 200.0]]);
        assert_eq!(d.act_90, vec![[1.0, 400.0], [2.0, 600.0]]);
        assert_eq!(d.refused, vec![[1.0, 25.0], [2.0, 50.0]]);
        assert_eq!(d.best_game, Some(1));
        assert_eq!(d.in_best_people.len(), 10);
        assert_eq!(d.in_best_people[0], [2400.0, 10.0]);
        assert_eq!(d.in_best_gold[9], [24000.0, 3000.0]);
        assert_eq!(d.in_avg_people[0], [2400.0, 6.0]);
        assert_eq!(d.in_avg_people[9], [24000.0, 19.0]);
        assert_eq!(d.recheck, vec![[1.0, 0.0], [2.0, 50.0]]);
        assert_eq!(d.recheck_diff, vec![[2.0, 50.0]]);
        assert_eq!(d.rechecks, (2, 1));
        assert_eq!(d.game(2).map(|g| g.act), Some([300, 800]));
        assert!(d.game(5).is_none());
    }

    #[test]
    fn rechecks_compare_gold_and_people() {
        let text = "{\"after\": 9, \"was\": [7.7, 1285, 18], \"score\": [7.7, 1285, 18]}\n{\"after\": 3, \"was\": [5.5, 3005, 4], \"score\": [5.4, 2990, 4]}\nnot json\n{\"after\": 5}\n";
        assert_eq!(read_rechecks(text), vec![(3.0, true), (9.0, false)]);
    }

    #[test]
    fn frontier_kinds_and_doublings() {
        // id,score,gold,people,peak,got,cells
        let mut text = String::from("id,score,gold,people,peak,got,cells\n");
        let rows = [
            (10.0, 100, 20, 20, 2, 1), // new kind, a record
            (12.0, 100, 20, 25, 2, 2), // new kind, a record (score and peak)
            (11.0, 100, 20, 22, 2, 3), // new kind, behind
            (11.0, 100, 20, 30, 0, 3), // not kept, a peak record
            (13.0, 100, 20, 30, 1, 3), // better of its kind: not a new kind
        ];
        for (i, (s, g, p, k, got, c)) in rows.iter().enumerate() {
            text.push_str(&format!("{i},{s},{g},{p},{k},{got},{c}\n"));
        }
        let c = charts_of("r".into(), &read(&text), true);
        assert_eq!(c.frontier_marks, vec![[0.0, 20.0], [1.0, 25.0], [3.0, 30.0]]);
        assert_eq!(c.frontier.last(), Some(&[4.0, 30.0]));
        let last = |s: &Series| s.last().map(|p| p[1]).unwrap();
        assert!((last(&c.new_front) - 40.0).abs() < 1e-9, "{:?}", c.new_front);
        assert!((last(&c.new_behind) - 20.0).abs() < 1e-9);
        assert_eq!(c.best_by_cells, vec![[1.0, 10.0], [2.0, 10.0], [2.0, 12.0], [3.0, 12.0], [3.0, 13.0]]);
        assert_eq!(c.log_marks.len(), 3);
        assert!(c.doublings.is_empty()); // under 200 games
        // 800 games, the best rising by 1 every 100: each doubling to 800 adds what it should.
        let mut text = String::from("id,score,gold,people\n");
        for i in 0..800 {
            text.push_str(&format!("{i},{},1,1\n", (i / 100) as f64));
        }
        let c = charts_of("r".into(), &read(&text), false);
        assert_eq!(c.doublings, vec![(199.0, 1.0), (399.0, 2.0), (799.0, 4.0)]);
        assert!(c.per_1000.is_empty()); // under 1,000 games
        assert!(c.new_front.is_empty() && c.best_by_cells.is_empty()); // no progress file
        assert_eq!(c.end_dots.len(), 800);
    }

    #[test]
    fn bursts_are_stretches_well_above_the_slow_average() {
        // 1 game in 50 kept, then 300 games keeping 1 in 5, then 1 in 50 again.
        let kept: Vec<bool> = (0..4000).map(|i| if (2000..2300).contains(&i) { i % 5 == 0 } else { i % 50 == 0 }).collect();
        let b = bursts_of(&kept);
        assert_eq!(b.len(), 1, "{b:?}");
        let (a, z) = b[0];
        assert!((2000..2100).contains(&a) && (2250..2600).contains(&z), "{b:?}");
        // Steady finding has no bursts; nor do the first 600 games.
        assert!(bursts_of(&(0..5000).map(|i| i % 10 == 0).collect::<Vec<_>>()).is_empty());
        assert!(bursts_of(&(0..600).map(|_| true).collect::<Vec<_>>()).is_empty());
        assert!(bursts_of(&[]).is_empty());
    }

    #[test]
    fn rounds_read_what_is_there() {
        // A full line, one without value_fit and with greedy null, one with a short "top", a line
        // with no games (left out), and the last line cut off while being written.
        let text = concat!(
            "{\"round\": 1, \"games\": 256, \"time\": 1796834882.4, \"mean\": 0.55, \"median\": 0.44, \"top\": [4.42, 424, 18], \"greedy\": [0.45, 20, 4], \"best\": [4.42, 424, 18, 178], \"value_fit\": 0.566, \"nothing\": 0.015, \"idle_score\": 5.54, \"bonus_share\": 0.49, \"entropy\": 4.4049, \"kl\": 0.021, \"epochs\": 4}\n",
            "{\"round\": 0, \"games\": 128, \"mean\": 0.6, \"median\": 0.5, \"greedy\": null, \"nothing\": 0.02, \"idle_score\": 5.54, \"bonus_share\": 0.5, \"entropy\": 4.5}\n",
            "{\"round\": 2, \"games\": 384, \"mean\": 0.52, \"top\": [3.04, 362], \"value_fit\": -0.75}\n",
            "{\"round\": 3, \"mean\": 1.0}\n",
            "\n",
            "{\"round\": 4, \"games\": 640, \"time\": 1796840000.1, \"mean\": 0.5",
        );
        let r = read_rounds(text);
        assert_eq!(r.iter().map(|x| (x.round, x.games)).collect::<Vec<_>>(), vec![(0, 128.0), (1, 256.0), (2, 384.0)]); // in order of games
        let a = &r[1];
        assert_eq!((a.mean, a.median, a.nothing, a.idle_score, a.value_fit, a.bonus_share, a.entropy), (0.55, 0.44, 0.015, 5.54, 0.566, 0.49, 4.4049));
        assert_eq!(a.top, Some([4.42, 424.0, 18.0]));
        assert_eq!(a.greedy, Some([0.45, 20.0, 4.0]));
        let b = &r[0];
        assert!(b.greedy.is_none() && b.top.is_none());
        assert!(b.value_fit.is_nan() && b.time.is_nan());
        assert_eq!(b.entropy, 4.5);
        let c = &r[2];
        assert!(c.top.is_none(), "a top without its three figures is left out");
        assert!(c.median.is_nan() && c.nothing.is_nan() && c.greedy.is_none());
        assert_eq!(c.value_fit, -0.75);
        assert!(read_rounds("").is_empty());
        assert!(read_rounds("{\"round\": 0, \"gam").is_empty());
    }

    /// The real rounds.jsonl of the run that learns by playing, where the console finds it (run with
    /// `cargo test -- --ignored --nocapture real_rounds`).
    #[test]
    #[ignore]
    fn real_rounds() {
        let dir = runs::runs_dir().expect("the runs folder");
        let p = dir.join("econ5").join(RunFile::Rounds.name());
        let text = std::fs::read_to_string(&p).expect("rounds.jsonl");
        let r = read_rounds(&text);
        let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
        println!("{}: {} lines, {} rounds read", p.display(), lines, r.len());
        for x in &r {
            println!("  round {} games {} mean {} median {} greedy {:?} nothing {} idle {} fit {} bonus {} entropy {}", x.round, x.games, x.mean, x.median, x.greedy, x.nothing, x.idle_score, x.value_fit, x.bonus_share, x.entropy);
        }
        assert!(!r.is_empty());
        assert!(r.len() + 1 >= lines, "at most the last line may not read");
    }

    #[test]
    fn insights_read_what_is_there() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"games": 10, "top_cut": 25.5, "top_n": 1, "rest_n": 9,
                "gold": {"labels": ["start", "taxes"], "top": [3000, 1400], "rest": [3000, 900]},
                "caps": {"ticks": [2400], "series": ["people", "housing"], "top": [[40, null], [60, 61]], "rest": [[30, 31], [60, 62]]},
                "popularity": {"series": ["food"], "top": [[1, 2]]},
                "refusals": {"reasons": ["placement", "cannot_afford"], "games": [5, 9], "shares": [[10.0, 12.5], [1.0]]},
                "first_change": [{"band": "tick 0", "children": 7, "kept": 28.5, "new_kind": 7.8, "new_bests": 2}, {"band": "never", "children": 0, "kept": null, "new_kind": null, "new_bests": 0}, {"oops": 1}]}"#,
        )
        .unwrap();
        let i = read_insights(&v);
        assert_eq!((i.games, i.top_n, i.rest_n), (10, 1, 9));
        assert_eq!(i.gold.as_ref().unwrap().2, vec![3000.0, 900.0]);
        let caps = i.caps.as_ref().unwrap();
        assert!(caps.1[0][1].is_nan());
        assert!(i.popularity.is_none()); // no "rest": left out
        assert!(i.buildings.is_none());
        assert_eq!(i.refusals.len(), 1); // the reason whose shares do not match the games is left out
        assert_eq!(i.refusals[0].1, vec![[5.0, 10.0], [9.0, 12.5]]);
        assert_eq!(i.first_change.len(), 2);
        assert!(i.first_change[1].2.is_nan());
        // Nothing at all: an empty record, not a failure.
        let e = read_insights(&serde_json::json!(null));
        assert!(e.gold.is_none() && e.refusals.is_empty() && e.first_change.is_empty());
    }
}
