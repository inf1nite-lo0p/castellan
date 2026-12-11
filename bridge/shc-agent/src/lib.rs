//! shc-agent: runs inside Stronghold Crusader and serves the bridge API on a named pipe.
//!
//! Loading: `shc inject` (from the `shc` crate) loads this DLL into the running game.
//! `DllMain` does nothing but start the server thread: work under the loader lock is unsafe.
//!
//! Commands that change the game run on the game's own thread (see [`gamethread`]) and only
//! in game modes confirmed to be offline: the agent refuses to act in a multiplayer game.

mod actions;
mod army;
mod wealth;
mod hands;
mod building;
mod gamethread;
mod ledger;
mod log;
mod mem;
mod profile;
mod schedule;
mod server;
mod watch;
mod works;
mod prints;
mod land;
mod nature;
mod econ;
mod events;
mod people;
mod policy;
mod why;
mod det;
mod detrng;
mod steady;
mod stages;

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use shc_core::win;

/// This DLL's module handle, kept so `unload` can free it.
static MODULE: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn module() -> win::HMODULE {
    MODULE.load(Ordering::Relaxed) as win::HMODULE
}

/// The DLL entry point.
///
/// # Safety
/// Called only by the Windows loader, with the loader lock held.
#[no_mangle]
pub unsafe extern "system" fn DllMain(module: win::HMODULE, reason: u32, _reserved: *mut c_void) -> win::BOOL {
    if reason == win::DLL_PROCESS_ATTACH {
        MODULE.store(module as usize, Ordering::Relaxed);
        win::DisableThreadLibraryCalls(module);
        // The new thread starts only after the loader lock is released.
        std::thread::spawn(server::run);
    }
    1
}
