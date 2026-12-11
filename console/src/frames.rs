//! A training run's frames.jsonl.gz: one gzip member per game (the trainer's extra record: the
//! trace with the game's reply to every step, why each refused step was refused, the town at
//! checkpoints). The file is large, so it is read once into a small index (each game's member:
//! where it starts and how long it is), kept beside the console's log index and brought up to date
//! with what was appended since; one game's member is read when it is opened.

#[cfg(test)]
use crate::local::RunFile;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

use flate2::bufread::GzDecoder;
use serde_json::Value;

/// A BufRead that counts what is consumed from it (where a gzip member ends).
struct Count<R> {
    inner: R,
    n: u64,
}

impl<R: Read> Read for Count<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let k = self.inner.read(buf)?;
        self.n += k as u64;
        Ok(k)
    }
}

impl<R: BufRead> BufRead for Count<R> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        self.inner.fill_buf()
    }
    fn consume(&mut self, amt: usize) {
        self.n += amt as u64;
        self.inner.consume(amt)
    }
}

/// The id of a frames line from its start (`{"id":N,`).
fn id_of(head: &[u8]) -> Option<i64> {
    let t = std::str::from_utf8(head).ok()?;
    let at = t.find("\"id\":")? + 5;
    let rest = t[at..].trim_start();
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '-')).unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// (game id, offset, length) of every whole member from `from` on. A member still being written
/// (the end of a live run's file) is left for next time.
pub fn scan(path: &Path, from: u64) -> std::io::Result<Vec<(i64, u64, u64)>> {
    let mut f = File::open(path)?;
    let size = f.metadata()?.len();
    f.seek(SeekFrom::Start(from))?;
    let mut r = Count { inner: BufReader::with_capacity(1 << 20, f), n: from };
    let mut out = Vec::new();
    while r.n < size {
        let start = r.n;
        let mut dec = GzDecoder::new(r);
        let mut head = [0u8; 40];
        let mut got = 0;
        let mut ok = true;
        while got < head.len() {
            match dec.read(&mut head[got..]) {
                Ok(0) => break,
                Ok(k) => got += k,
                Err(_) => {
                    ok = false;
                    break;
                }
            }
        }
        if ok && std::io::copy(&mut dec, &mut std::io::sink()).is_err() {
            ok = false;
        }
        r = dec.into_inner();
        if !ok || r.n <= start {
            break;
        }
        if let Some(id) = id_of(&head[..got]) {
            out.push((id, start, r.n - start));
        }
    }
    Ok(out)
}

/// The index of a run's frames, cached in `cache` ("size\n" then "id\toff\tlen" lines): brought up
/// to date and returned.
pub fn index(path: &Path, cache: &Path) -> std::io::Result<Vec<(i64, u64, u64)>> {
    let mut rows: Vec<(i64, u64, u64)> = Vec::new();
    if let Ok(t) = std::fs::read_to_string(cache) {
        for l in t.lines().skip(1) {
            let f: Vec<&str> = l.split('\t').collect();
            if let (Some(a), Some(b), Some(c)) = (f.first().and_then(|x| x.parse().ok()), f.get(1).and_then(|x| x.parse().ok()), f.get(2).and_then(|x| x.parse().ok())) {
                rows.push((a, b, c));
            }
        }
    }
    let size = std::fs::metadata(path)?.len();
    let done = rows.last().map(|r| r.1 + r.2).unwrap_or(0);
    if done > size {
        rows.clear(); // a different file: from the start
    }
    let from = rows.last().map(|r| r.1 + r.2).unwrap_or(0);
    if from < size {
        let new = scan(path, from)?;
        if !new.is_empty() {
            rows.extend(new);
            if let Some(dir) = cache.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let mut text = format!("{size}\n");
            for (id, off, len) in &rows {
                text.push_str(&format!("{id}\t{off}\t{len}\n"));
            }
            let tmp = cache.with_extension("tmp");
            if std::fs::File::create(&tmp).and_then(|mut f| f.write_all(text.as_bytes())).is_ok() {
                let _ = std::fs::rename(&tmp, cache);
            }
        }
    }
    Ok(rows)
}

/// One game's frames line.
pub fn read(path: &Path, off: u64, len: u64) -> Result<Value, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    f.seek(SeekFrom::Start(off)).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; len as usize];
    f.read_exact(&mut buf).map_err(|e| e.to_string())?;
    let mut text = Vec::new();
    GzDecoder::new(&buf[..]).read_to_end(&mut text).map_err(|e| e.to_string())?;
    serde_json::from_slice(&text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;

    #[test]
    fn members_are_found_and_read_and_the_index_grows() {
        let dir = std::env::temp_dir().join(format!("shc-console-frames-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(RunFile::Frames.name());
        let cache = dir.join("cache.tsv");
        let member = |id: i64| {
            let mut e = GzEncoder::new(Vec::new(), Compression::fast());
            e.write_all(format!("{{\"id\":{id},\"trace\":[[1,\"tax 2\",false,0,\"x\"]],\"pad\":\"{}\"}}\n", "y".repeat(5000 + id as usize)).as_bytes()).unwrap();
            e.finish().unwrap()
        };
        let mut bytes = Vec::new();
        for id in 0..3 {
            bytes.extend(member(id));
        }
        // a member cut off (a live run writing): not indexed
        let cut = member(3);
        bytes.extend(&cut[..cut.len() / 2]);
        std::fs::write(&path, &bytes).unwrap();
        let rows = index(&path, &cache).unwrap();
        assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), vec![0, 1, 2]);
        let v = read(&path, rows[1].1, rows[1].2).unwrap();
        assert_eq!(v["id"], 1);
        // the rest of the cut member arrives, then one more game: only the new part is read
        bytes.extend(&cut[cut.len() / 2..]);
        bytes.extend(member(4));
        std::fs::write(&path, &bytes).unwrap();
        let rows = index(&path, &cache).unwrap();
        assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), vec![0, 1, 2, 3, 4]);
        assert_eq!(read(&path, rows[4].1, rows[4].2).unwrap()["id"], 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ids() {
        assert_eq!(id_of(b"{\"id\":3399,\"checks\""), Some(3399));
        assert_eq!(id_of(b"{\"id\": 7}"), Some(7));
        assert_eq!(id_of(b"{\"x\":1}"), None);
    }
}
