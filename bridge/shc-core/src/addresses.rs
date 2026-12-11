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

/// One building record's fields: offsets in the record, all 16-bit.
#[derive(Clone, Copy, Debug)]
pub struct BuildingRecord {
    /// Internal kind (not the build menu type).
    pub kind: u32,
    /// Owning player, 1..=8.
    pub owner: u32,
    /// Origin tile.
    pub x: u32,
    pub y: u32,
    /// `i32` stamp the game gives each record; commands about a building carry it and the
    /// game ignores them if the record no longer has it (so a stale command cannot hit a
    /// building built later in the same slot).
    pub stamp: u32,
    /// How many workers the building takes, and how many it has now (0 and 0 for a building
    /// with no job: a hovel, a stockpile). Found by building more woodcutter's huts than there
    /// were people: need 1, have 0 until a peasant is assigned; the worker's unit id follows.
    pub workers_need: u32,
    pub workers_have: u32,
}

/// One unit record's fields: offsets in the record, all 16-bit.
#[derive(Clone, Copy, Debug)]
pub struct UnitRecord {
    /// 0 for a free record; 2 for a live unit. The game writes `unit_remove` to take a unit
    /// out of play (the code at 0x4310DE does it for special units it tracks per player).
    pub state: u32,
    /// Unit type: 1 peasant, 22 archer, 24 spearman (European); 72, 76 the Sultan's troops.
    pub kind: u32,
    /// Owning player, 1..=8.
    pub owner: u32,
    /// `i32` stamp, like a building's: the per-player unit slots store it with the record.
    pub stamp: u32,
    /// The tile the unit stands on.
    pub x: u32,
    pub y: u32,
}

/// The skirmish settings block's fields: offsets in `settings`, as `prepare_settings` copies
/// them into the game. Per-player tables are indexed by player number (1..=8; entry 0 unused).
#[derive(Clone, Copy, Debug)]
pub struct Setup {
    /// The map name, NUL-terminated, `map_len` bytes with the NUL.
    pub map: u32,
    pub map_len: u32,
    /// `u8` per player: the order players are listed in (1, 2, ...); the game rebuilds it.
    pub order: u32,
    /// `u8` per player: team, 0 for none (everyone for themselves); players with the same
    /// non-zero team are allies. 255 where no one plays.
    pub team: u32,
    /// `u8` per start position on the map: who starts there, as player number - 1
    /// (0 = player 1), or `slot_empty`. `slots` positions. The skirmish menu keeps its own
    /// table, changed by dragging shields on its minimap, and copies it here; `prepare_settings`
    /// copies this one to the game's (0x1768E48 in 1.1, the loop at 0x48A0A8).
    pub slot: u32,
    pub slots: u32,
    pub slot_empty: u8,
    /// `i32`: the player you are (1-based; 0 in a game that has not been through the skirmish
    /// screen). `prepare_settings` copies it to the game's local player (0x1768E54 in 1.1).
    pub you: u32,
    /// Three `i32` game options the skirmish screen sets (3, 1, 4 by default). The third picks
    /// the starting resources (rows of the tables at 0x5EBDB8 and 0x5EC5B0, levels 0..=4, read
    /// at 0x42949A); the first two are not identified yet. 0 in a fresh game.
    pub options: u32,
    /// `i32` per player: the AI lord, 0 for a human.
    pub lord: u32,
    /// The whole block's size: what `prepare_settings` reads and the game saves at each start
    /// (0x489EC0); also per-player values at +0xA8 and +0xCC and options at +0xF4..=+0x104
    /// that are not identified yet (starting gold and the like).
    pub size: u32,
    /// Lords are numbered 1..=lords.
    pub lords: u32,
    /// Lord `n`'s name is `text(lord_text.0, lord_text.1 + lord_text.2 * n)`.
    pub lord_text: (u32, u32, u32),
}

/// The fields the scribe's popularity report (0x446700..) reads, as offsets in a player's
/// block. Its factors are in 1/25 of a point; the report shows them divided by 25.
#[derive(Clone, Copy, Debug)]
pub struct PopularityFields {
    /// People counted for popularity; the report shows 0 for every factor while it is 0.
    pub people: u32,
    /// Food in the granary (0: -8 whatever the rations).
    pub food: u32,
    /// Rations 0 none .. 4 double: -8, -4, 0, +4, +8.
    pub rations: u32,
    /// Kinds of food eaten: 2, 3, 4 give +1, +2, +3.
    pub food_kinds: u32,
    /// Tax 0..=11: +7 +5 +3 (bribes; +1 with no gold), +1 (none), -2 -4 -6 -8 -12 -16 -20 -24.
    pub tax: u32,
    /// Housing use in percent: over 100, 120, 140, 160, 180 gives -2, -4, -6, -8, -10.
    pub crowding: u32,
    /// Fear factor -5..=5, worth its value in points: (good - bad) / (people / 16 + 1), rounded
    /// toward zero and clamped (0x40CBE0). Every good thing (maypole, garden, statue, shrine...)
    /// and every bad thing (gallows, stocks, cesspit, dungeon...) counts one, whatever it costs.
    pub fear: u32,
    pub good_things: u32,
    pub bad_things: u32,
    /// Work speed in percent, 100 - 10 * fear: 150 at -5 (workers make more per trip,
    /// 0x56A000), 50 at +5 (workers stop for breaks, 0x569D60).
    pub work_speed: u32,
    /// Religion coverage in percent: 25, 50, 75, 95 and up give +2, +4, +6, +8; a church
    /// adds +1 and a cathedral +2.
    pub religion: u32,
    pub church: u32,
    pub cathedral: u32,
    /// Inns serving ale: coverage = inns * 3000 / people percent (one inn per 30 people),
    /// 25, 50, 75, 100 give +2, +4, +6, +8 (0x458800).
    pub inns: u32,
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
    /// `int[goods]`: goods the player owns that have not reached `goods_stock` yet: starting
    /// goods still counting in (wood about one a tick, gold in a few steps) and goods waiting
    /// for a store to put them in. Good `g` is at `goods_pending + 4 * g`.
    pub goods_pending: u32,
    /// The goods number of gold: the starting gold counts in through `goods_pending` too.
    pub good_gold: u32,
    /// Game speed (`u32`): 20..=90. The +/- keys step it by 5 within those limits.
    pub speed: u32,
    /// The in-game year (`u32`), e.g. 1186.
    pub year: u32,
    /// The in-game month (`u32`), 0 = January.
    pub month: u32,
    /// Game ticks since the map started (`u32`, the economy object's +0x51A24, stepped once per
    /// tick at 0x455D0D). Ticks per second equal the speed setting (measured 49.8 at 50, 995 at
    /// 1000); a month is 800 ticks.
    pub tick: u32,
    /// The game's update calls the tick step here: `call fn_tick` (E8 rel32), with `this` =
    /// `economy`. The agent's plan hook redirects this one call to run planned actions right
    /// after the tick counter steps, and puts it back on unload.
    pub tick_call: u32,
    /// The random table's seed (`i32`; the table object is 4 bytes before it). Each new game
    /// fills the game's 20,000-number random table from it (0x42D958 -> 0x46C600); it starts
    /// as time(NULL) when the game is launched and a multiplayer host sends its own, so every
    /// player's game draws the same numbers. Set it before a restart to replay a game.
    pub random_seed: u32,
    pub fn_tick: u32,
    /// The number of the player at this computer (`u32`).
    pub local_player: u32,
    /// The game mode (`u32`); see [`Layout::offline_modes`].
    pub game_mode: u32,
    /// Modes confirmed to be offline single-player. Commands that change the game run only in
    /// these: the agent must never act in a multiplayer game.
    pub offline_modes: &'static [u32],
    /// The network mode (`i32`, the command queue's +0x618): 0 offline (0x63 in an offline game
    /// after a multiplayer session; the game treats both as offline), else multiplayer. `game_mode` alone does not tell: a local multiplayer game on Aw-Lub
    /// showed game mode 3, like a skirmish, with this at 1 (2026-12-08). The game itself tests
    /// this one before sending commands over the network (0x47ABA0, 0x455CA6).
    pub net_mode: u32,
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
    /// The queue's records (offsets from `command_queue`): the one being queued is
    /// `queue_records + index * queue_stride` with index at `queue_index`; in it `+0` is the
    /// frame it runs on (the frame counter `frame` plus the network delay at `queue_delay`, 0
    /// offline), `+4` the player (from `queue_player`, the local player), `+8` the command id.
    pub queue_index: u32,
    pub queue_records: u32,
    pub queue_stride: u32,
    pub queue_player: u32,
    pub queue_delay: u32,
    /// The player a running command acts for (`i32`, offset from `command_queue`): the runner
    /// sets it from the record's player field just before calling the handler (0x47ABA0: the
    /// local player offline, else the slot whose network id matches).
    pub queue_acting: u32,
    /// The game's frame counter (`i32`), stepped right before each tick (one ahead of `tick`).
    pub frame: u32,
    /// `void __thiscall queue_command(queue, int id)`: queue command `id` with the parameters
    /// currently in `command_params`.
    pub fn_queue_command: u32,
    /// Six 32-bit parameter slots read by the command handlers.
    pub command_params: u32,
    /// Command ids (index into the handler table at 0x663434).
    pub cmd_build: u32,
    /// Market: params [0 buy | 1 sell, good]; one batch per command. The command does not
    /// check for a marketplace (the UI does), so the bridge checks for `market_kind`.
    pub cmd_market: u32,
    pub market_kind: u32,
    /// Delete a building: params [record, `delete_param`, stamp]; the UI always sends 50
    /// (half the cost comes back).
    pub cmd_delete: u32,
    pub delete_param: u32,
    /// The delete tool's check: `void __thiscall check_delete(map, player, x, y)`, run on the
    /// building under the cursor (`hover_building`). Like the placement check it writes
    /// `map + placement_blocked` (non-zero: refused, reason in the next word), and the building
    /// it would delete at `map + delete_target`. The bridge points `hover_building` at the
    /// building, runs the check, and puts it back: the game's own rules, no list of ours.
    pub fn_check_delete: u32,
    pub hover_building: u32,
    pub delete_target: u32,
    /// Sleep / wake every building of a kind: params [kind]. It flips the player's flag for
    /// that kind: `u8` at block + `sleep_flags` + kind, 1 = asleep; kinds below `sleep_kinds`.
    pub cmd_sleep: u32,
    /// Building costs by kind: 5 `i32` (wood, stone, iron, pitch, gold) at `building_costs +
    /// kind * 20`, read by `can_afford`. Kind names: text group `kind_text`, "This was a ...".
    pub building_costs: u32,
    pub building_kinds: u32,
    pub kind_text: u32,
    /// Market prices by good: `i32` buy price for 5, then sell price for 5, at `prices + good * 8`
    /// (0x4582A0, 0x458320). Buying is always 5 units; selling takes all below 5, else 5, 10,
    /// 20, 50 from 5, 50, 100, 200 in stock (0x458390). Good names: text group `goods_text`.
    pub prices: u32,
    pub goods_text: u32,
    pub popularity: PopularityFields,
    pub sleep_flags: u32,
    pub sleep_kinds: u32,
    /// Workers a building of each kind takes: `i32` at `kind_workers + kind * 4`, the figure a new
    /// record's `workers_need` gets (found by matching the need of every kind seen standing).
    /// 0 for a kind with no job (hovel, stockpile, granary, armoury, ...): the game shows no
    /// sleep button for those, so `sleep` refuses them.
    pub kind_workers: u32,
    /// The command handler table: `void handler(void)` per command id, `command_count` of them.
    pub command_handlers: u32,
    pub command_count: u32,
    /// 1 while a handler is packing its caller's parameters (its first call per command).
    pub command_mode: u32,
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
    /// Where the fields of one building record are.
    pub building: BuildingRecord,
    /// The unit records: record `i` (1..`unit_count`) at `units + i * unit_stride`.
    pub units: u32,
    pub unit_stride: u32,
    pub unit_count: u32,
    pub unit: UnitRecord,
    /// The state that takes a unit out of play (see `UnitRecord::state`).
    pub unit_remove: i16,
    /// Troop unit types (inclusive ranges), which a multiplayer no-rush start does not have:
    /// European 22 archer, 24 spearman ...; Arabian (the Sultan's 72, 76). A town at tick
    /// 20,000 had workers and families of types 1, 3-15, 31-36, 55, 57, 62-64 and no other
    /// troops than the start's.
    pub troop_units: &'static [(i16, i16)],
    /// No-rush: ticks left (`i32`, the game counts it down once a tick, 0x455C97) and the
    /// length it started at. A multiplayer start sets both from the lobby's choice
    /// (0x42E3D7: `[0x17682AC]` indexes 0, 12000, 24000, 48000, 72000, 144000 at 0x5EC990).
    /// While it is not 0 the AI skips its military routines (0x4C3122, not limited to
    /// multiplayer); the rest of its checks (build menus, attacks) are multiplayer only.
    pub norush_left: u32,
    pub norush_total: u32,
    /// `void show_panel(int id, int on)` (cdecl) and the "No Rush" bar's panel: a multiplayer
    /// game shows it while the countdown runs (0x437254); its draw routine (0x4A9700) hides it
    /// at 0. Offline nothing shows it, so `norush` does.
    pub fn_show_panel: u32,
    pub norush_panel: i32,
    /// `i32` per player (1..=8): the game's copy of each player's lord (`Setup::lord`), 0 for a
    /// human. The AI code skips players whose entry is 0, so zeroing it in a game leaves that
    /// player's town standing with nobody playing it (an idle multiplayer opponent).
    pub game_lords: u32,
    /// Families (women 63, children 64) come out of hovels from a per-player loop over the
    /// buildings (0x457B00, from the game update at 0x455B75). Offline it takes its own branch
    /// here (`cmp [net_mode], 0x63; jne`), a multiplayer game another; a recorded multiplayer
    /// game had none. `families off` puts a `jmp families_skip` (the loop's next player) at
    /// this site, after checking these bytes; `families on` puts them back.
    pub families_site: u32,
    pub families_orig: [u8; 9],
    pub families_skip: u32,
    /// The map's list of tiles where ambient effects (kind 0x15) may appear, rebuilt by
    /// `void __thiscall fn_effect_tiles(map)`. The tick's effect step (0x50B5F0) picks from it
    /// and draws on the game's random numbers for each effect it makes. Besides at load, the
    /// game rebuilds the list only when the minimap starts a redraw pass (`call` at
    /// `minimap_effect_tiles_call`, inside the minimap drawing at 0x4ACF50): a frame, whose tick
    /// depends on real time. The agent moves that rebuild onto ticks (determinism.md).
    pub fn_effect_tiles: u32,
    pub minimap_effect_tiles_call: u32,
    /// Build menu types that need menu state not mapped yet (walls, gates and the like);
    /// `build` refuses them.
    pub unsupported_build_types: &'static [(u32, u32)],
    /// The game's text table (`this` for `fn_text`).
    pub text: u32,
    /// The sound system: the game's object around the Miles Sound System (Mss32.dll), `this`
    /// for its methods (0x473630 starts it at launch, 0x473810 shuts it down at exit). It holds
    /// Miles handles (5 stream slots at +0xC, 32 sample handles at +0x190, the streamed sample's
    /// CRT file at +0x174 and buffers at +0x17C) and `+8`, 1 while sound works: every method
    /// returns at once when it is 0. A 50 ms multimedia timer (`timeSetEvent`, id in
    /// `sound_globals`) refills the streamed sample from another thread, and choosing the next
    /// music track draws from the game's random table, the one the match uses (`random_seed`;
    /// 0x47422A, 0x47428D), at moments set by how long the music has played in real time.
    pub sound: u32,
    pub sound_size: u32,
    /// `void __thiscall sound_shutdown(sound)`: stops the timer, closes every stream and sample,
    /// frees the buffers, closes the driver, `AIL_shutdown`, and sets `+8` to 0. Nothing starts it
    /// again until the game is launched anew.
    pub fn_sound_shutdown: u32,
    /// Other data only the sound code uses: (address, bytes): the timer id, the speech slots'
    /// turn, the wave format, the timer period and the timer's busy flags. (Not the music
    /// counters beside them, 0x8F4DC8-0x8F4E28: game code outside the sound object writes some
    /// of them and draws random numbers there; left out of a load, they carried one game's
    /// state into the next.) With `sound` these are the parts of
    /// the data section a saved game must not put back (`load`): the Miles handles and the timer
    /// id in them belong to the sound library's live state, not to the match.
    pub sound_globals: &'static [(u32, u32)],
    /// The timer resolution (ms, `i32`) the sound system asked for with `timeBeginPeriod` at
    /// launch (the larger of 10 and the system's minimum); its shutdown ends it.
    pub sound_period: u32,
    /// binkw32.dll (the 1.1 install's, at its own base 0x30000000): where a video opens its sound
    /// track, `call [slot]` (the function the sound system set; it returns 0 when there is no
    /// sound, and the video plays silent), and that slot.
    pub bink_sound_open: (u32, u32),
    /// `const char* __thiscall text(table, int group, int index)`: a string from the game's
    /// text file. Only reads.
    pub fn_text: u32,
    /// How many text groups there are (the table holds one offset per group).
    pub text_groups: u32,
    /// Text group of the placement messages: a refusal with reason `r` shows
    /// `text(placement_text, r)`, except `placement_reason_alt`, which shows `placement_text_alt`.
    pub placement_text: u32,
    pub placement_reason_alt: u32,
    pub placement_text_alt: (u32, u32),
    /// The map to start, a NUL-terminated name without `.map` (80 bytes), e.g.
    /// "Aw-Lub-1x1-By_Ahilles".
    pub map_name: u32,
    /// The skirmish settings block (`this` for `fn_prepare_settings`).
    pub settings: u32,
    pub setup: Setup,
    /// `void __thiscall prepare_settings(settings)`: the front end calls it before starting a
    /// single-player game.
    pub fn_prepare_settings: u32,
    /// `void start_game(int zero)` (cdecl): loads `map_name` + ".map" and starts it with the
    /// settings. Called by the front end (single player) and by the multiplayer start command.
    pub fn_start_game: u32,
    /// The screen manager (`this` for `fn_screen`); the screen shown is at +0x18.
    pub screens: u32,
    /// `void __thiscall set_screen(screens, int screen, int arg)`: switches to `screen` (the game
    /// loop then runs its enter function). The game's own "back to the main menu" calls it with
    /// `menu_screen`, 0 (0x426BE9); the menu's enter function (0x426C00) sets `game_mode` to 0.
    pub fn_screen: u32,
    /// `void open_skirmish(int ai_players)` (cdecl): what the menu runs to open the offline
    /// skirmish lobby (screen 20). It sets the lobby's offline mode (network mode 0x63), marks
    /// the local player and the lobby's flags; a game started from a fresh process without it
    /// gives the local player nothing. `ai_players` of them get random lords.
    pub fn_open_skirmish: u32,
    /// The main menu screen (41); a game in play shows screen 29.
    pub menu_screen: i32,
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
/// * `gold_shown` matched the book (3000, then 3003 after the first tax). It is the number the
///   panel shows, which runs after the real gold (good 15 in `goods_stock`): after a restart
///   the real gold reached 3000 while the shown one still said 2948, and a cathedral's 1000
///   came off the real gold at once but off the shown one only seconds later.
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
/// * `units`: loops over all units step 0x490 from 0x177FD86 (record 1's type) to 0x1A48736
///   (0x431058); a skirmish start had, per player, 10 peasants (type 1), types 55 and 57, and
///   troops: ours 5 archers (22) and 7 spearmen (24) as the game showed them, the Sultan's 8 of
///   type 72 and 4 of type 76. Tiles at +0x384/+0x386 matched each side's keep.
/// * `setup`: `prepare_settings` (0x48A000) copies the name at +8 to `map_name`, and for players
///   0..=8 the bytes at +0x58 and +0x61 and the ints at +0x84 and +0xA8. The game tests the copy
///   of +0x84 (`[player*4 + 0x1687CF4]`) against 0 throughout the AI code, and it held 7 for
///   player 2, our Sultan; text group 79 has the lords' names 9 entries apart from 239 (Rat),
///   giving Rat 1 ... Sultan 7 ... Abbot 16. The copy of +0x58 is compared between two players
///   (0x4A56D7); it held 1 and 2 for the two players of a 1v1. That copy is then rebuilt by
///   0x47AFD0 (called at the end of `prepare_settings`), which orders the players by the
///   bytes from +0x61 (skipping 255, counting 0 as 10): +0x58 is the listing order and +0x61
///   the team, 0 for none; a 1v1 held 0 and 0, and its free slots 255.
/// * The command queue (0x4800F0) writes the id into its current entry, then calls the handler
///   with `[queue + 0x2D730]` (0x16B4D10) = 1, in which mode handlers pack the parameters
///   (the build handler 0x482850 tests it first). 119 entries, then a null.
/// * `goods_pending`: block snapshots at each step of the starting count-up after `restart`
///   showed +0xDD8 = 700, 620, 52, 0 while gold went 2300, 2380, 2948, 3000, and +0xDA4 = 100,
///   92, 0 while wood went 50, 58, 150: the array at +0xD9C (wood is good 2) holds what is still
///   to come, and gold is good 15 (+0xE3C in `goods_stock` tracks it too).
/// * `text`: the status bar (0x435420) draws `text(0xCC27E0, 0xB, 0x25)`; the build menu, when
///   placement is refused, shows message group 0x4D with the reason the check left at
///   `placement_blocked + 4` as its index (0x43DF2B), or group 0x101 entry 2 for reason 1000.
///   The lookup indexes group offsets at +0x134C and strings at +0x175C: 0x104 groups.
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
        f("gold_shown", 0xD78),
    ],
    goods: &[
        Good { name: "wood", id: 2 },
        Good { name: "hops", id: 3 },
        Good { name: "stone", id: 4 },
        Good { name: "iron", id: 6 },
        Good { name: "pitch", id: 7 },
        Good { name: "wheat", id: 9 },
        Good { name: "bread", id: 10 },
        Good { name: "cheese", id: 11 },
        Good { name: "meat", id: 12 },
        Good { name: "apples", id: 13 },
        Good { name: "ale", id: 14 },
        Good { name: "gold", id: 15 },
        Good { name: "flour", id: 16 },
        Good { name: "bows", id: 17 },
        Good { name: "crossbows", id: 18 },
        Good { name: "spears", id: 19 },
        Good { name: "pikes", id: 20 },
        Good { name: "maces", id: 21 },
        Good { name: "swords", id: 22 },
        Good { name: "leather_armor", id: 23 },
        Good { name: "metal_armor", id: 24 },
    ],
    goods_stock: 0xE00,
    goods_pending: 0xD9C,
    good_gold: 15,
    speed: 0x00D1_9F08,
    year: 0x0176_8CB8,
    month: 0x0176_8CBC,
    tick: 0x00D8_1614,
    tick_call: 0x0045_4ADA,
    random_seed: 0x00EF_B0D4,
    fn_tick: 0x0045_5A80,
    local_player: 0x0176_8E54,
    game_mode: 0x00D1_9EA8,
    offline_modes: &[3],
    net_mode: 0x0168_7BF8,
    tax: 0x944,
    tax_committed: 0x950,
    fn_commit_tax: 0x0046_4C50,
    rations: 0x948,
    map_name: 0x0176_4F4C,
    settings: 0x008F_5240,
    setup: Setup {
        map: 0x8,
        map_len: 0x50,
        order: 0x58,
        team: 0x61,
        slot: 0x6A,
        slots: 8,
        slot_empty: 0xF6,
        you: 0x74,
        options: 0x78,
        lord: 0x84,
        size: 0x108,
        lords: 16,
        lord_text: (79, 230, 9),
    },
    fn_prepare_settings: 0x0048_A000,
    fn_start_game: 0x0042_D690,
    screens: 0x00D1_9E40,
    fn_screen: 0x0046_D270,
    menu_screen: 0x29,
    fn_open_skirmish: 0x0042_FAF0,
    command_queue: 0x0168_75E0,
    queue_index: 0x2_D72C,
    queue_records: 0x3_C584,
    queue_stride: 0x1C8,
    queue_player: 0x6A4,
    queue_delay: 0xE_18E8,
    queue_acting: 0xE_1870,
    frame: 0x00D1_9ED8,
    fn_queue_command: 0x0048_00F0,
    command_params: 0x016D_9FB8,
    cmd_build: 0x1C,
    cmd_market: 38,   // handler 0x483100 -> 0x4658C0(player, buy/sell, good)
    market_kind: 26,  // built from build type 77
    cmd_delete: 29,   // handler 0x482A10; checks record + 0xEC against the stamp
    delete_param: 50,
    fn_check_delete: 0x004F_9AC0, // called by the delete tool at 0x43F3B9
    hover_building: 0x009A_9C34,
    delete_target: 0x0055_4954,
    cmd_sleep: 43,    // handler 0x4837D0 -> 0x465BD0 flips 0xD62AC4 + player * stride + kind
    sleep_flags: 0x2AC4,
    sleep_kinds: 0x5B,
    kind_workers: 0x0058_EFD8,
    building_costs: 0x01BD_62AC,
    building_kinds: 101,
    kind_text: 78,
    prices: 0x00D8_1B0C,
    goods_text: 2,
    popularity: PopularityFields {
        people: 0x2AB0,
        food: 0x29D0,
        rations: 0x2ABC,
        food_kinds: 0x29D8,
        tax: 0x2AB8,
        crowding: 0x9B0,
        fear: 0x2A64,
        good_things: 0x2A60,
        bad_things: 0x2A5C,
        work_speed: 0x2A4C,
        religion: 0x2B70,
        church: 0x2BBC,
        cathedral: 0x2BC0,
        inns: 0x2A54,
    },
    command_handlers: 0x0066_3434,
    command_count: 119,
    command_mode: 0x016B_4D10,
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
    building: BuildingRecord {
        kind: 0xE6,
        owner: 0xEA,
        x: 0x102,
        y: 0x104,
        stamp: 0xEC,
        workers_need: 0x1AC,
        workers_have: 0x1AE,
    },
    units: 0x0177_F5A8,
    unit_stride: 0x490,
    unit_count: 2500,
    unit: UnitRecord { state: 0x34C, kind: 0x34E, owner: 0x340, stamp: 0x358, x: 0x384, y: 0x386 },
    unit_remove: 3,
    troop_units: &[(22, 30), (70, 79)],
    norush_left: 0x00D8_3AAC,
    norush_total: 0x00D8_3AB0,
    fn_show_panel: 0x004A_7F30,
    norush_panel: 0x1E,
    game_lords: 0x0168_7CF4,
    families_site: 0x0045_7B63,
    families_orig: [0x83, 0x3D, 0xF8, 0x7B, 0x68, 0x01, 0x63, 0x75, 0x29],
    families_skip: 0x0045_7E1D,
    fn_effect_tiles: 0x0050_B490,
    minimap_effect_tiles_call: 0x004A_D071,
    unsupported_build_types: &[(0x65, 0x65), (0x8C, 0x93)],
    text: 0x00CC_27E0,
    sound: 0x0151_00C8,
    sound_size: 0x328C,
    fn_sound_shutdown: 0x0047_3810,
    sound_globals: &[(0x0066_2500, 4), (0x0066_28A8, 12), (0x008F_4E08, 0x10), (0x008F_4E24, 4), (0x008F_4E30, 8)],
    sound_period: 0x008F_4E24,
    bink_sound_open: (0x3000_4D89, 0x3005_F05C),
    fn_text: 0x0046_BDC0,
    text_groups: 0x104,
    placement_text: 0x4D,
    placement_reason_alt: 0x3E8,
    placement_text_alt: (0x101, 2),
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
        assert_eq!(at("gold_shown"), Some(0xD6_476C));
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
