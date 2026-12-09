//! The few Win32 calls the console needs, declared by hand.
#![allow(non_snake_case, clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type HWND = isize;

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
pub struct ThumbProps {
    pub flags: u32,
    pub dest: RECT,
    pub source: RECT,
    pub opacity: u8,
    pub visible: i32,
    pub client_only: i32,
}

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(f: unsafe extern "system" fn(HWND, isize) -> i32, l: isize) -> i32;
    fn IsWindowVisible(h: HWND) -> i32;
    fn IsWindow(h: HWND) -> i32;
    fn IsIconic(h: HWND) -> i32;
    fn GetWindowTextLengthW(h: HWND) -> i32;
    fn GetWindowThreadProcessId(h: HWND, pid: *mut u32) -> u32;
    fn GetWindowRect(h: HWND, r: *mut RECT) -> i32;
    fn GetClientRect(h: HWND, r: *mut RECT) -> i32;
    fn SetWindowPos(h: HWND, after: HWND, x: i32, y: i32, w: i32, hh: i32, flags: u32) -> i32;
    fn GetWindowLongW(h: HWND, i: i32) -> i32;
    fn SetWindowLongW(h: HWND, i: i32, v: i32) -> i32;
    fn SetLayeredWindowAttributes(h: HWND, key: u32, alpha: u8, flags: u32) -> i32;
    fn SetForegroundWindow(h: HWND) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmRegisterThumbnail(dest: HWND, src: HWND, id: *mut isize) -> i32;
    fn DwmUnregisterThumbnail(id: isize) -> i32;
    fn DwmUpdateThumbnailProperties(id: isize, p: *const ThumbProps) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn FileTimeToLocalFileTime(utc: *const u64, local: *mut u64) -> i32;
    fn FileTimeToSystemTime(ft: *const u64, st: *mut [u16; 8]) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
    fn CloseHandle(h: *mut c_void) -> i32;
    fn QueryFullProcessImageNameW(h: *mut c_void, flags: u32, name: *mut u16, len: *mut u32) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
    fn K32GetProcessMemoryInfo(h: *mut c_void, counters: *mut [usize; 10], size: u32) -> i32;
}

/// This program's memory: (working set, peak working set, private bytes), in bytes.
pub fn memory() -> (usize, usize, usize) {
    // PROCESS_MEMORY_COUNTERS: cb and page faults (two u32: one usize), peak working set, working
    // set, four pool figures, pagefile usage (private bytes), peak pagefile usage.
    let mut c = [0usize; 10];
    let size = 8 + 8 * std::mem::size_of::<usize>();
    c[0] = size;
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, size as u32) };
    if ok == 0 {
        return (0, 0, 0);
    }
    (c[2], c[1], c[7])
}

fn exe_of(pid: u32) -> String {
    unsafe {
        let h = OpenProcess(0x1000, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 520];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..n as usize]);
        full.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase()
    }
}

/// (pid, window) of every visible game window.
pub fn game_windows() -> Vec<(u32, HWND)> {
    unsafe extern "system" fn each(h: HWND, l: isize) -> i32 {
        let out = &mut *(l as *mut Vec<(u32, HWND)>);
        if IsWindowVisible(h) != 0 && GetWindowTextLengthW(h) > 0 {
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            out.push((pid, h));
        }
        1
    }
    let mut all: Vec<(u32, HWND)> = Vec::new();
    unsafe { EnumWindows(each, &mut all as *mut _ as isize) };
    let mut out: Vec<(u32, HWND)> = Vec::new();
    for (pid, h) in all {
        if !out.iter().any(|&(p, _)| p == pid) && exe_of(pid) == "stronghold crusader.exe" {
            out.push((pid, h));
        }
    }
    out
}

pub fn window_rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) };
    r
}

/// The size of a window's inside (a game's picture), or None.
pub fn client_size(h: HWND) -> Option<(i32, i32)> {
    let mut r = RECT::default();
    (unsafe { GetClientRect(h, &mut r) } != 0 && r.right > 0 && r.bottom > 0).then_some((r.right, r.bottom))
}

pub fn alive(h: HWND) -> bool {
    unsafe { IsWindow(h) != 0 }
}

pub fn minimised(h: HWND) -> bool {
    unsafe { IsIconic(h) != 0 }
}

/// Make the console a layered window: Windows does not count one as covering what is behind it, so
/// a game right behind the console keeps drawing (this game draws only what nothing covers).
pub fn make_layered(h: HWND) {
    unsafe {
        let ex = GetWindowLongW(h, -20);
        if ex & 0x8_0000 == 0 {
            SetWindowLongW(h, -20, ex | 0x8_0000);
            SetLayeredWindowAttributes(h, 0, 255, 2);
        }
    }
}

/// Put `h` right below `after` in the stack at (x, y): no resize, no focus.
pub fn tuck(h: HWND, after: HWND, x: i32, y: i32) {
    unsafe { SetWindowPos(h, after, x, y, 0, 0, 0x0001 | 0x0010) };
}

/// In front of everything, with the focus.
pub fn to_front(h: HWND) {
    unsafe {
        SetWindowPos(h, 0, 0, 0, 0, 0, 0x0001 | 0x0002);
        SetForegroundWindow(h);
    }
}

/// A live picture of one window inside another (drawn by Windows itself, at the screen's rate).
pub struct Thumb(isize);

impl Thumb {
    pub fn new(dest: HWND, src: HWND) -> Option<Thumb> {
        let mut id = 0isize;
        (unsafe { DwmRegisterThumbnail(dest, src, &mut id) } == 0).then_some(Thumb(id))
    }

    /// Show it in `dest` (pixels of the console's client area), or hide it. `source`: the part of the
    /// game's picture to show (pixels of its inside: a zoomed camera), else all of it.
    pub fn place(&self, dest: Option<RECT>, source: Option<RECT>) {
        let p = ThumbProps {
            flags: 0x1 | 0x4 | 0x8 | 0x10 | if source.is_some() { 0x2 } else { 0 },
            dest: dest.unwrap_or_default(),
            source: source.unwrap_or_default(),
            opacity: 255,
            visible: dest.is_some() as i32,
            client_only: 1,
        };
        unsafe { DwmUpdateThumbnailProperties(self.0, &p) };
    }
}

impl Drop for Thumb {
    fn drop(&mut self) {
        unsafe { DwmUnregisterThumbnail(self.0) };
    }
}

/// A time as this PC's clock shows it: "Dec 9 02:41".
pub fn local_time(t: std::time::SystemTime) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let secs = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let utc: u64 = (secs + 11_644_473_600) * 10_000_000; // 100 ns steps since 1601
    let (mut local, mut st) = (0u64, [0u16; 8]);
    unsafe {
        if FileTimeToLocalFileTime(&utc, &mut local) == 0 || FileTimeToSystemTime(&local, &mut st) == 0 {
            return String::new();
        }
    }
    // year, month, weekday, day, hour, minute, ...
    format!("{} {} {:02}:{:02}", MONTHS[(st[1] as usize).clamp(1, 12) - 1], st[3], st[4], st[5])
}
