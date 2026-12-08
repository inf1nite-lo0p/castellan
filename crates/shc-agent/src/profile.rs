//! A sampling profiler for the game's main thread: where does a frame's time go?
//!
//! Every millisecond the game thread is stopped for an instant and its instruction pointer and
//! the top of its stack are read. A sample is counted by the module the thread was in, and by the
//! first return address into the game's own code on its stack (which of the game's calls it was
//! inside, whatever library that call went on into).

use std::collections::HashMap;
use std::ffi::c_void;
use std::time::{Duration, Instant};

use shc_core::win;

#[link(name = "kernel32")]
extern "system" {
    fn OpenThread(access: u32, inherit: win::BOOL, tid: u32) -> win::HANDLE;
    fn SuspendThread(h: win::HANDLE) -> u32;
    fn ResumeThread(h: win::HANDLE) -> u32;
    fn GetThreadContext(h: win::HANDLE, ctx: *mut Context) -> win::BOOL;
    fn GetModuleFileNameW(module: win::HMODULE, name: *mut u16, len: u32) -> u32;
}

/// The x86 CONTEXT (716 bytes); only the control registers are read.
#[repr(C, align(4))]
struct Context {
    flags: u32,
    skip: [u8; 0xB0],
    ebp: u32,
    eip: u32,
    seg_cs: u32,
    eflags: u32,
    esp: u32,
    seg_ss: u32,
    extended: [u8; 512],
}

const CONTEXT_CONTROL: u32 = 0x1_0001;
const STACK: usize = 512;
const TEXT: std::ops::Range<u32> = 0x40_1000..0x58_9000;

fn module_of(addr: u32) -> String {
    unsafe {
        let mut info: win::MEMORY_BASIC_INFORMATION = std::mem::zeroed();
        if win::VirtualQuery(addr as usize as *const c_void, &mut info, std::mem::size_of::<win::MEMORY_BASIC_INFORMATION>()) == 0 {
            return "?".into();
        }
        let base = info.AllocationBase as usize;
        let mut name = [0u16; 260];
        let n = GetModuleFileNameW(base as win::HMODULE, name.as_mut_ptr(), 260) as usize;
        if n == 0 {
            return format!("memory at {base:#x}");
        }
        let full = String::from_utf16_lossy(&name[..n]);
        let file = full.rsplit(['\\', '/']).next().unwrap_or(&full).to_string();
        format!("{file}+{:#x}", (addr as usize - base) & !0xFF)
    }
}

/// Sample the game thread for `ms` milliseconds; JSON {"samples", "where": [[n, place]...],
/// "calls": [[n, game address]...]}.
pub fn run(ms: u64) -> Result<String, String> {
    let me = unsafe { win::GetCurrentProcessId() };
    let hwnd = win::windows_titled(shc_core::WINDOW_TITLE)
        .into_iter()
        .find(|&(_, pid)| pid == me)
        .map(|(h, _)| h)
        .ok_or("this process has no game window")?;
    let tid = unsafe { win::GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) };
    let thread = unsafe { OpenThread(0x0002 | 0x0008 | 0x0040, 0, tid) };
    if thread.is_null() {
        return Err(format!("cannot open the game thread: {}", unsafe { win::GetLastError() }));
    }
    let mut eips: HashMap<u32, u32> = HashMap::new();
    let mut calls: HashMap<u32, u32> = HashMap::new();
    let mut frames: HashMap<u32, u32> = HashMap::new();
    let mut ctx: Context = unsafe { std::mem::zeroed() };
    let mut stack = [0u32; STACK];
    let mut samples = 0u32;
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        let mut got = 0usize;
        let mut ok = false;
        // Nothing here may allocate or take a lock while the game thread is stopped: it may be
        // holding the heap's.
        unsafe {
            if SuspendThread(thread) != u32::MAX {
                ctx.flags = CONTEXT_CONTROL;
                if GetThreadContext(thread, &mut ctx) != 0 {
                    ok = true;
                    let mut read = 0usize;
                    if win::ReadProcessMemory(
                        win::GetCurrentProcess(),
                        ctx.esp as usize as *const c_void,
                        stack.as_mut_ptr() as *mut c_void,
                        STACK * 4,
                        &mut read,
                    ) != 0
                    {
                        got = read / 4;
                    }
                }
                ResumeThread(thread);
            }
        }
        if ok {
            samples += 1;
            *eips.entry(ctx.eip & !0xFF).or_insert(0) += 1;
            let caller = if TEXT.contains(&ctx.eip) {
                ctx.eip
            } else {
                stack[..got].iter().copied().find(|a| TEXT.contains(a)).unwrap_or(0)
            };
            *calls.entry(caller).or_insert(0) += 1;
            // Every value on the stack that points into the game's code, once a sample: a return
            // address that is in nearly all samples is the main loop, one in 80% is where 80% of
            // the time goes.
            let mut seen: Vec<u32> = stack[..got].iter().copied().filter(|a| TEXT.contains(a)).collect();
            seen.sort_unstable();
            seen.dedup();
            for a in seen {
                *frames.entry(a).or_insert(0) += 1;
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    unsafe { win::CloseHandle(thread) };
    let top = |m: HashMap<u32, u32>, name: &dyn Fn(u32) -> String| {
        let mut v: Vec<(u32, u32)> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        shc_core::json::array(v.iter().take(30).map(|&(a, n)| format!("[{n},{}]", shc_core::json::string(&name(a)))))
    };
    Ok(shc_core::json::Obj::new()
        .bool("ok", true)
        .int("samples", samples as i64)
        .raw("where", &top(eips, &|a| module_of(a)))
        .raw("calls", &top(calls, &|a| format!("{a:#x}")))
        .raw("frames", &{
            let mut v: Vec<(u32, u32)> = frames.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1));
            shc_core::json::array(v.iter().take(80).map(|&(a, n)| format!("[{n},\"{a:#x}\"]")))
        })
        .finish())
}
