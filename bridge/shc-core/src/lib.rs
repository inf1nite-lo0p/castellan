//! Shared pieces of shc-bridge.
//!
//! * [`addresses`]: where the game keeps things, per build, each entry confirmed in game.
//! * [`version`]: recognise the exact game build we are attached to (addresses are per build).
//! * [`protocol`]: the wire format between the agent (inside the game) and clients.
//! * [`json`]: a tiny JSON writer, so the core needs no dependencies.
//! * [`win`]: the handful of Win32 calls the bridge uses.

pub mod addresses;
pub mod json;
pub mod protocol;
pub mod version;
#[cfg(windows)]
pub mod win;

/// The named pipe the agent in game process `pid` serves on: one per game, so several games can
/// run side by side.
pub fn pipe_name(pid: u32) -> String {
    format!(r"\\.\pipe\shc-bridge-{pid}")
}

/// The game window's title.
pub const WINDOW_TITLE: &str = "Crusader";
