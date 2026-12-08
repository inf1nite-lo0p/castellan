//! The Win32 calls shc-bridge uses, declared by hand so the project has no dependencies.
#![allow(non_snake_case, clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type HANDLE = *mut c_void;
pub type HWND = *mut c_void;
pub type HMODULE = *mut c_void;
pub type BOOL = i32;

pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;
pub const INFINITE: u32 = 0xFFFF_FFFF;

pub const PROCESS_CREATE_THREAD: u32 = 0x0002;
pub const PROCESS_VM_OPERATION: u32 = 0x0008;
pub const PROCESS_VM_READ: u32 = 0x0010;
pub const PROCESS_VM_WRITE: u32 = 0x0020;
pub const PROCESS_QUERY_INFORMATION: u32 = 0x0400;

pub const MEM_COMMIT: u32 = 0x1000;
pub const MEM_RESERVE: u32 = 0x2000;
pub const MEM_RELEASE: u32 = 0x8000;
pub const PAGE_READWRITE: u32 = 0x04;
pub const PAGE_EXECUTE_READWRITE: u32 = 0x40;
pub const PAGE_GUARD: u32 = 0x100;
pub const PAGE_NOACCESS: u32 = 0x01;

pub const PIPE_ACCESS_DUPLEX: u32 = 0x3;
pub const PIPE_TYPE_BYTE: u32 = 0x0;
pub const PIPE_READMODE_BYTE: u32 = 0x0;
pub const PIPE_WAIT: u32 = 0x0;
pub const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x8;
pub const PIPE_UNLIMITED_INSTANCES: u32 = 255;
pub const ERROR_PIPE_CONNECTED: u32 = 535;

pub const DLL_PROCESS_ATTACH: u32 = 1;

#[repr(C)]
#[derive(Default)]
pub struct MEMORY_BASIC_INFORMATION {
    pub BaseAddress: usize,
    pub AllocationBase: usize,
    pub AllocationProtect: u32,
    #[cfg(target_pointer_width = "64")]
    pub PartitionId: u16,
    pub RegionSize: usize,
    pub State: u32,
    pub Protect: u32,
    pub Type: u32,
}

impl MEMORY_BASIC_INFORMATION {
    /// Committed, readable and not a guard page.
    pub fn readable(&self) -> bool {
        const READ: [u32; 6] = [0x02, 0x04, 0x08, 0x20, 0x40, 0x80];
        self.State == MEM_COMMIT && READ.contains(&(self.Protect & 0xFF)) && self.Protect & PAGE_GUARD == 0
    }
}

pub type ThreadProc = unsafe extern "system" fn(*mut c_void) -> u32;

#[link(name = "kernel32")]
extern "system" {
    pub fn CloseHandle(h: HANDLE) -> BOOL;
    pub fn GetLastError() -> u32;
    pub fn GetCurrentProcessId() -> u32;
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn ReadProcessMemory(p: HANDLE, addr: *const c_void, buf: *mut c_void, n: usize, read: *mut usize) -> BOOL;
    pub fn GetModuleHandleW(name: *const u16) -> HMODULE;
    pub fn GetProcAddress(module: HMODULE, name: *const u8) -> *mut c_void;
    pub fn DisableThreadLibraryCalls(module: HMODULE) -> BOOL;
    pub fn FreeLibraryAndExitThread(module: HMODULE, code: u32) -> !;
    pub fn VirtualQuery(addr: *const c_void, info: *mut MEMORY_BASIC_INFORMATION, len: usize) -> usize;
    pub fn VirtualProtect(addr: *mut c_void, size: usize, protect: u32, old: *mut u32) -> BOOL;
    pub fn FlushInstructionCache(p: HANDLE, addr: *const c_void, size: usize) -> BOOL;

    pub fn OpenProcess(access: u32, inherit: BOOL, pid: u32) -> HANDLE;
    pub fn VirtualAllocEx(p: HANDLE, addr: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut c_void;
    pub fn VirtualFreeEx(p: HANDLE, addr: *mut c_void, size: usize, kind: u32) -> BOOL;
    pub fn WriteProcessMemory(p: HANDLE, addr: *mut c_void, buf: *const c_void, n: usize, written: *mut usize) -> BOOL;
    pub fn CreateRemoteThread(
        p: HANDLE,
        attrs: *mut c_void,
        stack: usize,
        start: ThreadProc,
        param: *mut c_void,
        flags: u32,
        tid: *mut u32,
    ) -> HANDLE;
    pub fn WaitForSingleObject(h: HANDLE, ms: u32) -> u32;
    pub fn GetExitCodeThread(h: HANDLE, code: *mut u32) -> BOOL;

    pub fn CreateNamedPipeW(
        name: *const u16,
        open_mode: u32,
        pipe_mode: u32,
        max_instances: u32,
        out_size: u32,
        in_size: u32,
        timeout_ms: u32,
        attrs: *mut c_void,
    ) -> HANDLE;
    pub fn ConnectNamedPipe(pipe: HANDLE, overlapped: *mut c_void) -> BOOL;
    pub fn DisconnectNamedPipe(pipe: HANDLE) -> BOOL;
}

pub type WNDPROC = unsafe extern "system" fn(HWND, u32, usize, isize) -> isize;
pub const GWL_WNDPROC: i32 = -4;

#[link(name = "user32")]
extern "system" {
    pub fn SetWindowLongW(hwnd: HWND, index: i32, value: isize) -> isize;
    pub fn GetWindowLongW(hwnd: HWND, index: i32) -> isize;
    pub fn CallWindowProcW(prev: isize, hwnd: HWND, msg: u32, w: usize, l: isize) -> isize;
    pub fn PostMessageW(hwnd: HWND, msg: u32, w: usize, l: isize) -> BOOL;
    pub fn RegisterWindowMessageW(name: *const u16) -> u32;
    pub fn FindWindowW(class: *const u16, title: *const u16) -> HWND;
    pub fn FindWindowExW(parent: HWND, after: HWND, class: *const u16, title: *const u16) -> HWND;
    pub fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
}

/// Every top-level window titled `title`, with its process id.
pub fn windows_titled(title: &str) -> Vec<(HWND, u32)> {
    let title = wide(title);
    let mut out = Vec::new();
    let mut after: HWND = std::ptr::null_mut();
    loop {
        after = unsafe { FindWindowExW(std::ptr::null_mut(), after, std::ptr::null(), title.as_ptr()) };
        if after.is_null() || out.len() >= 256 {
            return out;
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(after, &mut pid) };
        if pid != 0 {
            out.push((after, pid));
        }
    }
}

/// A NUL-terminated UTF-16 copy of `s`, for the W functions.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Closes a handle when dropped.
pub struct Owned(pub HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe { CloseHandle(self.0) };
        }
    }
}
