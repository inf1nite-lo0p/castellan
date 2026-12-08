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

/// The named pipe the agent serves on.
pub const PIPE_NAME: &str = r"\\.\pipe\shc-bridge";
