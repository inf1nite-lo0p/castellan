//! `shc`: the command-line client for shc-bridge.
//!
//!     shc inject                 load the agent into the running game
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

use shc_core::PIPE_NAME;

const USAGE: &str = "usage: shc inject [--dll PATH] | shc COMMAND [ARGS...] | shc -   (shc help lists commands)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help") => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Some("inject") => match inject::run(&args[1..]) {
            Ok(msg) => {
                println!("{msg}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("inject: {e}");
                ExitCode::from(2)
            }
        },
        Some("-") => {
            // Streamed: each reply is printed as soon as it comes, so a program can talk to the
            // agent through one `shc -` process.
            let lines = io::stdin().lock().lines().map_while(Result::ok);
            send_all(lines.filter(|l| !l.trim().is_empty()))
        }
        Some(_) => send_all(std::iter::once(args.join(" "))),
    }
}

fn send_all(cmds: impl Iterator<Item = String>) -> ExitCode {
    let pipe = match connect(Duration::from_secs(2)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("cannot reach the agent on {PIPE_NAME}: {e}\nis the game running, and was `shc inject` run?");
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

/// Open the agent's pipe, retrying while it is busy or not yet created.
pub(crate) fn connect(wait: Duration) -> io::Result<File> {
    let end = Instant::now() + wait;
    loop {
        match OpenOptions::new().read(true).write(true).open(PIPE_NAME) {
            Ok(f) => return Ok(f),
            Err(e) if Instant::now() < end => {
                let _ = e;
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    }
}
