//! The wire protocol.
//!
//! A client writes one request per line: a command word and space-separated arguments.
//! The agent answers each request with exactly one line of JSON, always carrying `"ok"`.
//! On failure the line is `{"ok":false,"error":"..."}`.
//!
//! Numbers may be decimal (`1500`, `-3`) or hexadecimal (`0x58C000`).

use crate::json::Obj;

/// A parsed request line.
#[derive(Debug, PartialEq, Eq)]
pub struct Request<'a> {
    pub cmd: &'a str,
    pub args: Vec<&'a str>,
}

impl<'a> Request<'a> {
    pub fn parse(line: &'a str) -> Option<Self> {
        let mut it = line.split_whitespace();
        let cmd = it.next()?;
        Some(Request {
            cmd,
            args: it.collect(),
        })
    }

    /// Argument `i` as an integer, or an error message naming it.
    pub fn int(&self, i: usize, what: &str) -> Result<i64, String> {
        let a = self.args.get(i).ok_or_else(|| format!("missing argument: {what}"))?;
        parse_int(a).ok_or_else(|| format!("not a number for {what}: {a:?}"))
    }

    pub fn str(&self, i: usize, what: &str) -> Result<&'a str, String> {
        self.args
            .get(i)
            .copied()
            .ok_or_else(|| format!("missing argument: {what}"))
    }
}

pub fn parse_int(s: &str) -> Option<i64> {
    let (neg, body) = match s.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, s),
    };
    let v = match body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        Some(hex) => i64::from_str_radix(hex, 16).ok()?,
        None => body.parse().ok()?,
    };
    Some(if neg { -v } else { v })
}

pub fn error(msg: &str) -> String {
    Obj::new().bool("ok", false).str("error", msg).finish()
}

/// Start a successful reply; add fields and call `finish`.
pub fn ok() -> Obj {
    Obj::new().bool("ok", true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_requests() {
        let r = Request::parse("  read 0x58C000  16 ").unwrap();
        assert_eq!(r.cmd, "read");
        assert_eq!(r.int(0, "addr"), Ok(0x58C000));
        assert_eq!(r.int(1, "len"), Ok(16));
        assert!(r.int(2, "x").is_err());
        assert!(Request::parse("   ").is_none());
    }

    #[test]
    fn parses_ints() {
        assert_eq!(parse_int("-0x10"), Some(-16));
        assert_eq!(parse_int("42"), Some(42));
        assert_eq!(parse_int("4x2"), None);
    }

    #[test]
    fn errors_are_json() {
        assert_eq!(error("no \"x\""), r#"{"ok":false,"error":"no \"x\""}"#);
    }
}
