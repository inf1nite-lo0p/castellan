//! `shc`: the command-line client for shc-bridge.
//!
//!     shc inject                 load the agent into the running game
//!     shc games                  the running games: process id and whether an agent serves it
//!     shc --game PID state       pick a game when several run (or set SHC_GAME=PID);
//!     shc inject --game all      `inject` also takes `all`
//!     shc ping                   any other words are sent as one command; the JSON reply is printed
//!     shc scan gold i32 1500
//!     shc -                      read commands from stdin, one per line; each reply line is
//!                                printed (and flushed) before the next command is read
//!
//! Exit status is 0 when every reply has `"ok":true`, 1 otherwise, 2 when the agent is unreachable.

mod inject;

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use shc_core::{pipe_name, win, WINDOW_TITLE};

const USAGE: &str = "usage: shc [--game PID] inject [--dll PATH] | shc [--game PID] COMMAND [ARGS...] | \
                     shc [--game PID] - | shc games   (shc help lists commands)";

/// Which game a command goes to.
#[derive(Clone, Copy)]
enum Pick {
    /// The only one running.
    Only,
    Pid(u32),
    /// Every game (`inject` only).
    All,
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut pick = match std::env::var("SHC_GAME") {
        Ok(v) if !v.is_empty() => match parse_pick(&v) {
            Some(p) => p,
            None => return usage_error(&format!("SHC_GAME must be a process id or all, not {v:?}")),
        },
        _ => Pick::Only,
    };
    if args.first().map(String::as_str) == Some("--game") {
        match args.get(1).and_then(|v| parse_pick(v)) {
            Some(p) => pick = p,
            None => return usage_error("--game takes a game's process id (see `shc games`) or all"),
        }
        args.drain(..2);
    }
    if matches!(pick, Pick::All) && args.first().map(String::as_str) != Some("inject") {
        return usage_error("--game all only works with inject");
    }
    match args.first().map(String::as_str) {
        Some("games") => {
            for (_, pid) in win::windows_titled(WINDOW_TITLE) {
                let serving = open_pipe(pid).is_ok();
                println!("{{\"pid\":{pid},\"agent\":{serving}}}");
            }
            ExitCode::SUCCESS
        }
        None | Some("-h" | "--help") => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Some("inject") => {
            let pids = match pick {
                Pick::All => win::windows_titled(WINDOW_TITLE).into_iter().map(|(_, p)| p).collect(),
                _ => match game(pick) {
                    Ok(pid) => vec![pid],
                    Err(e) => return fail(&e),
                },
            };
            if pids.is_empty() {
                return fail(&format!("no game window titled {WINDOW_TITLE:?}"));
            }
            let mut code = ExitCode::SUCCESS;
            for pid in pids {
                match inject::run(pid, &args[1..]) {
                    Ok(msg) => println!("{msg}"),
                    Err(e) => {
                        eprintln!("inject {pid}: {e}");
                        code = ExitCode::from(2);
                    }
                }
            }
            code
        }
        Some(cmd) => {
            let pid = match game(pick) {
                Ok(pid) => pid,
                Err(e) => return fail(&e),
            };
            if cmd == "-" {
                // Streamed: each reply is printed as soon as it comes, so a program can talk to
                // the agent through one `shc -` process.
                let lines = io::stdin().lock().lines().map_while(Result::ok);
                send_all(pid, lines.filter(|l| !l.trim().is_empty()))
            } else {
                send_all(pid, std::iter::once(args.join(" ")))
            }
        }
    }
}

fn parse_pick(v: &str) -> Option<Pick> {
    match v {
        "all" => Some(Pick::All),
        _ => v.parse().ok().map(Pick::Pid),
    }
}

fn usage_error(msg: &str) -> ExitCode {
    eprintln!("{msg}\n{USAGE}");
    ExitCode::from(2)
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("{msg}");
    ExitCode::from(2)
}

/// The process id of the game to talk to.
fn game(pick: Pick) -> Result<u32, String> {
    let running: Vec<u32> = win::windows_titled(WINDOW_TITLE).into_iter().map(|(_, p)| p).collect();
    match pick {
        Pick::Pid(pid) if running.contains(&pid) => Ok(pid),
        Pick::Pid(pid) => Err(format!("no game with process id {pid} (running: {running:?})")),
        Pick::All => Err("--game all only works with inject".into()),
        Pick::Only => match running.as_slice() {
            [] => Err(format!("no game window titled {WINDOW_TITLE:?}: is the game running?")),
            [pid] => Ok(*pid),
            _ => Err(format!(
                "{} games are running {running:?}: pick one with --game PID",
                running.len()
            )),
        },
    }
}

fn send_all(pid: u32, cmds: impl Iterator<Item = String>) -> ExitCode {
    let pipe = match connect(pid, Duration::from_secs(2)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("cannot reach the agent in game {pid}: {e}\nwas `shc inject` run for it?");
            return ExitCode::from(2);
        }
    };
    let mut out = match pipe.try_clone() {
        Ok(f) => f,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let mut replies = BufReader::new(pipe);
    let mut all_ok = true;
    for cmd in cmds {
        let mut reply = String::new();
        let sent = writeln!(out, "{cmd}").and_then(|_| out.flush());
        if sent.is_err() || replies.read_line(&mut reply).unwrap_or(0) == 0 {
            eprintln!("the agent closed the connection");
            return ExitCode::from(2);
        }
        let reply = reply.trim_end();
        all_ok &= reply.starts_with("{\"ok\":true");
        let mut stdout = io::stdout().lock();
        if writeln!(stdout, "{reply}").and_then(|_| stdout.flush()).is_err() {
            break; // the reader went away
        }
    }
    if all_ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn open_pipe(pid: u32) -> io::Result<File> {
    OpenOptions::new().read(true).write(true).open(pipe_name(pid))
}

/// Open the agent's pipe in game `pid`, retrying while it is busy or not yet created.
pub(crate) fn connect(pid: u32, wait: Duration) -> io::Result<File> {
    let end = Instant::now() + wait;
    loop {
        match open_pipe(pid) {
            Ok(f) => return Ok(f),
            Err(e) if Instant::now() < end => {
                let _ = e;
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    }
}
