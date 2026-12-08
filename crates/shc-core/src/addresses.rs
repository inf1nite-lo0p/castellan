//! Where the game keeps things, per build.
//!
//! Every entry here was found with the agent's value search or by reading the game's code, and
//! confirmed against the screen; the comment on each says how. Add an entry only once it has
//! been confirmed the same way.

use crate::version::Build;

/// A 32-bit field of a player's block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    /// Byte offset from the start of the player's block.
    pub offset: u32,
}

const fn f(name: &'static str, offset: u32) -> Field {
    Field { name, offset }
}

/// A kind of goods, by the game's own number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Good {
    pub name: &'static str,
    pub id: u32,
}

/// Everything address-specific about one build.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// Player `n`'s block (players are numbered 1..=8, as the game does) starts at
    /// `players + n * stride`. The game computes `n * stride` inline (`n * 14836`).
    pub players: u32,
    pub stride: u32,
    pub max_player: u32,
    /// The fields `state` reports.
    pub fields: &'static [Field],
    /// Goods `state` reports, by the game's goods number.
    pub goods: &'static [Good],
    /// `int[goods]` in the player block: goods in the stockpile (and granary), what can be
    /// spent. Good `g` is at `goods_stock + 4 * g`.
    pub goods_stock: u32,
    /// `int[goods]`: goods the player owns that are not in a store yet, such as starting goods
    /// waiting for stockpile space. Peasants carry them in one at a time.
    pub goods_undelivered: u32,
    /// Game speed (`u32`): 20..=90. The +/- keys step it by 5 within those limits.
    pub speed: u32,
    /// The in-game year (`u32`), e.g. 1186.
    pub year: u32,
    /// The in-game month (`u32`), 0 = January.
    pub month: u32,
    /// The number of the player at this computer (`u32`).
    pub local_player: u32,
    /// The game mode (`u32`); see [`Layout::offline_modes`].
    pub game_mode: u32,
    /// Modes confirmed to be offline single-player. Commands that change the game run only in
    /// these: the agent must never act in a multiplayer game.
    pub offline_modes: &'static [u32],
    /// Tax level shown on the keep's slider: 0..=2 bribes, 3 none, 4..=11 rising taxes.
    pub tax: u32,
    /// The tax level the game last committed; equal to `tax` once a change is taken.
    pub tax_committed: u32,
    /// Rations: 0 none, 1 half, 2 normal, 3 extra, 4 double.
    pub rations: u32,
    /// `void set_rations(int level)` (cdecl): sets the local player's rations, plays the speech,
    /// stamps the time. Like the tax commit it sends a network command instead in multiplayer.
    pub fn_set_rations: u32,
    /// The command queue (`this` for `fn_queue_command`); the UI issues every player action
    /// through it, single player included.
    pub command_queue: u32,
    /// `void __thiscall queue_command(queue, int id)`: queue command `id` with the parameters
    /// currently in `command_params`.
    pub fn_queue_command: u32,
    /// Six 32-bit parameter slots read by the command handlers.
    pub command_params: u32,
    /// Command ids (index into the handler table at 0x663434).
    pub cmd_build: u32,
    /// The map object (`this` for `fn_building_size`).
    pub map: u32,
    /// `int __thiscall building_size(map, int type)`: footprint size of a building type; < 0
    /// when the type cannot be placed.
    pub fn_building_size: u32,
    /// `void __thiscall check_placement(map, int player, int x, int y, int type, int size)`:
    /// the game's own placement rules (ground, water, people, territory...). Writes its verdict
    /// to `map + placement_blocked` (non-zero: refused) and nearby scratch fields. The place
    /// function calls it first and gives up when blocked; the build menu calls it for its preview.
    pub fn_check_placement: u32,
    /// `int __thiscall can_afford(costs, int type, int player, int zero)`: 1 if the player has the
    /// goods and gold for `type`. The build menu calls it before queuing a build (and the game
    /// shows its "not enough ..." message when it fails); the build handler does not, so a
    /// build that skips it would be free.
    pub fn_can_afford: u32,
    pub costs: u32,
    pub placement_blocked: u32,
    /// The build menu's current value for the 5th build parameter (15 in a normal game).
    pub ui_build_param5: u32,
    /// The value the build menu sends as the 6th build parameter.
    pub ui_build_param6: u32,
    /// The building records: record `i` (1-based; record 0 is a header whose first word is the
    /// highest record in use) at `buildings + i * building_stride`.
    pub buildings: u32,
    pub building_stride: u32,
    /// The map to start, a NUL-terminated name without `.map` (80 bytes), e.g.
    /// "Aw-Lub-1x1-By_Ahilles".
    pub map_name: u32,
    /// The skirmish settings block (`this` for `fn_prepare_settings`).
    pub settings: u32,
    /// `void __thiscall prepare_settings(settings)`: the front end calls it before starting a
    /// single-player game.
    pub fn_prepare_settings: u32,
    /// `void start_game(int zero)` (cdecl): loads `map_name` + ".map" and starts it with the
    /// settings. Called by the front end (single player) and by the multiplayer start command.
    pub fn_start_game: u32,
    /// `void commit_tax(void)`: takes the local player's `tax` (plays the speech, stamps the
    /// time). The keep panel calls it after drawing its slider.
    pub fn_commit_tax: u32,
}

impl Layout {
    pub fn block(&self, player: u32) -> Option<u32> {
        (1..=self.max_player)
            .contains(&player)
            .then(|| self.players + player * self.stride)
    }

    pub fn addr(&self, player: u32, offset: u32) -> Option<u32> {
        self.block(player).map(|b| b + offset)
    }

    pub fn field(&self, name: &str) -> Option<&'static Field> {
        self.fields.iter().find(|f| f.name == name)
    }
}

/// SHC 1.1, found 2026-12-08 on Aw-Lub (1v1 against Sultan, the local player is player 1):
/// * `popularity` followed the scribe's book 97 → 98 → 99 → 100 month by month.
/// * `gold` matched the book (3000, then 3003 after the first tax). At the start of a game the
///   starting gold is counted up over a few seconds (2380, 2921, 2948, 3000 after a restart),
///   so read it once it stops changing.
/// * goods matched the stockpile list (wood 4 after a granary, stone 150, iron 25, pitch 48);
///   `bread` is 200 in Sultan's block, its untouched starting stock.
/// * `housing` and `people` were both 10, then 18 after a hovel; after a second hovel housing
///   jumped straight to 26 while people climbed 20, 22, 24 as peasants walked in.
/// * `tax` went 3 → 4 → 5 as the keep slider stepped "No taxes" → "Average taxes".
/// * Code: `local_player`, `stride`, the block base and the tax pair come from the commit
///   function at 0x464C50, which computes `[0x1768E54] * 14836` and reads `+0xD60944/+0xD60950`.
/// * `rations` is written by `set_rations` (0x464DE0: `[local * 14836 + 0xD60948] = level`); the
///   reset that sets tax to 3 sets it beside, and it read 2 (normal) in a fresh game.
/// * `year`/`month` matched the date bar ("Dec 1185" = 1185/11) and ticked 1186/0, 1, 2, 3, 4
///   with the months.
/// * `speed` went 50 → 55 → 60 with two presses of numpad +; the key handler (0x4AC040) adds 5
///   and clamps to 90, the - handler subtracts 5 and clamps to 20.
/// * Commands: the build menu (0x43DDCF) fills `command_params` with x, y, type, size and two
///   menu values, then calls `queue_command(0x1C)`; handler 0x1C (0x482850, entry 0x1C of the
///   table at 0x663434) unpacks them and calls the map's place-building method (0x4FC680) for
///   the issuing player. Entry 0x22 is the tax handler, which confirms the table is indexed by
///   command id. Selecting buildings in the menu gave types hovel 54, chapel 95, church 96 and
///   sizes 4, 6, 9 from `building_size`.
/// * `buildings`: the stockpile delivery code indexes records by `n * 812` from 0x1A49AD8;
///   records 1-9 and 19-22 were ours (owner word +0xEA = 1), 10-18 Sultan's, the header said 22.
/// * `game_mode` is 3 in a skirmish. The commit function sends the tax over the network when
///   it is 4, so 4 is taken to be multiplayer; only 3 is allowed until others are confirmed.
const CRUSADER_11: Layout = Layout {
    players: 0x00D6_0000,
    stride: 0x39F4,
    max_player: 8,
    fields: &[
        f("tax", 0x944),
        f("rations", 0x948),
        f("housing", 0x9A4),
        f("people", 0x9A8),
        f("popularity", 0xD74),
        f("gold", 0xD78),
    ],
    goods: &[
        Good { name: "wood", id: 2 },
        Good { name: "hops", id: 3 },
        Good { name: "stone", id: 4 },
        Good { name: "iron", id: 6 },
        Good { name: "pitch", id: 7 },
        Good { name: "wheat", id: 9 },
        Good { name: "bread", id: 10 },
        Good { name: "apples", id: 13 },
        Good { name: "ale", id: 14 },
        Good { name: "flour", id: 16 },
    ],
    goods_stock: 0xE00,
    goods_undelivered: 0xD9C,
    speed: 0x00D1_9F08,
    year: 0x0176_8CB8,
    month: 0x0176_8CBC,
    local_player: 0x0176_8E54,
    game_mode: 0x00D1_9EA8,
    offline_modes: &[3],
    tax: 0x944,
    tax_committed: 0x950,
    fn_commit_tax: 0x0046_4C50,
    rations: 0x948,
    map_name: 0x0176_4F4C,
    settings: 0x008F_5240,
    fn_prepare_settings: 0x0048_A000,
    fn_start_game: 0x0042_D690,
    command_queue: 0x0168_75E0,
    fn_queue_command: 0x0048_00F0,
    command_params: 0x016D_9FB8,
    cmd_build: 0x1C,
    map: 0x00FB_B5E8,
    fn_building_size: 0x004F_C470,
    fn_check_placement: 0x004F_7D70,
    fn_can_afford: 0x0045_70F0,
    costs: 0x00D2_FBF0,
    placement_blocked: 0x0055_4934,
    ui_build_param5: 0x0150_FF28,
    ui_build_param6: 0x01BD_91C8,
    buildings: 0x01A4_9AD8,
    building_stride: 0x32C,
    fn_set_rations: 0x0046_4DE0,
};

pub fn layout(build: Build) -> &'static Layout {
    match build {
        Build::Crusader11 => &CRUSADER_11,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_one_matches_what_was_found_in_game() {
        let l = layout(Build::Crusader11);
        let at = |name: &str| l.addr(1, l.field(name).unwrap().offset);
        assert_eq!(at("housing"), Some(0xD6_4398));
        assert_eq!(at("popularity"), Some(0xD6_4768));
        assert_eq!(at("gold"), Some(0xD6_476C));
        assert_eq!(at("tax"), Some(0xD6_4338));
        assert_eq!(l.addr(1, l.goods_stock + 4 * 2), Some(0xD6_47FC)); // wood, as found
        assert!(l.goods.iter().any(|g| g.name == "wood" && g.id == 2));
    }

    #[test]
    fn player_numbers_are_one_to_eight() {
        let l = layout(Build::Crusader11);
        assert!(l.block(0).is_none());
        assert!(l.block(8).is_some());
        assert!(l.block(9).is_none());
    }
}
