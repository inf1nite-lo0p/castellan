//! `policy layout on`: how his buildings stand (packed in, standing free, out of a worker's
//! reach) and how far the anchors are from a stockpile and a granary on foot. Read from the
//! game's per-tile building records and its walk bits (`land`); the three walking searches are
//! made again only when a building record changes (any player's), and kept otherwise.

use shc_core::addresses::Layout;

use super::core::{self, Town, PLACE_ANCHORS};
use super::Anchors;
use crate::land::{self, SIZE};

/// What was searched at the last change of the buildings.
pub struct Cache {
    sig: u64,
    from_pile: Vec<i32>,
    from_granary: Vec<i32>,
    /// (boxed, free, n, unreached) of the player's buildings.
    counts: (i64, i64, i64, i64),
}

/// Every building record (any player): id, owner, kind, place, and the record count.
pub(super) fn signature(l: &Layout) -> u64 {
    let recs = crate::server::records(l, None);
    let mut h: u64 = 0xcbf29ce484222325 ^ recs.len() as u64;
    for r in &recs {
        for v in [r.id as i64, r.owner, r.kind, r.x, r.y, r.stamp] {
            h = (h ^ v as u64).wrapping_mul(0x100000001b3);
        }
    }
    h
}

/// Fills `t`'s layout inputs (but `gap_now`). Returns whether the searches were made again.
pub fn read(l: &Layout, player: u32, anchors: &Anchors, cache: &mut Option<Cache>, t: &mut Town) -> bool {
    let sig = signature(l);
    let fresh = cache.as_ref().is_none_or(|c| c.sig != sig);
    if fresh {
        let p = player as i64;
        let from_keep = land::from_keep(l, p);
        let (from_pile, from_granary) = (land::from_home(l, p).1, land::from_granaries(l, p));
        // His footprints, from the map's per-tile records.
        let mine: std::collections::BTreeMap<u32, (i64, i64)> =
            crate::server::records(l, Some(player)).into_iter().map(|r| (r.id, (r.need, r.have))).collect();
        let mut tiles: std::collections::BTreeMap<i64, Vec<(i32, i32)>> = Default::default();
        for y in 0..SIZE {
            for x in 0..SIZE {
                if land::on_map(x, y) {
                    let id = land::building_at(x, y);
                    if id > 0 && mine.contains_key(&(id as u32)) {
                        tiles.entry(id).or_default().push((x, y));
                    }
                }
            }
        }
        let at = |x: i32, y: i32| if land::on_map(x, y) { land::building_at(x, y) } else { 0 };
        let reached = |x: i32, y: i32| land::on_map(x, y) && from_keep[(y * SIZE + x) as usize] >= 0;
        let (mut boxed, mut free, mut unreached) = (0, 0, 0);
        for (&id, fp) in &tiles {
            let (n, touch) = core::edges(fp, id, at);
            boxed += (n > 0 && 4 * touch >= 3 * n) as i64;
            free += (touch == 0) as i64;
            if mine.get(&(id as u32)).is_some_and(|w| w.0 > 0) && !core::reached_beside(fp, id, at, reached) {
                unreached += 1;
            }
        }
        *cache = Some(Cache { sig, from_pile, from_granary, counts: (boxed, free, tiles.len() as i64, unreached) });
    }
    let c = cache.as_ref().expect("made above");
    (t.lay_boxed, t.lay_free, t.lay_n, t.lay_unreached) = c.counts;
    for slot in 0..=PLACE_ANCHORS {
        let a = if slot == PLACE_ANCHORS { core::A_HIGH } else { slot };
        (t.walk_pile[slot], t.walk_granary[slot]) = match anchors[a] {
            Some((x, y)) => (land::to(&c.from_pile, x, y), land::to(&c.from_granary, x, y)),
            None => (-1, -1),
        };
    }
    fresh
}
