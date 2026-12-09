//! Client for shcman, the game manager (tools/shcman.py): requests are files in %TEMP%\shcman.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

pub fn dir() -> PathBuf {
    std::env::temp_dir().join("shcman")
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Whether the manager wrote its heartbeat in the last 5 s.
pub fn up() -> bool {
    std::fs::read_to_string(dir().join("alive.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v["time"].as_f64())
        .is_some_and(|t| now() - t < 5.0)
}

/// Send commands; one reply each, or None when the manager is down or does not answer in time.
pub fn send(cmds: &[String], timeout: Duration) -> Option<Vec<Value>> {
    static N: AtomicU64 = AtomicU64::new(0);
    if !up() {
        return None;
    }
    let id = format!("{:.6}-w{}-{}", now(), std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    let d = dir();
    let tmp = d.join(format!("tmp-{id}"));
    std::fs::write(&tmp, serde_json::to_string(cmds).ok()?).ok()?;
    std::fs::rename(&tmp, d.join(format!("req-{id}.json"))).ok()?;
    let res = d.join(format!("res-{id}.json"));
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        if let Ok(s) = std::fs::read_to_string(&res) {
            if let Ok(v) = serde_json::from_str::<Value>(&s) {
                let _ = std::fs::remove_file(&res);
                return v["results"].as_array().cloned();
            }
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    None
}

/// One command; its reply if it has "ok": true, else the error text.
pub fn call(cmd: &str, timeout: Duration) -> Result<Value, String> {
    let r = send(&[cmd.to_string()], timeout).and_then(|mut v| v.pop()).ok_or("no answer from the game manager")?;
    if r["ok"].as_bool() == Some(true) {
        Ok(r)
    } else {
        Err(format!("{}: {}", cmd.split(' ').take(3).collect::<Vec<_>>().join(" "), r["error"].as_str().unwrap_or("failed")))
    }
}

/// {pid: role} from roles.json (the trainer and the console write it).
pub fn roles() -> HashMap<u32, String> {
    let mut out = HashMap::new();
    if let Some(Value::Object(m)) = std::fs::read_to_string(dir().join("roles.json")).ok().and_then(|s| serde_json::from_str(&s).ok()) {
        for (k, v) in m {
            if let (Ok(pid), Some(role)) = (k.parse(), v.as_str()) {
                out.insert(pid, role.to_string());
            }
        }
    }
    out
}

pub fn set_role(pid: u32, role: Option<&str>) {
    let path = dir().join("roles.json");
    let mut m = match std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
        Some(Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    match role {
        Some(r) => m.insert(pid.to_string(), Value::String(r.to_string())),
        None => m.remove(&pid.to_string()),
    };
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, Value::Object(m).to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}
