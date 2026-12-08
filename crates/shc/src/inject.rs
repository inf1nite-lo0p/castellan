//! Loading the agent into the game: the classic LoadLibraryW remote thread.
//!
//! The DLL is first copied to %TEMP% under a unique name, so a loaded agent never locks the
//! build output and `cargo build` keeps working while the game runs.

use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::time::Duration;

use shc_core::win::{self, Owned};

const WINDOW_TITLE: &str = "Crusader";

pub fn run(args: &[String]) -> Result<String, String> {
    let dll = match args {
        [] => default_dll()?,
        [flag, path] if flag == "--dll" => PathBuf::from(path),
        _ => return Err("usage: shc inject [--dll PATH]".into()),
    };
    if !dll.is_file() {
        return Err(format!("agent DLL not found: {}", dll.display()));
    }
    if crate::connect(Duration::ZERO).is_ok() {
        return Err("an agent is already serving; run `shc unload` first".into());
    }
    let pid = game_pid()?;
    let copy = std::env::temp_dir().join(format!("shc-agent-{pid}-{}.dll", std::process::id()));
    std::fs::copy(&dll, &copy).map_err(|e| format!("copying the agent to {}: {e}", copy.display()))?;
    load_library(pid, &copy)?;
    // The agent opens its pipe from a new thread: wait for it to answer.
    let pipe =
        crate::connect(Duration::from_secs(5)).map_err(|e| format!("loaded, but the agent does not answer: {e}"))?;
    let mut out = pipe.try_clone().map_err(|e| e.to_string())?;
    writeln!(out, "info").map_err(|e| e.to_string())?;
    let mut reply = String::new();
    BufReader::new(pipe).read_line(&mut reply).map_err(|e| e.to_string())?;
    Ok(reply.trim_end().to_string())
}

/// `shc-agent.dll` next to this executable (both come out of the same `cargo build`).
fn default_dll() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(exe.with_file_name("shc_agent.dll"))
}

fn game_pid() -> Result<u32, String> {
    let title = win::wide(WINDOW_TITLE);
    let hwnd = unsafe { win::FindWindowW(null_mut(), title.as_ptr()) };
    if hwnd.is_null() {
        return Err(format!("no game window titled {WINDOW_TITLE:?}"));
    }
    let mut pid = 0;
    unsafe { win::GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        return Err("could not get the game's process id".into());
    }
    Ok(pid)
}

fn load_library(pid: u32, dll: &std::path::Path) -> Result<(), String> {
    let access = win::PROCESS_CREATE_THREAD
        | win::PROCESS_VM_OPERATION
        | win::PROCESS_VM_READ
        | win::PROCESS_VM_WRITE
        | win::PROCESS_QUERY_INFORMATION;
    let process = Owned(unsafe { win::OpenProcess(access, 0, pid) });
    if process.0.is_null() {
        return Err(format!("OpenProcess({pid}) failed: {}", unsafe { win::GetLastError() }));
    }
    let path = win::wide(&dll.display().to_string());
    let bytes = path.len() * 2;
    let remote = unsafe {
        win::VirtualAllocEx(
            process.0,
            null_mut(),
            bytes,
            win::MEM_COMMIT | win::MEM_RESERVE,
            win::PAGE_READWRITE,
        )
    };
    if remote.is_null() {
        return Err("VirtualAllocEx failed".into());
    }
    let result = (|| {
        let ok =
            unsafe { win::WriteProcessMemory(process.0, remote, path.as_ptr() as *const c_void, bytes, null_mut()) };
        if ok == 0 {
            return Err("WriteProcessMemory failed".to_string());
        }
        // kernel32 is mapped at the same address in every 32-bit process of a session, so our
        // own LoadLibraryW address is valid in the game too (this binary is 32-bit for that).
        let k32 = win::wide("kernel32.dll");
        let load = unsafe { win::GetProcAddress(win::GetModuleHandleW(k32.as_ptr()), c"LoadLibraryW".as_ptr().cast()) };
        if load.is_null() {
            return Err("LoadLibraryW not found".into());
        }
        let start: win::ThreadProc = unsafe { std::mem::transmute(load) };
        let thread = Owned(unsafe { win::CreateRemoteThread(process.0, null_mut(), 0, start, remote, 0, null_mut()) });
        if thread.0.is_null() {
            return Err(format!("CreateRemoteThread failed: {}", unsafe { win::GetLastError() }));
        }
        unsafe { win::WaitForSingleObject(thread.0, 10_000) };
        let mut module = 0u32;
        unsafe { win::GetExitCodeThread(thread.0, &mut module) };
        if module == 0 {
            return Err(
                "LoadLibraryW returned NULL in the game (see the agent log, or a missing DLL dependency)".into(),
            );
        }
        Ok(())
    })();
    unsafe { win::VirtualFreeEx(process.0, remote, 0, win::MEM_RELEASE) };
    result
}
