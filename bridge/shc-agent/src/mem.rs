//! Reading the game's memory from inside its process, plus value scanning.
//!
//! Every read goes through `ReadProcessMemory` on our own process. Unlike dereferencing a
//! pointer, it fails cleanly on a page that is missing or was freed a moment ago (the game
//! keeps allocating while we scan), so a bad address gives `None` instead of crashing the game.
//! The game writes these values from its own thread, so a value may be one frame old.
//!
//! Nothing here may abort the process: allocations that depend on the game's data are
//! fallible (`try_reserve`), and a scan that matches too much is refused.

use std::collections::HashMap;
use std::ffi::c_void;

use shc_core::version::{self, Fingerprint, Section};
use shc_core::win;

/// The game image base: SHC 1.1 has no relocations, so it is always here.
pub const IMAGE_BASE: u32 = 0x0040_0000;

/// The game's `.data` section (start, end): part of its image, so mapped and readable for as
/// long as the game runs (the save copies it whole the same way). Read from the image's headers
/// once, with the checked read.
fn data_bounds() -> Option<(u32, u32)> {
    static AT: std::sync::OnceLock<Option<(u32, u32)>> = std::sync::OnceLock::new();
    *AT.get_or_init(|| {
        let mut header = vec![0u8; 0x1000];
        if !read_checked(IMAGE_BASE, &mut header) {
            return None;
        }
        let (_, secs) = version::parse_header(IMAGE_BASE, &header)?;
        secs.into_iter().find(|s| s.name == ".data").map(|s| (s.start, s.start + s.size))
    })
}

/// Copy `buf.len()` bytes from `addr`; false if any of them cannot be read. Inside the game's
/// `.data` section the bytes are copied directly (the same bytes; a checked read is a system
/// call, about a microsecond each, and the agent makes millions of them a game); elsewhere (the
/// heap, any address that may not be mapped) through the checked read.
pub fn read_into(addr: u32, buf: &mut [u8]) -> bool {
    if buf.is_empty() {
        return true;
    }
    if let Some((lo, hi)) = data_bounds() {
        if inside(addr, buf.len(), lo, hi) {
            unsafe { std::ptr::copy_nonoverlapping(addr as usize as *const u8, buf.as_mut_ptr(), buf.len()) };
            return true;
        }
    }
    read_checked(addr, buf)
}

/// Whether all of [addr, addr + len) lies in [lo, hi) (counted in 64 bits: no wrap past 4 GB).
fn inside(addr: u32, len: usize, lo: u32, hi: u32) -> bool {
    addr >= lo && addr as u64 + len as u64 <= hi as u64
}

/// `read_into` through `ReadProcessMemory`: false, never a fault, where nothing is mapped.
fn read_checked(addr: u32, buf: &mut [u8]) -> bool {
    let mut got = 0usize;
    let ok = unsafe {
        win::ReadProcessMemory(
            win::GetCurrentProcess(),
            addr as usize as *const c_void,
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut got,
        )
    };
    ok != 0 && got == buf.len()
}

/// Write bytes; false (and nothing written) when the page is missing or read-only.
pub fn write(addr: u32, bytes: &[u8]) -> bool {
    let mut put = 0usize;
    let ok = unsafe {
        win::WriteProcessMemory(
            win::GetCurrentProcess(),
            addr as usize as *mut c_void,
            bytes.as_ptr().cast(),
            bytes.len(),
            &mut put,
        )
    };
    ok != 0 && put == bytes.len()
}

pub fn read(addr: u32, len: u32) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; len as usize];
    read_into(addr, &mut buf).then_some(buf)
}

/// The scalar types values can be read and scanned as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    I32,
    I16,
    U16,
    U8,
}

impl Ty {
    pub fn parse(s: &str) -> Option<Ty> {
        Some(match s {
            "i32" => Ty::I32,
            "i16" => Ty::I16,
            "u16" => Ty::U16,
            "u8" => Ty::U8,
            _ => return None,
        })
    }

    pub fn size(self) -> u32 {
        match self {
            Ty::I32 => 4,
            Ty::I16 | Ty::U16 => 2,
            Ty::U8 => 1,
        }
    }

    /// Decode a value of this type from the start of `b` (which holds at least `size` bytes).
    fn decode(self, b: &[u8]) -> i64 {
        match self {
            Ty::I32 => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as i64,
            Ty::I16 => i16::from_le_bytes([b[0], b[1]]) as i64,
            Ty::U16 => u16::from_le_bytes([b[0], b[1]]) as i64,
            Ty::U8 => b[0] as i64,
        }
    }

    pub fn read(self, addr: u32) -> Option<i64> {
        let mut b = [0u8; 4];
        let b = &mut b[..self.size() as usize];
        (addr % self.size() == 0 && read_into(addr, b)).then(|| self.decode(b))
    }
}

/// The game's header fingerprint and sections, read from its own mapped image.
pub fn image() -> Option<(Fingerprint, Vec<Section>)> {
    let header = read(IMAGE_BASE, 0x1000)?;
    version::parse_header(IMAGE_BASE, &header)
}

/// Where a scan looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    /// The game's static data (`.data`): fast, and addresses found here never move.
    Static,
    /// Every committed, readable, writable region in the process (heap included).
    All,
}

fn regions(area: Area) -> Vec<(u32, u32)> {
    match area {
        Area::Static => image()
            .map(|(_, secs)| {
                secs.into_iter()
                    .filter(|s| s.name == ".data")
                    .map(|s| (s.start, s.size))
                    .collect()
            })
            .unwrap_or_default(),
        Area::All => {
            let mut out = Vec::new();
            let mut at: usize = 0x10000;
            while at < 0x7FFF_0000 {
                let mut mbi = win::MEMORY_BASIC_INFORMATION::default();
                if unsafe { win::VirtualQuery(at as *const c_void, &mut mbi, std::mem::size_of_val(&mbi)) } == 0 {
                    break;
                }
                let writable = matches!(mbi.Protect & 0xFF, 0x04 | 0x08 | 0x40 | 0x80);
                if mbi.readable() && writable && mbi.BaseAddress + mbi.RegionSize <= u32::MAX as usize {
                    out.push((mbi.BaseAddress as u32, mbi.RegionSize as u32));
                }
                at = mbi.BaseAddress + mbi.RegionSize;
            }
            out
        }
    }
}

/// Scans refuse to keep more matches than this (they would cost the game too much memory);
/// search for a rarer value instead.
pub const MAX_HITS: usize = 2_000_000;

/// A set of candidate addresses being narrowed down, with the value each held last time.
pub struct Candidates {
    pub ty: Ty,
    pub hits: Vec<(u32, i32)>,
}

/// How `keep` filters candidates.
#[derive(Clone, Copy, Debug)]
pub enum Filter {
    Eq(i64),
    Changed,
    Same,
    Up,
    Down,
}

impl Filter {
    pub fn parse(s: &str) -> Option<Filter> {
        Some(match s {
            "changed" => Filter::Changed,
            "same" => Filter::Same,
            "up" => Filter::Up,
            "down" => Filter::Down,
            n => Filter::Eq(shc_core::protocol::parse_int(n)?),
        })
    }

    fn keeps(self, old: i64, new: i64) -> bool {
        match self {
            Filter::Eq(v) => new == v,
            Filter::Changed => new != old,
            Filter::Same => new == old,
            Filter::Up => new > old,
            Filter::Down => new < old,
        }
    }
}

impl Candidates {
    /// Every aligned address in `area` holding `value` as `ty`.
    pub fn scan(ty: Ty, value: i64, area: Area) -> Result<Candidates, String> {
        const CHUNK: u32 = 64 * 1024;
        let step = ty.size() as usize;
        let mut hits: Vec<(u32, i32)> = Vec::new();
        let mut buf = vec![0u8; CHUNK as usize];
        for (start, size) in regions(area) {
            let mut at = start;
            let end = start as u64 + size as u64;
            while (at as u64) < end {
                let n = CHUNK.min((end - at as u64) as u32);
                let chunk = &mut buf[..n as usize];
                if read_into(at, chunk) {
                    for (i, b) in chunk.chunks_exact(step).enumerate() {
                        if ty.decode(b) == value {
                            if hits.len() >= MAX_HITS {
                                return Err(format!(
                                    "more than {MAX_HITS} matches; search for a rarer value or a narrower area"
                                ));
                            }
                            if hits.len() == hits.capacity() {
                                hits.try_reserve(hits.len().max(1024))
                                    .map_err(|_| "out of memory while scanning")?;
                            }
                            hits.push((at + (i * step) as u32, value as i32));
                        }
                    }
                }
                at = match at.checked_add(n) {
                    Some(a) => a,
                    None => break,
                };
            }
        }
        Ok(Candidates { ty, hits })
    }

    /// Re-read every candidate; keep those passing `filter`. Returns how many remain.
    pub fn keep(&mut self, filter: Filter) -> usize {
        let ty = self.ty;
        self.hits.retain_mut(|(addr, last)| match ty.read(*addr) {
            Some(now) if filter.keeps(*last as i64, now) => {
                *last = now as i32;
                true
            }
            _ => false,
        });
        self.hits.len()
    }
}

pub type Store = HashMap<String, Candidates>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_addresses_read_as_none() {
        assert_eq!(read(0, 4), None);
        assert_eq!(Ty::I32.read(0x10), None);
        assert_eq!(read(0xFFFF_FFF0, 0x20), None); // runs off the end of the address space
    }

    #[test]
    fn misaligned_reads_are_refused() {
        let v = Box::new(7i32);
        let a = &*v as *const i32 as u32;
        assert_eq!(Ty::I32.read(a), Some(7));
        assert_eq!(Ty::I32.read(a + 1), None);
    }

    #[test]
    fn scan_and_keep_find_a_heap_value() {
        let cell = Box::new(std::sync::atomic::AtomicI32::new(0x5EC0_1D17));
        let addr = cell.as_ptr() as u32;
        let mut c = Candidates::scan(Ty::I32, 0x5EC0_1D17, Area::All).unwrap();
        assert!(c.hits.iter().any(|&(a, _)| a == addr));
        cell.store(0x5EC0_1D18, std::sync::atomic::Ordering::SeqCst);
        c.keep(Filter::Up);
        assert!(c.hits.iter().any(|&(a, _)| a == addr));
        c.keep(Filter::Eq(0x5EC0_1D18));
        assert!(c.hits.iter().any(|&(a, v)| a == addr && v == 0x5EC0_1D18));
    }

    #[test]
    fn scanning_a_common_value_is_refused_not_fatal() {
        let zeros = std::hint::black_box(vec![0u8; MAX_HITS + 1024]);
        assert!(Candidates::scan(Ty::U8, 0, Area::All).is_err());
        drop(zeros);
    }
}

#[cfg(test)]
mod direct_read_tests {
    use super::inside;

    #[test]
    fn only_a_range_wholly_inside_the_section_is_copied_directly() {
        let (lo, hi) = (0x0058_C000u32, 0x0058_C000u32 + 25_256_796);
        assert!(inside(lo, 4, lo, hi));
        assert!(inside(hi - 4, 4, lo, hi));
        assert!(inside(hi - 1, 1, lo, hi));
        // Straddling or past the end, before the start, or straddling the start: the checked read.
        assert!(!inside(hi - 3, 4, lo, hi));
        assert!(!inside(hi - 1, 2, lo, hi));
        assert!(!inside(hi, 1, lo, hi));
        assert!(!inside(lo - 1, 1, lo, hi));
        assert!(!inside(lo - 2, 4, lo, hi));
        // No wrap: an address near 4 GB with a length that would wrap a 32-bit sum.
        assert!(!inside(u32::MAX - 1, 4, lo, u32::MAX));
        assert!(!inside(u32::MAX, 1, 0, u32::MAX));
        assert!(!inside(lo, usize::MAX, lo, hi));
    }
}
