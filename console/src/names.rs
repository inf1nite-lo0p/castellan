//! Names for the numbers in plans and logs: building types and kinds, goods, and the agent's
//! commands in words ("build 54 283 233" -> "Hovel at 283,233").
//!
//! The building table is the trainer's (shctrain/space_awlub.json and types.json: type, name,
//! kind); the goods are the agent's (shc-core addresses.rs).

/// (build type, name, building kind). A kind is what the game's records and the `sleep`,
/// `delete` and `choose` steps use; several types can share one (the gardens, the shrines).
const TYPES: &[(i64, &str, i64)] = &[
    (50, "Fletcher's Workshop", 12),
    (51, "Woodcutter's Hut", 3),
    (52, "Stockpile", 10),
    (54, "Hovel", 1),
    (55, "Ox Tether", 4),
    (56, "Quarry", 20),
    (65, "Stable", 35),
    (70, "Wheat Farm", 30),
    (71, "Hops Farm", 31),
    (72, "Apple Orchard", 32),
    (73, "Dairy Farm", 33),
    (74, "Mill", 34),
    (75, "Bakery", 17),
    (76, "Brewery", 18),
    (77, "Marketplace", 26),
    (78, "Hunter's Post", 7),
    (80, "Granary", 19),
    (81, "Armory", 11),
    (82, "Poleturner's Workshop", 14),
    (83, "Blacksmith's Workshop", 13),
    (84, "Armorer's Workshop", 15),
    (85, "Tanner's Workshop", 16),
    (86, "Mercenary Post", 8),
    (88, "Engineer's Guild", 24),
    (89, "Tunneler's Guild", 25),
    (90, "Iron Mine", 5),
    (92, "Inn", 22),
    (93, "Apothecary", 23),
    (95, "Chapel", 36),
    (96, "Church", 37),
    (97, "Cathedral", 38),
    (98, "Killing Pit", 67),
    (105, "Drawbridge", 49),
    (160, "Garden", 66),
    (161, "Garden", 66),
    (162, "Garden", 66),
    (163, "Garden", 66),
    (164, "Garden", 66),
    (165, "Garden", 66),
    (166, "Garden", 66),
    (167, "Garden", 66),
    (168, "Garden", 66),
    (169, "Garden", 66),
    (170, "Garden", 66),
    (171, "Garden", 66),
    (175, "Maypole", 65),
    (176, "Gallows", 62),
    (177, "Stocks", 63),
    (301, "Cesspit", 91),
    (302, "Cesspit", 91),
    (303, "Cesspit", 91),
    (304, "Cesspit", 91),
    (305, "Burning Stake", 92),
    (306, "Gibbet", 93),
    (307, "Dungeon", 94),
    (308, "Stretching Rack", 95),
    (310, "Chopping Block", 97),
    (311, "Dunking Stool", 98),
    (313, "Statue", 100),
    (314, "Statue", 100),
    (315, "Statue", 100),
    (316, "Statue", 100),
    (317, "Statue", 100),
    (318, "Shrine", 101),
    (319, "Shrine", 101),
    (320, "Shrine", 101),
    (321, "Shrine", 101),
    (322, "Shrine", 101),
    // (The space's newer types: trainer/shctrain/space.py.)
    (324, "Dancing Bear", 103),
    (325, "Pond", 104),
    (326, "Pond", 104),
    (327, "Pond", 104),
    (328, "Pond", 104),
    (330, "Well", 27),
    (342, "Water Pot", 70),
];

/// The agent's goods: (id, name).
const GOODS: &[(i64, &str)] = &[
    (2, "wood"),
    (3, "hops"),
    (4, "stone"),
    (6, "iron"),
    (7, "pitch"),
    (9, "wheat"),
    (10, "bread"),
    (11, "cheese"),
    (12, "meat"),
    (13, "apples"),
    (14, "ale"),
    (15, "gold"),
    (16, "flour"),
    (17, "bows"),
    (18, "crossbows"),
    (19, "spears"),
    (20, "pikes"),
    (21, "maces"),
    (22, "swords"),
    (23, "leather armor"),
    (24, "metal armor"),
];

pub const TAX: [&str; 12] =
    ["bribe 3", "bribe 2", "bribe 1", "none", "1", "2", "3", "4", "5", "6", "7", "8"];
pub const RATIONS: [&str; 5] = ["none", "half", "normal", "extra", "double"];
/// Ticks in a game month (the trainer's checkpoints, every 2,400 ticks, are three months).
pub const MONTH: i64 = 800;

/// Every building type the game has a name for: (type, name), by name. (For a list to choose from.)
#[allow(dead_code)] // (the plan editor's list)
pub fn building_types() -> Vec<(i64, &'static str)> {
    let mut v: Vec<(i64, &'static str)> = TYPES.iter().map(|t| (t.0, t.1)).collect();
    v.sort_by_key(|t| t.1);
    v.dedup_by_key(|t| t.1);
    v
}

/// The goods' names as plans write them ("wood", "stone", ...).
#[allow(dead_code)] // (the plan editor's list)
pub fn good_names() -> Vec<&'static str> {
    GOODS.iter().map(|g| g.1).collect()
}

pub fn building(ty: i64) -> String {
    TYPES.iter().find(|t| t.0 == ty).map(|t| t.1.to_string()).unwrap_or_else(|| format!("building type {ty}"))
}

/// A building kind in words ("Woodcutter's Hut"), from the first type of that kind.
pub fn kind(k: i64) -> String {
    TYPES.iter().find(|t| t.2 == k).map(|t| t.1.to_string()).unwrap_or_else(|| format!("building kind {k}"))
}

pub fn good_by_id(id: i64) -> String {
    GOODS.iter().find(|g| g.0 == id).map(|g| g.1.to_string()).unwrap_or_else(|| format!("good {id}"))
}

/// "leather_armor" -> "leather armor".
pub fn good(name: &str) -> String {
    name.replace('_', " ")
}

pub fn tax(level: i64) -> String {
    match TAX.get(level as usize) {
        Some(t) if level < 3 => t.to_string(),
        Some(_) if level == 3 => "no tax".to_string(),
        Some(t) => format!("tax {t}"),
        None => format!("tax level {level}"),
    }
}

/// The game's names of the tax levels 0..11 (its keep panel: shcbot/labels.py, read off the screen).
pub const TAX_NAMES: [&str; 12] =
    ["generous bribe", "large bribe", "small bribe", "no taxes", "low", "average", "high", "mean", "extortionate", "downright cruel", "even crueler", "crueler than cruel"];
/// The game's tax table as the agent records it once a game (frames.jsonl.gz once.taxes, columns
/// "level popularity gold_per_10_people"): for a record without it. Checked against run econ3's
/// record; the popularity column is also what atlas/mechanics/population.md measured in lab games
/// (except level 0, which gave +1 there: the game pays the bribe only when there is gold).
pub const TAX_TABLE: [[i64; 3]; 12] =
    [[0, 7, -10], [1, 5, -8], [2, 3, -6], [3, 1, 0], [4, -2, 6], [5, -4, 8], [6, -6, 10], [7, -8, 12], [8, -12, 14], [9, -16, 16], [10, -20, 18], [11, -24, 20]];
/// Rations 0..4: the popularity they give (measured: atlas/mechanics/population.md) and what each
/// person eats (atlas/mechanics/food.md: 0, 0.5, 1, 1.5, 2 portions).
pub const RATION_POPULARITY: [i64; 5] = [-8, -4, 0, 4, 8];
pub const RATION_EATS: [&str; 5] = ["eats nothing", "eats half a portion", "eats one portion", "eats 1.5 portions", "eats two portions"];

/// What a tax or rations step means: (title, popularity it gives, the rest in words, where the
/// numbers are from). `taxes`: the game's own table from the record, when it has one.
pub fn meaning(cmd: &str, taxes: Option<&[[i64; 3]]>) -> Option<(String, i64, String, &'static str)> {
    let p: Vec<&str> = cmd.split_whitespace().collect();
    let level = |k: usize| p.get(k).and_then(|v| v.parse::<i64>().ok());
    let (kind, n) = match p.first().copied() {
        Some("tax") => ("tax", level(1)?),
        Some("rations") => ("rations", level(1)?),
        Some("command") if p.get(1) == Some(&"34") => ("tax", level(2)?),
        _ => return None,
    };
    if kind == "rations" {
        let k = usize::try_from(n).ok().filter(|&k| k < 5)?;
        return Some((format!("Rations: {}", RATIONS[k]), RATION_POPULARITY[k], format!("each person {}", RATION_EATS[k]), "measured in lab games (atlas/mechanics/population.md, food.md)"));
    }
    let k = usize::try_from(n).ok().filter(|&k| k < 12)?;
    let (row, from) = match taxes.and_then(|t| t.iter().find(|r| r[0] == n)) {
        Some(r) => (*r, "the game's tax table, recorded in this game"),
        None => (TAX_TABLE[k], "the game's tax table (as recorded in run econ3)"),
    };
    let gold = match row[2].cmp(&0) {
        std::cmp::Ordering::Greater => format!("+{} gold per 10 people", row[2]),
        std::cmp::Ordering::Less => format!("pays {} gold per 10 people", -row[2]),
        std::cmp::Ordering::Equal => "no gold".to_string(),
    };
    let title = if k < 3 { format!("Tax: {}", TAX_NAMES[k]) } else if k == 3 { "Tax: none".to_string() } else { format!("Tax: {}", TAX_NAMES[k]) };
    Some((title, row[1], gold, from))
}

pub fn rations(level: i64) -> String {
    RATIONS.get(level as usize).map(|r| format!("{r} rations")).unwrap_or_else(|| format!("rations level {level}"))
}

/// What a step does, for grouping and colour.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Act {
    Build,
    Delete,
    Market,
    Tax,
    Rations,
    Sleep,
    Choose,
    Wait,
    Rule,
    Setup,
    Other,
}

/// A wait's condition in words: ("people", 144, "") -> "people at least 144".
pub fn wait_text(what: &str, n: i64, mode: &str) -> String {
    let thing = match what.split_once(':') {
        Some(("unstaffed", k)) => format!("unstaffed {}s", kind(k.parse().unwrap_or(-1))),
        _ => match what {
            "tick" => return format!("until tick {}", commas(n)),
            "pop_food" | "pop_tax" | "pop_crowding" | "pop_fear" | "pop_religion" | "pop_ale" => {
                format!("popularity from {}", &what[4..])
            }
            "ale_coverage" => "ale coverage %".into(),
            "granary_room" => "room in the granary".into(),
            "armory_room" => "room in the armory".into(),
            "jobs_open" => "open jobs".into(),
            "work_speed" => "work speed".into(),
            "piles" => "empty stockpile piles".into(),
            "idle" => "idle peasants".into(),
            "beds" => "free beds".into(),
            other => good(other),
        },
    };
    match mode {
        "below" => format!("until {thing} is below {}", commas(n)),
        "up" => format!("until {thing} rises by {}", commas(n)),
        "down" => format!("until {thing} falls by {}", commas(n)),
        "still" => format!("until {thing} has not changed for {} ticks", commas(n)),
        _ => format!("until {thing} is at least {}", commas(n)),
    }
}

fn num(parts: &[&str], i: usize) -> i64 {
    parts.get(i).and_then(|s| s.parse().ok()).unwrap_or(-1)
}

/// An agent command in words, and what kind of step it is. Takes the plan's own forms too:
/// `queue #2 ...`, `at 1200 ...`, `rule #0 ...`, and the raw `command ID ...` of a recorded human game.
pub fn describe(cmd: &str) -> (Act, String) {
    let mut cmd = cmd.trim();
    if let Some(rest) = cmd.strip_prefix("queue #") {
        cmd = rest.split_once(' ').map(|(_, c)| c).unwrap_or(rest);
    }
    if let Some(rest) = cmd.strip_prefix("at ") {
        cmd = rest.split_once(' ').map(|(_, c)| c).unwrap_or(rest);
    }
    let p: Vec<&str> = cmd.split_whitespace().collect();
    match p.first().copied().unwrap_or("") {
        "build" => (Act::Build, format!("{} at {},{}", building(num(&p, 1)), num(&p, 2), num(&p, 3))),
        "tax" => (Act::Tax, format!("Set {}", tax(num(&p, 1)))),
        "rations" => (Act::Rations, format!("Set {}", rations(num(&p, 1)))),
        "market" => {
            let n = num(&p, 3).max(1);
            let side = if p.get(1) == Some(&"sell") { "Sell" } else { "Buy" };
            (Act::Market, format!("{side} {} {} ({n} batch{} of 5)", n * 5, good(p.get(2).unwrap_or(&"?")), if n == 1 { "" } else { "es" }))
        }
        "sleep" => {
            let on = p.get(2) == Some(&"on");
            (Act::Sleep, format!("{} every {}", if on { "Put to sleep:" } else { "Wake:" }, kind(num(&p, 1))))
        }
        "commandat" => {
            // commandat KIND X Y ID params...: delete (29) or the production choice (33).
            let (k, x, y, id) = (num(&p, 1), num(&p, 2), num(&p, 3), num(&p, 4));
            match id {
                29 => (Act::Delete, format!("Delete the {} at {x},{y}", kind(k))),
                33 => (Act::Choose, format!("The {} at {x},{y} makes {}", kind(k), good_by_id(num(&p, 6)))),
                _ => (Act::Other, format!("Game command {id} on the {} at {x},{y}", kind(k))),
            }
        }
        // His own moves in a learning run (genome.command). TYPE is a building type.
        "deleteof" => {
            let which = match p.get(2).copied().unwrap_or("") {
                "idle" => "an idle".to_string(),
                w => format!("the {w}"),
            };
            (Act::Delete, format!("Delete {which} {}", building(num(&p, 1))))
        }
        "make" => (Act::Choose, format!("Every {} makes {} from now on", building(num(&p, 1)), good(p.get(2).unwrap_or(&"?")))),
        "gap" => (Act::Other, match num(&p, 1) {
            0 => "Spacing: new buildings may touch others".to_string(),
            1 => "Spacing: new buildings one tile apart from others".to_string(),
            n => format!("Spacing: new buildings {n} tiles apart from others"),
        }),
        "side" => (Act::Other, match p.get(1).copied().unwrap_or("any") {
            "any" => "Side: new buildings on any side of their landmark".to_string(),
            s => format!("Side: new buildings on the {s} side of their landmark"),
        }),
        "reach" => (Act::Other, match p.get(1).copied().unwrap_or("") {
            "near" => "Distance: new buildings close to their landmark".to_string(),
            "mid" => "Distance: new buildings a little way from their landmark".to_string(),
            "far" => "Distance: new buildings far from their landmark".to_string(),
            r => format!("Distance: {r}"),
        }),
        "wait" => {
            // wait WHAT N, or wait WHAT MODE N
            let what = p.get(1).copied().unwrap_or("?");
            let (mode, n) = if p.len() > 3 { (p[2], num(&p, 3)) } else { ("", num(&p, 2)) };
            (Act::Wait, format!("Wait {}", wait_text(what, n, mode)))
        }
        "rule" => (Act::Rule, format!("Rule {}", cmd.trim_start_matches("rule ").trim())),
        "norush" => (Act::Setup, format!("No rush until tick {}", commas(num(&p, 1)))),
        "families" => (Act::Setup, format!("Families {}", p.get(1).unwrap_or(&"?"))),
        "speed" => (Act::Setup, format!("Game speed {}", num(&p, 1))),
        "snapshot" => (Act::Setup, "Snapshot of the town".into()),
        "command" => human(&p),
        "" => (Act::Other, String::new()),
        _ => (Act::Other, cmd.to_string()),
    }
}

/// One of his moves as his action list names it ("build 55 near stockpile", "nothing", "gap 2",
/// "market sell stone 20"), in words.
pub fn policy_move(text: &str) -> String {
    let p: Vec<&str> = text.split_whitespace().collect();
    let landmark = |a: &str| match a {
        "keep" => "the keep".to_string(),
        "stockpile" => "the stockpile".to_string(),
        "granary" => "the granary".to_string(),
        "trees" => "the nearest trees".to_string(),
        "trees2" => "the second trees".to_string(),
        "trees3" => "the third trees".to_string(),
        "stone" => "the stone".to_string(),
        "stone2" => "the second stone".to_string(),
        "iron" => "the iron".to_string(),
        "iron2" => "the second iron".to_string(),
        "last" => "his last building".to_string(),
        "same" => "another of the same kind".to_string(),
        "high" => "the high ground".to_string(),
        a => a.to_string(),
    };
    match p.first().copied().unwrap_or("") {
        "" => "?".to_string(),
        "nothing" => "do nothing".to_string(),
        "build" if p.get(2) == Some(&"near") => format!("build a {} near {}", building(num(&p, 1)), landmark(p.get(3).copied().unwrap_or("?"))),
        "build" => format!("build a {}", building(num(&p, 1))),
        "market" => format!("{} {} (lot {})", if p.get(1) == Some(&"sell") { "sell" } else { "buy" }, good(p.get(2).unwrap_or(&"?")), p.get(3).unwrap_or(&"1")),
        _ => {
            let d = describe(text).1;
            let mut c = d.chars();
            match c.next() {
                Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
                None => text.to_string(),
            }
        }
    }
}

/// A raw game command, as a recorded human game has them: `command ID p0 p1 ...`.
fn human(p: &[&str]) -> (Act, String) {
    let v = |i: usize| num(p, i + 2);
    match num(p, 1) {
        28 => (Act::Build, format!("{} at {},{}", building(v(2)), v(0), v(1))),
        34 => (Act::Tax, format!("Set {}", tax(v(0)))),
        35 => (Act::Rations, format!("Set {}", rations(v(0)))),
        38 => (Act::Market, format!("{} 5 {}", if v(0) == 1 { "Sell" } else { "Buy" }, good_by_id(v(1)))),
        29 => (Act::Delete, format!("Delete building record {}", v(0))),
        33 => (Act::Choose, format!("Building record {} makes {}", v(0), good_by_id(v(1)))),
        43 => (Act::Sleep, format!("Sleep or wake every {} (game command 43)", kind(v(0)))),
        id => (Act::Other, format!("Game command {id} ({})", p[2..].join(" "))),
    }
}

pub fn commas(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_in_words() {
        assert_eq!(describe("build 54 283 233"), (Act::Build, "Hovel at 283,233".into()));
        assert_eq!(describe("queue #3 build 51 1 2").1, "Woodcutter's Hut at 1,2");
        assert_eq!(describe("at 23111 market sell iron 10").1, "Sell 50 iron (10 batches of 5)");
        assert_eq!(describe("market buy meat 1").1, "Buy 5 meat (1 batch of 5)");
        assert_eq!(describe("tax 11").1, "Set tax 8");
        let m = meaning("tax 6", None).unwrap();
        assert_eq!((m.0.as_str(), m.1, m.2.as_str()), ("Tax: high", -6, "+10 gold per 10 people"));
        let m = meaning("command 34 1 0 0 0 0 0", None).unwrap();
        assert_eq!((m.0.as_str(), m.1, m.2.as_str()), ("Tax: large bribe", 5, "pays 8 gold per 10 people"));
        assert_eq!(meaning("tax 3", None).unwrap().0, "Tax: none");
        // the record's own table first
        let own = [[6, -7, 11]];
        assert_eq!(meaning("tax 6", Some(&own)).unwrap().1, -7);
        let m = meaning("rations 3", None).unwrap();
        assert_eq!((m.0.as_str(), m.1), ("Rations: extra", 4));
        assert!(meaning("rations 9", None).is_none() && meaning("tax 12", None).is_none() && meaning("build 1 2 3", None).is_none());
        assert_eq!(describe("tax 3").1, "Set no tax");
        assert_eq!(describe("tax 0").1, "Set bribe 3");
        assert_eq!(describe("rations 4").1, "Set double rations");
        assert_eq!(describe("sleep 7 on").1, "Put to sleep: every Hunter's Post");
        assert_eq!(describe("commandat 65 187 344 29 0 50 0"), (Act::Delete, "Delete the Maypole at 187,344".into()));
        assert_eq!(describe("commandat 12 10 20 33 0 18 0").1, "The Fletcher's Workshop at 10,20 makes crossbows");
        assert_eq!(describe("wait people 144").1, "Wait until people is at least 144");
        assert_eq!(describe("wait stone below 4049").1, "Wait until stone is below 4,049");
        assert_eq!(describe("wait unstaffed:3 2").1, "Wait until unstaffed Woodcutter's Huts is at least 2");
        assert_eq!(describe("command 28 43 216 54 4 15 0"), (Act::Build, "Hovel at 43,216".into()));
        assert_eq!(describe("command 38 0 2 0 0 0 0").1, "Buy 5 wood");
        assert_eq!(describe("command 34 5 0 0 0 0 0").1, "Set tax 2");
        assert_eq!(describe("norush 24000").0, Act::Setup);
    }

    #[test]
    fn names() {
        assert_eq!(kind(3), "Woodcutter's Hut");
        assert_eq!(kind(9999), "building kind 9999");
        assert_eq!(building(1), "building type 1");
        assert_eq!(good("leather_armor"), "leather armor");
        assert_eq!(commas(-1234567), "-1,234,567");
    }
}
