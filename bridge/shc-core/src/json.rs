//! A minimal JSON object writer: enough for flat replies, with correct string escaping.

use std::fmt::Write;

/// Builds one JSON object: `Obj::new().int("gold", 1500).str("build", "1.1").finish()`.
#[derive(Default)]
pub struct Obj {
    buf: String,
}

impl Obj {
    pub fn new() -> Self {
        Obj { buf: String::from("{") }
    }

    fn key(&mut self, k: &str) {
        if self.buf.len() > 1 {
            self.buf.push(',');
        }
        push_str(&mut self.buf, k);
        self.buf.push(':');
    }

    pub fn str(mut self, k: &str, v: &str) -> Self {
        self.key(k);
        push_str(&mut self.buf, v);
        self
    }

    pub fn int(mut self, k: &str, v: i64) -> Self {
        self.key(k);
        let _ = write!(self.buf, "{v}");
        self
    }

    pub fn bool(mut self, k: &str, v: bool) -> Self {
        self.key(k);
        self.buf.push_str(if v { "true" } else { "false" });
        self
    }

    /// Insert already-encoded JSON (an array or nested object).
    pub fn raw(mut self, k: &str, json: &str) -> Self {
        self.key(k);
        self.buf.push_str(json);
        self
    }

    pub fn finish(mut self) -> String {
        self.buf.push('}');
        self.buf
    }
}

/// Encode a list of already-encoded JSON values as an array.
pub fn array<I: IntoIterator<Item = String>>(items: I) -> String {
    let mut s = String::from("[");
    for (i, it) in items.into_iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&it);
    }
    s.push(']');
    s
}

/// Encode a string as a JSON string literal.
pub fn string(v: &str) -> String {
    let mut s = String::new();
    push_str(&mut s, v);
    s
}

fn push_str(buf: &mut String, v: &str) {
    buf.push('"');
    for c in v.chars() {
        match c {
            '"' => buf.push_str("\\\""),
            '\\' => buf.push_str("\\\\"),
            '\n' => buf.push_str("\\n"),
            '\r' => buf.push_str("\\r"),
            '\t' => buf.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(buf, "\\u{:04x}", c as u32);
            }
            c => buf.push(c),
        }
    }
    buf.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_objects() {
        let s = Obj::new()
            .int("a", -1)
            .str("b", "x\"y\n")
            .bool("c", true)
            .raw("d", &array(["1".into(), "2".into()]))
            .finish();
        assert_eq!(s, r#"{"a":-1,"b":"x\"y\n","c":true,"d":[1,2]}"#);
    }

    #[test]
    fn empty_object() {
        assert_eq!(Obj::new().finish(), "{}");
    }
}
