//! His openings (trainer/shctrain/openings.py): the families a run's games fall into by the kinds of
//! building placed most in the first 3,000 ticks, how often each is played and how it scores.
//!
//! A run that writes them has RUN/openings.jsonl, a line a round. A run from before (econ5, econ7)
//! has none: its openings are worked out here from its log by the same rule (each game's opening
//! is read when the log is indexed, runs.rs), and the screens say so.

use serde_json::Value;

/// The rule's figures: ticks counted, kinds that name an opening, families kept before "others".
pub const UNTIL: i64 = 3000;
pub const TOP: usize = 3;
pub const KEEP: usize = 8;
pub const OTHERS: &str = "others";

#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub name: String,
    pub n: usize,
    pub share: f64,
    pub mean: f64,
    pub best: f64,
    /// "others": how many openings it holds.
    pub kinds: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub round: i64,
    /// Games played by the end of the round.
    pub games: f64,
    /// The most played first; "others" last.
    pub families: Vec<Family>,
}

impl Round {
    /// Games in the round.
    pub fn n(&self) -> usize {
        self.families.iter().map(|f| f.n).sum()
    }

    /// The round's average score (all its games).
    pub fn mean(&self) -> f64 {
        let n = self.n();
        if n == 0 {
            return f64::NAN;
        }
        self.families.iter().map(|f| f.mean * f.n as f64).sum::<f64>() / n as f64
    }

    /// How many different openings were played.
    pub fn distinct(&self) -> usize {
        self.families.iter().map(|f| f.kinds.unwrap_or(1)).sum()
    }
}

/// One game's opening: the TOP kinds placed most by tick UNTIL (ties by name), named in name order
/// and joined by " + "; "nothing built" when none. `timed`: the game's genome.timed, [[tick,
/// ["build", type, x, y]], ...].
pub fn opening(timed: &Value) -> String {
    let mut n: Vec<(String, usize)> = Vec::new();
    for s in timed.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let (Some(t), step) = (s[0].as_f64(), &s[1]) else { continue };
        if step[0].as_str() != Some("build") || t > UNTIL as f64 {
            continue;
        }
        let Some(ty) = step[1].as_i64() else { continue };
        let name = crate::names::building(ty);
        match n.iter_mut().find(|x| x.0 == name) {
            Some(x) => x.1 += 1,
            None => n.push((name, 1)),
        }
    }
    if n.is_empty() {
        return "nothing built".into();
    }
    n.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut top: Vec<String> = n.into_iter().take(TOP).map(|x| x.0).collect();
    top.sort();
    top.join(" + ")
}

/// Games (opening, score) as families, the most played first; past `keep` one row "others".
pub fn families(games: &[(&str, f64)], keep: usize) -> Vec<Family> {
    let mut by: Vec<(&str, Vec<f64>)> = Vec::new();
    for (o, s) in games {
        match by.iter_mut().find(|x| x.0 == *o) {
            Some(x) => x.1.push(*s),
            None => by.push((o, vec![*s])),
        }
    }
    by.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));
    let total = games.len().max(1) as f64;
    let row = |name: &str, s: &[f64], kinds: Option<usize>| Family {
        name: name.to_string(),
        n: s.len(),
        share: s.len() as f64 / total,
        mean: s.iter().sum::<f64>() / s.len() as f64,
        best: s.iter().copied().fold(f64::MIN, f64::max),
        kinds,
    };
    let mut out: Vec<Family> = by.iter().take(keep).map(|(k, s)| row(k, s, None)).collect();
    let rest: Vec<f64> = by.iter().skip(keep).flat_map(|x| x.1.iter().copied()).collect();
    if !rest.is_empty() {
        out.push(row(OTHERS, &rest, Some(by.len() - keep)));
    }
    out
}

/// openings.jsonl: a line a round. A line that does not read (one being written) is passed over.
pub fn read(text: &str) -> Vec<Round> {
    let mut out: Vec<Round> = text
        .lines()
        .filter_map(|l| {
            let v: Value = serde_json::from_str(l.trim()).ok()?;
            let families = v["openings"]
                .as_array()?
                .iter()
                .filter_map(|f| {
                    Some(Family {
                        name: f["name"].as_str()?.to_string(),
                        n: f["n"].as_u64()? as usize,
                        share: f["share"].as_f64().unwrap_or(f64::NAN),
                        mean: f["mean"].as_f64().unwrap_or(f64::NAN),
                        best: f["best"].as_f64().unwrap_or(f64::NAN),
                        kinds: f["kinds"].as_u64().map(|k| k as usize),
                    })
                })
                .collect();
            Some(Round { round: v["round"].as_i64()?, games: v["games"].as_f64().unwrap_or(f64::NAN), families })
        })
        .collect();
    out.sort_by_key(|r| r.round);
    out
}

/// The round of a game a network played, from its words in the log ("round 12 · 34 moves: ...").
pub fn round_of(what: &str) -> Option<i64> {
    what.strip_prefix("round ")?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// A run's rounds of openings worked out from its index (games with an opening and a round).
pub fn from_rows(rows: &[crate::runs::GameRow]) -> Vec<Round> {
    let mut by: Vec<(i64, Vec<(&str, f64)>, i64)> = Vec::new();
    for g in rows.iter().filter(|g| g.id >= 0 && !g.practice && !g.opening.is_empty()) {
        let Some(r) = round_of(&g.ops) else { continue };
        match by.iter_mut().find(|x| x.0 == r) {
            Some(x) => {
                x.1.push((&g.opening, g.score as f64));
                x.2 = x.2.max(g.id);
            }
            None => by.push((r, vec![(&g.opening, g.score as f64)], g.id)),
        }
    }
    by.sort_by_key(|x| x.0);
    by.into_iter().map(|(round, games, last)| Round { round, games: (last + 1) as f64, families: families(&games, KEEP) }).collect()
}

/// Several rounds together (a window): each opening's games, mean and best over them, the most
/// played first. "others" of different rounds hold different openings: they are one row, its
/// `kinds` the most any round had.
pub fn together(rounds: &[Round]) -> Vec<Family> {
    let mut by: Vec<(String, usize, f64, f64, Option<usize>)> = Vec::new();
    for f in rounds.iter().flat_map(|r| &r.families) {
        match by.iter_mut().find(|x| x.0 == f.name) {
            Some(x) => {
                x.1 += f.n;
                x.2 += f.mean * f.n as f64;
                x.3 = x.3.max(f.best);
                x.4 = x.4.max(f.kinds);
            }
            None => by.push((f.name.clone(), f.n, f.mean * f.n as f64, f.best, f.kinds)),
        }
    }
    let total = by.iter().map(|x| x.1).sum::<usize>().max(1) as f64;
    let mut out: Vec<Family> = by.into_iter().map(|(name, n, sum, best, kinds)| Family { name, n, share: n as f64 / total, mean: sum / n.max(1) as f64, best, kinds }).collect();
    out.sort_by(|a, b| (a.name == OTHERS).cmp(&(b.name == OTHERS)).then(b.n.cmp(&a.n)).then(a.name.cmp(&b.name)));
    out
}

/// The openings played most over the whole run (at most `k`, never "others"): the ones the chart
/// draws on their own; the rest are drawn as one band.
pub fn most_played(rounds: &[Round], k: usize) -> Vec<String> {
    together(rounds).into_iter().filter(|f| f.name != OTHERS).take(k).map(|f| f.name).collect()
}

/// Rare and better: played in less than `rare` of the games, and its mean above the window's.
pub fn stands_out(f: &Family, mean: f64, rare: f64) -> bool {
    f.name != OTHERS && f.share < rare && f.mean > mean
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_games_opening_by_the_trainers_rule() {
        // 3 woodcutters, 2 hovels, 2 orchards, 1 quarry by tick 3,000; a granary after it.
        let timed = json!([[10, ["build", 51, 1, 1]], [20, ["build", 51, 2, 2]], [30, ["build", 51, 3, 3]], [40, ["build", 54, 1, 1]], [50, ["build", 54, 1, 1]],
                           [60, ["build", 72, 1, 1]], [70, ["build", 72, 1, 1]], [80, ["build", 56, 1, 1]], [90, ["tax", 4]], [3001, ["build", 80, 1, 1]], [3002, ["build", 80, 1, 1]], [3003, ["build", 80, 1, 1]]]);
        assert_eq!(opening(&timed), "Apple Orchard + Hovel + Woodcutter's Hut");
        assert_eq!(opening(&json!([[5, ["tax", 3]]])), "nothing built");
        assert_eq!(opening(&json!([[3000, ["build", 56, 1, 1]]])), "Quarry");
    }

    #[test]
    fn families_as_openings_py_counts_them() {
        let games: Vec<(&str, f64)> = vec![("a", 10.0), ("b", 20.0), ("a", 30.0), ("c", 5.0), ("d", 1.0), ("e", 2.0)];
        let f = families(&games, 2);
        assert_eq!(f.iter().map(|x| (x.name.as_str(), x.n, x.kinds)).collect::<Vec<_>>(), vec![("a", 2, None), ("b", 1, None), ("others", 3, Some(3))]);
        assert_eq!((f[0].mean, f[0].best), (20.0, 30.0));
        assert!((f[2].share - 0.5).abs() < 1e-9 && (f[2].mean - 8.0 / 3.0).abs() < 1e-9);
    }

    /// A fixture openings.jsonl: three rounds, he settles on one opening; a rare one scores high.
    pub const FIXTURE: &str = concat!(
        "{\"round\": 0, \"games\": 256, \"until\": 3000, \"top\": 3, \"openings\": [{\"name\": \"Hovel + Woodcutter's Hut\", \"n\": 100, \"share\": 0.3906, \"mean\": 20.0, \"best\": 30.0}, {\"name\": \"Apple Orchard + Hovel\", \"n\": 90, \"share\": 0.3516, \"mean\": 18.0, \"best\": 25.0}, {\"name\": \"Quarry\", \"n\": 6, \"share\": 0.0234, \"mean\": 35.0, \"best\": 41.5}, {\"name\": \"others\", \"n\": 60, \"share\": 0.2344, \"mean\": 10.0, \"best\": 22.0, \"kinds\": 14}]}\n",
        "{\"round\": 1, \"games\": 512, \"until\": 3000, \"top\": 3, \"openings\": [{\"name\": \"Hovel + Woodcutter's Hut\", \"n\": 200, \"share\": 0.7813, \"mean\": 22.0, \"best\": 33.0}, {\"name\": \"Apple Orchard + Hovel\", \"n\": 50, \"share\": 0.1953, \"mean\": 19.0, \"best\": 24.0}, {\"name\": \"others\", \"n\": 6, \"share\": 0.0234, \"mean\": 9.0, \"best\": 12.0, \"kinds\": 3}]}\n",
        "{\"round\": 2, \"games\": 768, \"op",
    );

    #[test]
    fn the_runs_openings_file() {
        let r = read(FIXTURE);
        assert_eq!(r.len(), 2, "the line being written is passed over");
        assert_eq!((r[0].n(), r[0].distinct(), r[1].distinct()), (256, 17, 5));
        assert!((r[0].mean() - (100.0 * 20.0 + 90.0 * 18.0 + 6.0 * 35.0 + 600.0) / 256.0).abs() < 1e-9);
        // The rare opening that scores above the round's average stands out; the common ones do not.
        let m = r[0].mean();
        let out: Vec<&str> = r[0].families.iter().filter(|f| stands_out(f, m, 0.1)).map(|f| f.name.as_str()).collect();
        assert_eq!(out, vec!["Quarry"]);
        // Both rounds together.
        let t = together(&r);
        assert_eq!(t.iter().map(|f| (f.name.as_str(), f.n)).collect::<Vec<_>>(), vec![("Hovel + Woodcutter's Hut", 300), ("Apple Orchard + Hovel", 140), ("Quarry", 6), ("others", 66)]);
        assert!((t[0].mean - (100.0 * 20.0 + 200.0 * 22.0) / 300.0).abs() < 1e-9 && t[0].best == 33.0);
        assert_eq!(most_played(&r, 2), vec!["Hovel + Woodcutter's Hut".to_string(), "Apple Orchard + Hovel".to_string()]);
    }

    #[test]
    fn rounds_from_the_log() {
        assert_eq!(round_of("round 12 · 34 moves: 3 Hovel"), Some(12));
        assert_eq!(round_of("policy"), None);
        let g = |id: i64, round: i64, opening: &str, score: f32| crate::runs::GameRow {
            id,
            off: 0,
            len: 0,
            score,
            gold: 0,
            people: 0,
            peak: 0,
            failed: -1,
            parent: -1,
            ops: format!("round {round} · 9 moves").into(),
            steps: -1,
            act: [-1; 2],
            checks: [[-1; 2]; crate::runs::CHECKS],
            extra: Box::new([]),
            opening: opening.into(),
            practice: false,
        };
        let r = from_rows(&[g(0, 0, "A", 1.0), g(1, 0, "B", 3.0), g(2, 0, "A", 5.0), g(3, 1, "A", 2.0)]);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].round, r[0].games, r[0].families[0].name.as_str(), r[0].families[0].n, r[0].families[0].mean), (0, 3.0, "A", 2, 3.0));
        assert_eq!((r[1].round, r[1].distinct()), (1, 1));
    }
}
