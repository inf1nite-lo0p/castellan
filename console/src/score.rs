//! A run's score as its trainer describes it: the "score" block of the run's settings.json
//! (trainer/shctrain/rl.py `score_block`). Every screen reads a run's score through this: its name,
//! what one point is, your own game on its scale (`you`, or none), the figures worth showing beside
//! it (`parts`, and where each is in a games.jsonl line), and how a game being played is scored
//! (`live`). The console never decides anything by a goal's name: a new goal is a new block in the
//! trainer, and every screen follows it.
//!
//! A run older than the block (no "score" in its settings.json, or no settings.json at all) gets
//! one worked out from its settings the way the trainer counted it then (`fallback`): the only place
//! here that knows the goals by name.
//!
//! A recorded game's score is always its log line's own (`line_score`): never worked out again,
//! except for the oldest logs, whose lines have only [gold, people].

use crate::local::RunFile;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{json, Value};

use crate::names::commas;

/// Your game (the reference no-rush game): its gold and people at the end.
pub const YOUR_GOLD: f64 = 13_017.0;
pub const YOUR_PEOPLE: f64 = 304.0;

/// A figure of a game worth showing beside its score.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// What it is ("gold", "people", "goods"...): gold and people are the ones every line has.
    pub key: String,
    pub label: String,
    /// Where it is in a games.jsonl line: "score.-2", "wealth.goods" (see `at`).
    pub at: String,
    /// Your game's figure, when there is one.
    pub you: Option<f64>,
}

/// One factor of a live score: (min(value, cap) / per) ** pow.
#[derive(Clone, Debug, PartialEq)]
pub struct Term {
    pub of: String,
    pub per: f64,
    pub cap: Option<f64>,
    pub pow: f64,
}

/// How a game being played is scored: times × the product of the terms.
#[derive(Clone, Debug, PartialEq)]
pub struct Live {
    /// Agent commands whose answers a term reads ("army": the term "army.archers").
    pub cmds: Vec<String>,
    pub times: f64,
    pub terms: Vec<Term>,
    /// What is missing when a term's value is not there (said on the tile).
    pub note: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// The run's own block.
    Block,
    /// Worked out from an older run's settings.
    Settings,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    pub kind: String,
    pub label: String,
    pub short: String,
    pub long: String,
    pub unit: String,
    pub you: Option<f64>,
    pub decimals: usize,
    pub parts: Vec<Part>,
    pub live: Option<Live>,
    pub origin: Origin,
}

impl Default for Scale {
    fn default() -> Scale {
        Scale::yours()
    }
}

fn part(key: &str, label: &str, at: &str, you: Option<f64>) -> Value {
    json!({"key": key, "label": label, "at": at, "you": you})
}

/// The block a run older than the trainer's own blocks would have had (what rl.py's Run.score
/// counted for its settings): a goal of people, of wealth, the army, or gold and people (a plan
/// search, or no settings at all).
pub fn fallback(settings: &Value) -> Value {
    let gold = part("gold", "gold", "score.-2", Some(YOUR_GOLD));
    let people = part("people", "people", "score.-1", Some(YOUR_PEOPLE));
    let both = json!([{"of": "gold", "per": YOUR_GOLD, "pow": 0.5}, {"of": "people", "per": 300, "cap": 300, "pow": 0.5}]);
    match (settings["goal"].as_str().unwrap_or(""), settings["army"].as_bool() == Some(true)) {
        ("people", _) => json!({
            "kind": "people", "label": "score (your 304 people = 100)", "short": "people",
            "long": "His people at the end as a share of your game's 304: 100 × people / 304. Gold does not count.",
            "unit": "% of your people", "you": 100, "decimals": 2, "parts": [people, gold],
            "live": {"times": 100, "terms": [{"of": "people", "per": YOUR_PEOPLE}]}
        }),
        ("wealth", _) => json!({
            "kind": "wealth", "label": "wealth score (you = 106.23)", "short": "wealth × people",
            "long": "People and wealth together, by the gold-and-people rule with wealth (his gold and the goods in his stores at the game's selling prices) in place of gold: √(wealth / 13,017 × people / 300) × 100, people without a limit. Your game (13,017 gold, 1,479 of goods in its stores, 304 people) is 106.23.",
            "unit": "% of your game's gold and people", "you": 106.23, "decimals": 2,
            "parts": [people, gold, part("goods", "goods value", "wealth.goods", None)],
            "live": {"times": 100, "terms": [{"of": "wealth", "per": YOUR_GOLD, "pow": 0.5}, {"of": "people", "per": 300, "pow": 0.5}],
                     "note": "the agent's state has no wealth (the goods in his stores at selling prices); with such a figure the tiles could count it"}
        }),
        (_, true) => json!({
            "kind": "army", "label": "horse archers", "short": "archers",
            "long": "The horse archers he could hire at the end: min(people, gold / 80, the post's room); 0 without a mercenary post.",
            "unit": "horse archers", "you": null, "decimals": 0,
            "parts": [people, gold, part("post", "mercenary post", "army.post", None), part("short", "held back by", "army.short", None)],
            "live": {"cmds": ["army"], "terms": [{"of": "army.archers"}]}
        }),
        _ => json!({
            "kind": "gold_people", "label": "score (you = 100)", "short": "gold × people",
            "long": "Gold and people together against your game: √(gold / 13,017 × min(people, 300) / 300) × 100. Your game (13,017 gold, 304 people) is 100; people past 300 add nothing.",
            "unit": "% of your game", "you": 100, "decimals": 2, "parts": [gold, people],
            "live": {"times": 100, "terms": both}
        }),
    }
}

/// `v` at a dotted path: object keys, and array indexes (negative: from the end, so "score.-2" is
/// the gold of both [score, gold, people] and [gold, people]).
pub fn at<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = v;
    for seg in path.split('.') {
        cur = match cur {
            Value::Array(a) => {
                let k: i64 = seg.parse().ok()?;
                let k = if k < 0 { a.len() as i64 + k } else { k };
                a.get(usize::try_from(k).ok()?)?
            }
            Value::Object(m) => m.get(seg)?,
            _ => return None,
        };
    }
    (!cur.is_null()).then_some(cur)
}

/// A part's value as it is read: 4,817 · 17.09 · yes · text.
pub fn text_of(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "-".into(),
        Some(Value::Bool(b)) => if *b { "yes" } else { "no" }.into(),
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(0.0);
            if (f - f.round()).abs() < 1e-9 {
                commas(f.round() as i64)
            } else {
                format!("{f:.2}")
            }
        }
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// A part's text as a number again (for sorting a column of them): "4,817" -> 4817.
pub fn number_of(text: &str) -> Option<f64> {
    text.replace(',', "").parse().ok()
}

impl Scale {
    /// The block of a run that has none and no settings: gold and people against your game.
    pub fn yours() -> Scale {
        let mut s = Scale::parse(&fallback(&Value::Null));
        s.origin = Origin::Settings;
        s
    }

    /// A run's scale from its settings.json (None: the run has none).
    pub fn of_settings(settings: Option<&Value>) -> Scale {
        let st = settings.unwrap_or(&Value::Null);
        if st["score"].is_object() {
            Scale::parse(&st["score"])
        } else {
            let mut s = Scale::parse(&fallback(st));
            s.origin = Origin::Settings;
            s
        }
    }

    /// A block as the trainer wrote it. Anything missing gets a plain default, so a block of a
    /// kind this console has never seen still shows (its label and its games' own scores).
    pub fn parse(b: &Value) -> Scale {
        let text = |k: &str, d: &str| b[k].as_str().map(str::to_string).unwrap_or_else(|| d.to_string());
        let kind = text("kind", "?");
        let mut parts: Vec<Part> = b["parts"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|p| {
                        let at = p["at"].as_str()?.to_string();
                        let key = p["key"].as_str().map(str::to_string).unwrap_or_else(|| at.rsplit('.').next().unwrap_or(&at).to_string());
                        Some(Part { label: p["label"].as_str().map(str::to_string).unwrap_or_else(|| key.clone()), key, at, you: p["you"].as_f64() })
                    })
                    .collect()
            })
            .unwrap_or_default();
        if parts.is_empty() {
            // Every line has its gold and people.
            parts = vec![
                Part { key: "gold".into(), label: "gold".into(), at: "score.-2".into(), you: Some(YOUR_GOLD) },
                Part { key: "people".into(), label: "people".into(), at: "score.-1".into(), you: Some(YOUR_PEOPLE) },
            ];
        }
        let live = b["live"].as_object().map(|l| Live {
            cmds: l.get("cmds").and_then(|c| c.as_array()).map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_string)).collect()).unwrap_or_default(),
            times: l.get("times").and_then(|t| t.as_f64()).unwrap_or(1.0),
            terms: l
                .get("terms")
                .and_then(|t| t.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|t| {
                            Some(Term { of: t["of"].as_str()?.to_string(), per: t["per"].as_f64().filter(|p| *p != 0.0).unwrap_or(1.0), cap: t["cap"].as_f64(), pow: t["pow"].as_f64().unwrap_or(1.0) })
                        })
                        .collect()
                })
                .unwrap_or_default(),
            note: l.get("note").and_then(|n| n.as_str()).unwrap_or("").to_string(),
        });
        Scale {
            label: text("label", "score"),
            short: text("short", &kind),
            long: text("long", ""),
            unit: text("unit", ""),
            you: b["you"].as_f64(),
            decimals: b["decimals"].as_u64().unwrap_or(2).min(6) as usize,
            parts,
            live: live.filter(|l| !l.terms.is_empty()),
            kind,
            origin: Origin::Block,
        }
    }

    /// Two runs on this scale can be compared: the same kind, name and reference.
    pub fn same(&self, o: &Scale) -> bool {
        self.kind == o.kind && self.label == o.label && self.you == o.you
    }

    /// A score as it is written on this scale.
    pub fn fmt(&self, v: f64) -> String {
        format!("{:.*}", self.decimals, v)
    }

    /// At or past your game on this scale (never, on a scale without one).
    pub fn reaches_you(&self, v: f64) -> bool {
        self.you.is_some_and(|y| v >= y)
    }

    /// The parts beyond gold and people (the index keeps them as text).
    pub fn extra_parts(&self) -> Vec<&Part> {
        self.parts.iter().filter(|p| p.key != "gold" && p.key != "people").collect()
    }

    /// Your game's gold or people, as this scale's parts give it (else your game's own).
    pub fn you_of(&self, key: &str) -> f64 {
        self.parts.iter().find(|p| p.key == key).and_then(|p| p.you).unwrap_or(if key == "gold" { YOUR_GOLD } else { YOUR_PEOPLE })
    }

    /// A games.jsonl line's score: its own first figure ([score, gold, people]). An old line with
    /// only [gold, people] has none: it is worked out by the run's rule from those two.
    pub fn line_score(&self, e: &Value) -> Option<f64> {
        let sc = e["score"].as_array()?;
        if sc.len() >= 3 {
            return sc[0].as_f64();
        }
        let (gold, people) = (sc.first()?.as_f64()?, sc.get(1)?.as_f64()?);
        self.live_score(&|k| match k {
            "gold" => Some(gold),
            "people" => Some(people),
            _ => None,
        })
        .ok()
    }

    /// The parts of a games.jsonl line: (label, value as text).
    pub fn parts_of(&self, e: &Value) -> Vec<(String, String)> {
        self.parts.iter().map(|p| (p.label.clone(), text_of(at(e, &p.at)))).collect()
    }

    /// The score of a game being played, from what can be read of it now (`value`: gold, people,
    /// housing, tick, or "cmd.key" of an answer to one of `live.cmds`). Err: why there is none
    /// (no live rule, or a figure the game does not give).
    pub fn live_score(&self, value: &dyn Fn(&str) -> Option<f64>) -> Result<f64, String> {
        let Some(l) = &self.live else { return Err("this run's score is only known at the end of a game".into()) };
        let mut v = l.times;
        for t in &l.terms {
            let Some(mut x) = value(&t.of) else {
                return Err(if l.note.is_empty() { format!("the game being played does not give {}", t.of) } else { l.note.clone() });
            };
            if let Some(c) = t.cap {
                x = x.min(c);
            }
            v *= (x.max(0.0) / t.per).powf(t.pow);
        }
        Ok(v)
    }

    /// The score a recorded game's title gives ("... score 32.24 (59 gold ..."): what the trainer
    /// wrote from the game's line when it saved the replay.
    pub fn score_in_title(title: &str) -> Option<f64> {
        let at = title.find("score ")?;
        let rest = &title[at + 6..];
        let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(rest.len());
        rest[..end].parse().ok()
    }
}

/// A run's scale from its folder's settings.json.
pub fn of_dir(dir: &Path) -> Scale {
    let v = std::fs::read(dir.join(RunFile::Settings.name())).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    Scale::of_settings(v.as_ref())
}

/// A run's scale by its name (the runs folder's NAME/settings.json), kept and looked at again at
/// most every few seconds (a resumed run may have just written its block). An empty name, or a
/// run with no folder: your game's scale.
pub fn of_run(name: &str) -> Arc<Scale> {
    type Seen = HashMap<String, (Instant, Option<SystemTime>, Arc<Scale>)>;
    static SEEN: OnceLock<Mutex<Seen>> = OnceLock::new();
    static YOURS: OnceLock<Arc<Scale>> = OnceLock::new();
    let yours = || YOURS.get_or_init(|| Arc::new(Scale::yours())).clone();
    if name.is_empty() {
        return yours();
    }
    let Some(root) = crate::runs::runs_dir() else { return yours() };
    let mut seen = SEEN.get_or_init(Default::default).lock().unwrap();
    if let Some((t, _, s)) = seen.get(name) {
        if t.elapsed() < Duration::from_secs(5) {
            return s.clone();
        }
    }
    let dir = root.join(name);
    let m = std::fs::metadata(dir.join(RunFile::Settings.name())).and_then(|m| m.modified()).ok();
    let s = match seen.get(name) {
        Some((_, was, s)) if *was == m => s.clone(),
        _ => Arc::new(of_dir(&dir)),
    };
    seen.insert(name.to_string(), (Instant::now(), m, s.clone()));
    s
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The blocks rl.py writes today (score_block), as JSON: the tests hold the console to them.
    pub fn block(kind: &str) -> Value {
        let st = match kind {
            "people" => json!({"goal": "people"}),
            "wealth" => json!({"goal": "wealth"}),
            "army" => json!({"army": true}),
            _ => json!({}),
        };
        fallback(&st)
    }

    /// A block of a kind no console knows yet.
    pub fn future() -> Value {
        json!({"kind": "castle", "label": "castle points", "short": "castle", "unit": "points", "you": 250, "decimals": 1,
               "parts": [{"key": "walls", "label": "walls", "at": "castle.walls"}, {"key": "people", "label": "people", "at": "score.-1"}]})
    }

    #[test]
    fn paths_into_a_line() {
        let e = json!({"score": [32.5, 900, 98], "wealth": {"goods": 1200}, "army": {"post": 1, "short": "gold"}});
        assert_eq!(at(&e, "score.-2"), Some(&json!(900)));
        assert_eq!(at(&e, "score.0"), Some(&json!(32.5)));
        assert_eq!(at(&e, "wealth.goods"), Some(&json!(1200)));
        assert_eq!(at(&e, "army.nothing"), None);
        assert_eq!(at(&e, "score.-9"), None);
        assert_eq!(at(&json!({"score": [900, 98]}), "score.-2"), Some(&json!(900)));
        assert_eq!(text_of(at(&e, "wealth.goods")), "1,200");
        assert_eq!(text_of(at(&e, "army.short")), "gold");
        assert_eq!(text_of(None), "-");
        assert_eq!(number_of("1,200"), Some(1200.0));
    }

    #[test]
    fn the_fallback_is_what_the_trainer_counted() {
        let s = Scale::of_settings(None);
        assert_eq!((s.kind.as_str(), s.you, s.origin), ("gold_people", Some(100.0), Origin::Settings));
        // Your game is 100 on its own rule; people past 300 add nothing.
        let v = |g: f64, p: f64| s.live_score(&|k| if k == "gold" { Some(g) } else if k == "people" { Some(p) } else { None }).unwrap();
        assert!((v(13_017.0, 304.0) - 100.0).abs() < 0.01);
        assert!((v(5_000.0, 120.0) - 39.19).abs() < 0.01, "{}", v(5_000.0, 120.0));
        assert_eq!(v(0.0, 50.0), 0.0);
        let p = Scale::of_settings(Some(&json!({"goal": "people", "army": false})));
        assert_eq!(p.kind, "people");
        assert!((p.live_score(&|k| (k == "people").then_some(152.0)).unwrap() - 50.0).abs() < 1e-9);
        let a = Scale::of_settings(Some(&json!({"army": true, "goal": ""})));
        assert_eq!((a.kind.as_str(), a.you, a.decimals), ("army", None, 0));
        assert_eq!(a.live.as_ref().unwrap().cmds, vec!["army".to_string()]);
        // The goods value is not in the game's state: the wealth score waits for the end, and says why.
        let w = Scale::of_settings(Some(&json!({"goal": "wealth"})));
        let err = w.live_score(&|k| match k { "gold" => Some(1.0), "people" => Some(1.0), _ => None }).unwrap_err();
        assert!(err.contains("wealth"), "{err}");
        // A block wins over the settings it sits in.
        let own = Scale::of_settings(Some(&json!({"goal": "people", "score": future()})));
        assert_eq!((own.kind.as_str(), own.origin), ("castle", Origin::Block));
    }

    #[test]
    fn the_fallback_matches_the_trainers_blocks() {
        // testdata/rl_score_blocks.json: rl.score_block for each goal, as the trainer writes it.
        let blocks: Value = serde_json::from_str(include_str!("testdata/rl_score_blocks.json")).unwrap();
        for k in ["gold_people", "people", "army", "wealth"] {
            assert_eq!(Scale::parse(&blocks[k]), Scale::parse(&block(k)), "{k}");
        }
        // A people goal wins over the army switch, as in Run.score.
        assert_eq!(Scale::parse(&blocks["people_over_army"]).kind, "people");
        assert_eq!(Scale::of_settings(Some(&json!({"goal": "people", "army": true}))).kind, "people");
    }

    #[test]
    fn a_line_keeps_its_own_score() {
        for k in ["gold_people", "people", "army", "wealth"] {
            let s = Scale::parse(&block(k));
            assert_eq!(s.line_score(&json!({"score": [7.5, 13017, 304]})), Some(7.5), "{k}");
        }
        // An old line of a plan search: [gold, people], scored by the run's rule.
        let s = Scale::yours();
        assert!((s.line_score(&json!({"score": [13017, 304]})).unwrap() - 100.0).abs() < 0.01);
        assert_eq!(s.line_score(&json!({"score": []})), None);
    }

    #[test]
    fn an_unknown_kind_still_reads() {
        let s = Scale::parse(&future());
        assert_eq!((s.label.as_str(), s.short.as_str(), s.you, s.decimals), ("castle points", "castle", Some(250.0), 1));
        assert!(s.live.is_none());
        assert!(s.live_score(&|_| Some(1.0)).is_err());
        let e = json!({"score": [12.34, 10, 20], "castle": {"walls": 7}});
        assert_eq!(s.line_score(&e), Some(12.34));
        assert_eq!(s.parts_of(&e), vec![("walls".into(), "7".into()), ("people".into(), "20".into())]);
        assert_eq!(s.fmt(12.34), "12.3");
        // A bare block: a label, gold and people.
        let bare = Scale::parse(&json!({}));
        assert_eq!((bare.kind.as_str(), bare.label.as_str(), bare.parts.len(), bare.you), ("?", "score", 2, None));
    }

    #[test]
    fn titles_give_their_score() {
        assert_eq!(Scale::score_in_title("econ7 game 3913: score 32.24 (59 gold, 98 people), round 15"), Some(32.24));
        assert_eq!(Scale::score_in_title("econ6 game 61: score 16.0 (1,280 gold, 26 people), round 3"), Some(16.0));
        assert_eq!(Scale::score_in_title("econ2 game 1764: most people at the end 40 (2,607 gold, 40 people)"), None);
    }
}
