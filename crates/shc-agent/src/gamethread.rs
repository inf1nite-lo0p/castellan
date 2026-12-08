//! Running code on the game's main thread.
//!
//! The game reads and writes its state from its main thread, which is also the thread that
//! owns its window. To change anything safely we run there too: the agent subclasses the
//! window's procedure, posts the window a private message, and runs the queued job when the
//! game's message loop delivers it. No game code is patched.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicIsize, AtomicU32, AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

use shc_core::win;

const TIMEOUT: Duration = Duration::from_secs(3);

static HWND: AtomicUsize = AtomicUsize::new(0);
static PREV: AtomicIsize = AtomicIsize::new(0);
static MSG: AtomicU32 = AtomicU32::new(0);

type Job = Box<dyn FnOnce() + Send>;
static JOB: Mutex<Option<Job>> = Mutex::new(None);

unsafe extern "system" fn wndproc(hwnd: win::HWND, msg: u32, w: usize, l: isize) -> isize {
    if msg != 0 && msg == MSG.load(Ordering::Acquire) {
        let job = JOB.lock().ok().and_then(|mut j| j.take());
        if let Some(job) = job {
            job();
        }
        return 0;
    }
    win::CallWindowProcW(PREV.load(Ordering::Acquire), hwnd, msg, w, l)
}

fn game_window() -> Result<win::HWND, String> {
    let title = win::wide("Crusader");
    let hwnd = unsafe { win::FindWindowW(null_mut(), title.as_ptr()) };
    if hwnd.is_null() {
        return Err("the game window is not there".into());
    }
    let mut pid = 0;
    unsafe { win::GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid != unsafe { win::GetCurrentProcessId() } {
        return Err("the window titled Crusader belongs to another process".into());
    }
    Ok(hwnd)
}

fn install() -> Result<win::HWND, String> {
    let current = HWND.load(Ordering::Acquire);
    if current != 0 {
        return Ok(current as win::HWND);
    }
    let hwnd = game_window()?;
    let name = win::wide("shc-bridge.run");
    let msg = unsafe { win::RegisterWindowMessageW(name.as_ptr()) };
    if msg == 0 {
        return Err("RegisterWindowMessageW failed".into());
    }
    MSG.store(msg, Ordering::Release);
    // The game thread may dispatch a message the instant the procedure is swapped, so PREV
    // must already hold the current procedure before the swap.
    let prev = unsafe { win::GetWindowLongW(hwnd, win::GWL_WNDPROC) };
    PREV.store(prev, Ordering::Release);
    let swapped = unsafe { win::SetWindowLongW(hwnd, win::GWL_WNDPROC, wndproc as win::WNDPROC as usize as isize) };
    if swapped == 0 {
        return Err(format!("SetWindowLongW failed: {}", unsafe { win::GetLastError() }));
    }
    PREV.store(swapped, Ordering::Release);
    HWND.store(hwnd as usize, Ordering::Release);
    crate::log::line("subclassed the game window: commands run on the game thread");
    Ok(hwnd)
}

/// Run `f` on the game's main thread and return its result.
pub fn run<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let hwnd = install()?;
    let (tx, rx) = mpsc::channel();
    let job: Job = Box::new(move || {
        let _ = tx.send(catch_unwind(AssertUnwindSafe(f)));
    });
    *JOB.lock().map_err(|_| "job queue poisoned")? = Some(job);
    if unsafe { win::PostMessageW(hwnd, MSG.load(Ordering::Acquire), 0, 0) } == 0 {
        return Err("could not post to the game window".into());
    }
    match rx.recv_timeout(TIMEOUT) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(_)) => Err("the command panicked on the game thread".into()),
        Err(_) => {
            // Drop the job so it cannot run later, after the caller has given up on it.
            if let Ok(mut j) = JOB.lock() {
                j.take();
            }
            Err("the game did not run the command within 3 s (is it frozen or minimised?)".into())
        }
    }
}

/// Put the original window procedure back. Fails (and the agent must stay loaded) if
/// something else subclassed the window after us, since removing our procedure from the
/// middle of a chain would break it.
pub fn uninstall() -> Result<(), String> {
    let hwnd = HWND.load(Ordering::Acquire);
    if hwnd == 0 {
        return Ok(());
    }
    let hwnd = hwnd as win::HWND;
    let current = unsafe { win::GetWindowLongW(hwnd, win::GWL_WNDPROC) };
    if current != wndproc as win::WNDPROC as usize as isize {
        return Err("another hook replaced the window procedure after us; staying loaded".into());
    }
    unsafe { win::SetWindowLongW(hwnd, win::GWL_WNDPROC, PREV.load(Ordering::Acquire)) };
    HWND.store(0, Ordering::Release);
    // A message being dispatched right now may still be inside wndproc: let it leave.
    std::thread::sleep(Duration::from_millis(250));
    crate::log::line("restored the game window procedure");
    Ok(())
}
