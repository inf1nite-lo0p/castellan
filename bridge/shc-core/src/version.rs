//! Game build fingerprints.
//!
//! Stronghold Crusader 1.1 is linked at 0x400000 without relocations, so it always loads there
//! and a static address found once is valid on every run of the same build. Builds differ, so
//! everything address-specific is keyed by [`Build`].

/// A recognised game build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Build {
    /// Stronghold Crusader 1.1 (2003 retail patch), `Stronghold Crusader.exe`, 2,727,936 bytes,
    /// SHA-256 9a675be85b7c012f21188b19fdf73359aa36729a79b91b42e819485d0cda9988.
    Crusader11,
}

impl Build {
    pub const fn name(self) -> &'static str {
        match self {
            Build::Crusader11 => "Stronghold Crusader 1.1",
        }
    }
}

/// The values from the PE header that identify a build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    pub timestamp: u32,
    pub image_size: u32,
    pub entry_point: u32,
}

const KNOWN: &[(Fingerprint, Build)] = &[(
    Fingerprint {
        timestamp: 0x3EE5_B11B,
        image_size: 0x019A_5000,
        entry_point: 0x0017_DFDD,
    },
    Build::Crusader11,
)];

impl Fingerprint {
    pub fn build(&self) -> Option<Build> {
        KNOWN.iter().find(|(f, _)| f == self).map(|&(_, b)| b)
    }
}

/// A PE section as it lies in memory (addresses are absolute).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub start: u32,
    pub size: u32,
}

/// Parse the fingerprint and sections from the first page of a mapped PE image.
/// `base` is where the image is loaded; `header` must hold the whole PE header.
pub fn parse_header(base: u32, header: &[u8]) -> Option<(Fingerprint, Vec<Section>)> {
    let u16_at = |o: usize| header.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |o: usize| {
        header
            .get(o..o + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if header.get(0..2)? != b"MZ" {
        return None;
    }
    let pe = u32_at(0x3C)? as usize;
    if header.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let sections = u16_at(pe + 6)? as usize;
    let timestamp = u32_at(pe + 8)?;
    let opt = pe + 24;
    let entry_point = u32_at(opt + 16)?;
    let image_size = u32_at(opt + 56)?;
    let table = opt + u16_at(pe + 20)? as usize;
    let mut out = Vec::with_capacity(sections);
    for i in 0..sections {
        let o = table + 40 * i;
        let raw = header.get(o..o + 8)?;
        let name = String::from_utf8_lossy(raw).trim_end_matches('\0').to_string();
        let size = u32_at(o + 8)?;
        let rva = u32_at(o + 12)?;
        out.push(Section {
            name,
            start: base + rva,
            size,
        });
    }
    Some((
        Fingerprint {
            timestamp,
            image_size,
            entry_point,
        },
        out,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crusader_11_is_known() {
        let f = Fingerprint {
            timestamp: 0x3EE5_B11B,
            image_size: 0x019A_5000,
            entry_point: 0x0017_DFDD,
        };
        assert_eq!(f.build(), Some(Build::Crusader11));
        assert_eq!(Fingerprint { timestamp: 1, ..f }.build(), None);
    }

    #[test]
    fn rejects_non_pe() {
        assert!(parse_header(0x400000, b"not a pe").is_none());
    }
}
