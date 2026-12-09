//! Why a planned step was refused, as fields a program can read: a reason code beside the error
//! text the result line already has (the text is unchanged), and for a building that could not be
//! paid for, which goods were short and by how much.
//!
//! The codes come from the error texts of `actions.rs` (the one place that makes them) and from
//! the plan itself ("missed"); the shortfall is the game's cost table for the building's kind less
//! what the stores hold at the moment of the refusal.

use shc_core::addresses::Layout;
use shc_core::json::{string, Obj};

use crate::actions::Action;

/// The goods a building's cost is in, in the order of the game's cost table.
const COST_GOODS: [(&str, u32); 5] = [("wood", 2), ("stone", 4), ("iron", 6), ("pitch", 7), ("gold", 15)];

/// `int __thiscall kind_of(buildings, type)`: the building kind a build type makes (the game's own
/// lookup, called by its can-afford check at 0x457116).
const FN_KIND_OF: u32 = 0x0040_9870;

/// The kind a build type makes. Game thread only.
pub fn kind_of(l: &Layout, ty: i32) -> i64 {
    unsafe {
        let f: unsafe extern "thiscall" fn(u32, i32) -> i32 = std::mem::transmute(FN_KIND_OF as usize);
        f(l.buildings, ty) as i64
    }
}

/// What a building kind costs: [wood, stone, iron, pitch, gold].
pub fn cost(l: &Layout, kind: i64) -> [i64; 5] {
    let mut c = [0; 5];
    if !(0..l.building_kinds as i64).contains(&kind) {
        return c;
    }
    for (i, v) in c.iter_mut().enumerate() {
        *v = unsafe { ((l.building_costs + kind as u32 * 20 + 4 * i as u32) as *const i32).read_unaligned() } as i64;
    }
    c
}

fn code(err: &str) -> &'static str {
    let starts = |p: &str| err.starts_with(p);
    if starts("cannot afford") {
        "cannot_afford"
    } else if starts("the game refuses") {
        "placement"
    } else if starts("missed") {
        "missed"
    } else if starts("you have no marketplace") {
        "no_marketplace"
    } else if starts("no building") {
        "no_building"
    } else if err.contains("is not yours") {
        "not_yours"
    } else if starts("the game will not delete") {
        "delete_refused"
    } else if starts("the delete tool would not pick") {
        "delete_other"
    } else if starts("the game kept tax") {
        "tax_kept"
    } else if starts("the game kept rations") {
        "rations_kept"
    } else if err.contains("offline") || err.contains("multiplayer") {
        "not_offline"
    } else if starts("that is you") {
        "that_is_you"
    } else {
        "other"
    }
}

/// The game's placement reason number in an error text: "... (reason N)".
fn reason(err: &str) -> Option<i64> {
    let at = err.rfind("(reason ")? + 8;
    err[at..].trim_end_matches(')').trim().parse().ok()
}

/// `{"code", ...}` for a refusal of `action` with `err`. For `cannot_afford`: "kind", "cost"
/// {good: n} and "short" {good: n} (goods with less in the stores than the cost, by how much); for
/// `placement`: "reason" (the game's number; 0 = no message: ground taken or unsuitable) and
/// "text" (the game's message). Game thread only (reads the stores and the game's tables).
pub fn json(l: &Layout, action: Option<&Action>, err: &str) -> String {
    let c = code(err);
    let mut o = Obj::new().raw("code", &string(c));
    match (c, action) {
        ("cannot_afford", Some(Action::Build { ty, .. })) => {
            let kind = kind_of(l, *ty);
            let need = cost(l, kind);
            let player = crate::server::local_player(l).ok();
            let (mut cost_o, mut short_o) = (Obj::new(), Obj::new());
            for (i, (name, good)) in COST_GOODS.iter().enumerate() {
                if need[i] <= 0 {
                    continue;
                }
                cost_o = cost_o.int(name, need[i]);
                let have = player.map_or(0, |p| crate::server::stock(l, p, *good).1);
                if have < need[i] {
                    short_o = short_o.int(name, need[i] - have);
                }
            }
            o = o.int("kind", kind).raw("cost", &cost_o.finish()).raw("short", &short_o.finish());
        }
        ("placement", _) => {
            o = o.int("reason", reason(err).unwrap_or(-1));
            if let Some(t) = err.split(": ").nth(1) {
                o = o.raw("text", &string(t.rsplit_once(" (reason").map_or(t, |p| p.0)));
            }
        }
        _ => {}
    }
    o.finish()
}
