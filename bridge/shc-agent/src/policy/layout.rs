//! `policy layout on`: how his buildings stand (packed in, standing free, out of a worker's
//! reach) and how far the anchors are from a stockpile and a granary on foot. Read from the
//! game's per-tile building records and its walk bits (`land`); the three walking searches are
//! made again only when a building record (any player's) or a walk bit changes, and kept otherwise.

use shc_core::addresses::Layout;

use super::core::{self, Town, PLACE_ANCHORS};
use super::Anchors;
use crate::land::{self, SIZE};

/// What was counted at the last change of the buildings (the walks are `land::Searched`'s).
pub struct Cache {
    sig: u64,
    /// (boxed, free, n, unreached) of the player's buildings.
    counts: (i64, i64, i64, i64),
}

/// Every building record (any player): id, owner, kind, place, and the record count.
/// (The same values `server::records` reads, read in place: the building table is a fixed array
/// in the game's data section; a field at an address its size does not divide reads -1, as there.)
pub(super) fn signature(l: &Layout) -> u64 {
    let last = crate::mem::Ty::I32.read(l.buildings).unwrap_or(0).clamp(0, 10_000) as u32;
    let w16 = |a: u32| if a % 2 == 0 { unsafe { (a as *const i16).read() as i64 } } else { -1 };
    let w32 = |a: u32| if a % 4 == 0 { unsafe { (a as *const i32).read() as i64 } } else { -1 };
    let mut h: u64 = 0xcbf29ce484222325 ^ last as u64;
    for id in 1..=last {
        let rec = l.buildings + id * l.building_stride;
        let b = &l.building;
        for v in [id as i64, w16(rec + b.owner), w16(rec + b.kind), w16(rec + b.x), w16(rec + b.y), w32(rec + b.stamp)] {
            h = (h ^ v as u64).wrapping_mul(0x100000001b3);
        }
    }
    h
}

/// Fills `t`'s layout inputs (but `gap_now`). Returns whether the searches were made again.
/// `found`: made for this reading's buildings and walk bits, with the walks from the stores.
pub fn read(l: &Layout, player: u32, anchors: &Anchors, cache: &mut Option<Cache>, t: &mut Town, walks: &land::Walks, found: &land::Searched) -> bool {
    // (The buildings and the walk bits: a tree that falls changes the walk bits, no record.)
    let sig = signature(l) ^ walks.key().rotate_left(17);
    let fresh = cache.as_ref().is_none_or(|c| c.sig != sig);
    let [from_pile, from_granary] = found.stores.as_ref().expect("asked for with the layout on");
    if fresh {
        let from_keep = &found.keep;
        // His footprints, from the map's per-tile records.
        let mine: std::collections::BTreeMap<u32, (i64, i64)> =
            crate::server::records(l, Some(player)).into_iter().map(|r| (r.id, (r.need, r.have))).collect();
        let mut tiles: std::collections::BTreeMap<i64, Vec<(i32, i32)>> = Default::default();
        for &id in mine.keys() {
            let fp = found.foot_of(id as i64);
            if !fp.is_empty() {
                tiles.insert(id as i64, fp.to_vec());
            }
        }
        let at = |x: i32, y: i32| if land::on_map(x, y) { land::building_at(x, y) } else { 0 };
        let reached = |x: i32, y: i32| land::on_map(x, y) && from_keep[(y * SIZE + x) as usize] >= 0;
        let (mut boxed, mut free, mut unreached) = (0, 0, 0);
        let mut cut: Vec<u32> = Vec::new();
        for (&id, fp) in &tiles {
            let (n, touch) = core::edges(fp, id, at);
            boxed += (n > 0 && 4 * touch >= 3 * n) as i64;
            free += (touch == 0) as i64;
            if mine.get(&(id as u32)).is_some_and(|w| w.0 > 0) && !core::reached_beside(fp, id, at, reached) {
                unreached += 1;
                cut.push(id as u32);
            }
        }
        crate::hands::set_cut_off(l, &cut);
        *cache = Some(Cache { sig, counts: (boxed, free, tiles.len() as i64, unreached) });
    }
    let c = cache.as_ref().expect("made above");
    (t.lay_boxed, t.lay_free, t.lay_n, t.lay_unreached) = c.counts;
    for slot in 0..=PLACE_ANCHORS {
        let a = if slot == PLACE_ANCHORS { core::A_HIGH } else { slot };
        (t.walk_pile[slot], t.walk_granary[slot]) = match anchors[a] {
            Some((x, y)) => (land::to(from_pile, x, y), land::to(from_granary, x, y)),
            None => (-1, -1),
        };
    }
    fresh
}
