"""shcman: a small Windows-side manager for Stronghold Crusader game windows.

It launches games, loads the agent into them, takes them to the main menu, relays agent
commands, and keeps a number of games alive (relaunching one that dies or stops answering).
It only ever touches games it launched itself: a game you start by hand is left alone.

Run on Windows (standard library only):   python tools\\shcman.py
Clients write requests as files, so it works with no network and with no way to start Windows
programs from the client (for example from WSL when its interop is down):

    %TEMP%\\shcman\\req-<id>.json   a JSON list of command strings
    %TEMP%\\shcman\\res-<id>.json   {"results": [one reply per command], "ms": N}

Commands:
    ping
    games                     the games it manages: pid, agent loaded, game mode, tick
    launch [N]                start N fresh games (default 1), load the agent, go to the main
                              menu; replies with their pids
    kill PID|all              end one managed game, or all of them
    agent PID COMMAND...      send one command to that game's agent; its JSON reply
    release PID               close the connection to that game's agent (to use shc.exe directly)
    keep N                    keep N managed games running (0: stop relaunching)
    build                     unload the agent from managed games, cargo build --release, load it
                              again (games keep their state)
    log [N]                   the last N lines of the manager's log (default 30)

Each game is pinned to its own CPU core (the game is one busy loop: it uses a whole core even at
the menu, and puts itself on core 0 when it starts) and runs below normal priority, so games do not
fight each other or the desktop. Cores
are taken from the highest-numbered down (on hybrid Intel CPUs those are the efficiency cores, which
leaves the fast ones to the desktop); SHCMAN_CORES=16-23 or 4,6,8 names them instead. At most
SHCMAN_MAX_GAMES games run (default 12, and never more than there are cores for).

Each game has its own lock: commands to different games run at the same time, and a game that is
slow or stuck holds up only its own clients.

A heartbeat file (%TEMP%\\shcman\\alive.json) is rewritten every second while it runs.
Only one manager runs at a time (a named mutex); a second one exits with code 3.
"""
import ctypes
import ctypes.wintypes as wt
import json
import os
import queue
import subprocess
import sys
import threading
import time
import traceback
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "trainer"))
from shcbot.local import need  # noqa: E402  (this PC's settings: the repository's local.env)

GAME_DIR = Path(need("SHC_GAME_DIR"))
GAME_EXE = GAME_DIR / "Stronghold Crusader.exe"
SHC = REPO / "target" / "i686-pc-windows-msvc" / "release" / "shc.exe"
CARGO = Path(os.environ.get("CARGO", Path.home() / ".cargo" / "bin" / "cargo.exe"))
TEMP = Path(os.environ["TEMP"])
QUEUE = TEMP / "shcman"
STATE = QUEUE / "state.json"        # the games it launched, so a restarted manager adopts them
LOG = QUEUE / "shcman.log"
NO_WINDOW = 0x08000000              # CREATE_NO_WINDOW
BELOW_NORMAL = 0x00004000           # BELOW_NORMAL_PRIORITY_CLASS
AGENT_TIMEOUT = 120                 # seconds for one agent command (restart waits for the goods)

user32, kernel32 = ctypes.windll.user32, ctypes.windll.kernel32


def log(msg):
    line = f"{time.strftime('%Y-%m-%d %H:%M:%S')} {msg}"
    print(line, flush=True)
    with open(LOG, "a", encoding="utf-8") as f:
        f.write(line + "\n")


def alive(pid):
    """Is process `pid` running (and not exited)?"""
    h = kernel32.OpenProcess(0x1000, False, pid)        # PROCESS_QUERY_LIMITED_INFORMATION
    if not h:
        return False
    code = wt.DWORD()
    ok = kernel32.GetExitCodeProcess(h, ctypes.byref(code))
    kernel32.CloseHandle(h)
    return bool(ok) and code.value == 259               # STILL_ACTIVE


def created(pid):
    """Process creation time, to tell a game from a later process that reused its pid."""
    h = kernel32.OpenProcess(0x1000, False, pid)
    if not h:
        return None
    c, e, k, u = wt.FILETIME(), wt.FILETIME(), wt.FILETIME(), wt.FILETIME()
    ok = kernel32.GetProcessTimes(h, ctypes.byref(c), ctypes.byref(e), ctypes.byref(k), ctypes.byref(u))
    kernel32.CloseHandle(h)
    return (c.dwHighDateTime << 32 | c.dwLowDateTime) if ok else None


def window_of(pid):
    """The visible top-level window of process `pid`, or None."""
    found = []

    @ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    def each(hwnd, _):
        owner = wt.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd):
            found.append(hwnd)
            return False
        return True

    user32.EnumWindows(each, 0)
    return found[0] if found else None


def terminate(pid):
    h = kernel32.OpenProcess(0x0001 | 0x00100000, False, pid)   # PROCESS_TERMINATE | SYNCHRONIZE
    if not h:
        return not alive(pid)
    kernel32.TerminateProcess(h, 1)
    kernel32.WaitForSingleObject(h, 10_000)
    kernel32.CloseHandle(h)
    return not alive(pid)


def shc(*args, timeout=60):
    """Run shc.exe once; its JSON reply (the last line), or an error dict."""
    try:
        p = subprocess.run([str(SHC), *map(str, args)], capture_output=True, text=True,
                           timeout=timeout, creationflags=NO_WINDOW)
    except subprocess.TimeoutExpired:
        return {"ok": False, "error": f"shc {' '.join(map(str, args))}: no answer in {timeout} s"}
    out = p.stdout.strip().splitlines()
    try:
        return json.loads(out[-1])
    except (IndexError, ValueError):
        return {"ok": False, "error": (p.stderr or p.stdout).strip()[-400:]}


def cores():
    """The CPU cores games may be pinned to, best first."""
    n = os.cpu_count() or 1
    spec = os.environ.get("SHCMAN_CORES")
    if spec:
        out = []
        for part in spec.split(","):
            lo, _, hi = part.partition("-")
            out += range(int(lo), int(hi or lo) + 1)
        return [c for c in out if 0 <= c < n]
    return list(range(n - 1, max(1, n // 2) - 1, -1)) or [0]     # the upper half, highest first


def max_games():
    return min(int(os.environ.get("SHCMAN_MAX_GAMES", 12)), len(cores()))


def reserved():
    """Games (and so cores) kept free for watching: only `launch N watch` (the console's replay
    window) may take them. SHCMAN_RESERVE, default 1."""
    return max(0, int(os.environ.get("SHCMAN_RESERVE", 1)))


def pin(pid, core):
    """Pin a process to one core, below normal priority."""
    h = kernel32.OpenProcess(0x0200 | 0x1000, False, pid)       # SET_INFORMATION | QUERY_LIMITED
    if not h:
        return False
    ok = kernel32.SetProcessAffinityMask(h, ctypes.c_size_t(1 << core))
    kernel32.SetPriorityClass(h, BELOW_NORMAL)
    kernel32.CloseHandle(h)
    return bool(ok)


def pinned_to(pid):
    """The process's affinity mask, or None."""
    h = kernel32.OpenProcess(0x1000, False, pid)
    if not h:
        return None
    mine, system = ctypes.c_size_t(), ctypes.c_size_t()
    ok = kernel32.GetProcessAffinityMask(h, ctypes.byref(mine), ctypes.byref(system))
    kernel32.CloseHandle(h)
    return mine.value if ok else None


class AgentLink:
    """One persistent `shc.exe --game PID -` connection: one command per line, one reply each."""

    def __init__(self, pid):
        self.pid = pid
        self.p = subprocess.Popen([str(SHC), "--game", str(pid), "-"], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                                  bufsize=1, creationflags=NO_WINDOW)
        self.lines = queue.Queue()
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.p.stdout:
            self.lines.put(line)
        self.lines.put(None)

    def send(self, cmd, timeout=AGENT_TIMEOUT):
        if self.p.poll() is not None:
            raise RuntimeError("the connection to the agent closed")
        self.p.stdin.write(cmd + "\n")
        self.p.stdin.flush()
        end = time.time() + timeout
        while True:
            try:
                line = self.lines.get(timeout=max(0.0, end - time.time()))
            except queue.Empty:
                raise TimeoutError(f"the agent did not answer {cmd!r} within {timeout} s")
            if line is None:
                raise RuntimeError("the connection to the agent closed")
            line = line.strip()
            if line.startswith("{"):
                return json.loads(line)
            # anything else is the client's own message (e.g. it cannot reach the agent)
            raise RuntimeError(line)

    def close(self):
        try:
            self.p.stdin.close()
            self.p.wait(timeout=5)
        except Exception:
            self.p.kill()


class Manager:
    def __init__(self):
        self.games = {}         # pid -> {"created": filetime, "launched": time}
        self.links = {}         # pid -> AgentLink
        self.keep = 0
        self.misses = {}        # pid -> health checks failed in a row
        self.lock = threading.RLock()       # the tables above: held only briefly
        self.locks = {}                     # pid -> that game's lock: one command at a time per game
        self.building = threading.Lock()    # `build` and `launch` take turns (both are heavy)
        self._load()

    # --- state -------------------------------------------------------------------------------
    def _load(self):
        try:
            st = json.loads(STATE.read_text())
        except (OSError, ValueError):
            return
        self.keep = st.get("keep", 0)
        for pid, g in st.get("games", {}).items():
            pid = int(pid)
            if alive(pid) and created(pid) == g["created"]:
                if g.get("core") is None:       # launched by an older manager: give it a core
                    used = {x.get("core") for x in self.games.values()}
                    g["core"] = next((c for c in cores() if c not in used), None)
                self.games[pid] = g
                log(f"adopted game {pid}")

    def _save(self):
        with self.lock:
            tmp = STATE.with_suffix(".tmp")
            tmp.write_text(json.dumps({"keep": self.keep, "games": {str(p): g for p, g in self.games.items()}}))
            tmp.replace(STATE)

    def _forget(self, pid):
        with self.lock:
            link = self.links.pop(pid, None)
            self.games.pop(pid, None)
            self.misses.pop(pid, None)
            self.locks.pop(pid, None)
            self._save()
        if link:
            link.close()

    def game_lock(self, pid):
        with self.lock:
            return self.locks.setdefault(pid, threading.RLock())

    def free_core(self):
        """A core no managed game is pinned to (the best one), or None."""
        with self.lock:
            used = {g.get("core") for g in self.games.values()}
        return next((c for c in cores() if c not in used), None)

    def link(self, pid):
        with self.lock:
            if pid not in self.games:
                raise ValueError(f"game {pid} is not one this manager launched (see `games`)")
            if pid not in self.links:
                self.links[pid] = AgentLink(pid)
            return self.links[pid]

    def agent(self, pid, cmd, timeout=AGENT_TIMEOUT, wait=None):
        """One command to a game's agent. `wait`: seconds to wait for the game when another
        command is running in it (None: as long as it takes); busy past that is an error reply."""
        lock = self.game_lock(pid)
        if not lock.acquire(timeout=-1 if wait is None else wait):
            return {"ok": False, "busy": True, "error": f"game {pid} is busy with another command"}
        try:
            return self.link(pid).send(cmd, timeout)
        except (RuntimeError, TimeoutError, OSError, ValueError) as e:
            with self.lock:
                link = self.links.pop(pid, None)
            if link:
                link.close()
            return {"ok": False, "error": str(e)}
        finally:
            lock.release()

    def launch_one(self, watch=False):
        with self.lock:
            if len(self.games) >= max_games():
                raise RuntimeError(f"{len(self.games)} games are running: that is the limit "
                                   f"(SHCMAN_MAX_GAMES, and one core each)")
            if not watch and len(self.games) >= max_games() - reserved():
                raise RuntimeError(f"{len(self.games)} games are running: the last {reserved()} of "
                                   f"{max_games()} are kept for watching (launch N watch; SHCMAN_RESERVE)")
            core = self.free_core()
            si = subprocess.STARTUPINFO()
            si.dwFlags |= subprocess.STARTF_USESHOWWINDOW
            si.wShowWindow = 4                      # SW_SHOWNOACTIVATE: do not take the user's focus
            p = subprocess.Popen([str(GAME_EXE)], cwd=str(GAME_DIR), startupinfo=si)
            pid = p.pid
            self.games[pid] = {"created": created(pid), "launched": time.time(), "core": core}
            self._save()
        log(f"launched game {pid}")
        end = time.time() + 60
        while not window_of(pid):
            if time.time() > end or not alive(pid):
                self.kill(pid)
                raise RuntimeError(f"game {pid} did not open a window")
            time.sleep(0.25)
        # Load the agent (retry: the game may still be setting up its window).
        for _ in range(40):
            r = shc("--game", pid, "inject", timeout=30)
            if r.get("ok"):
                break
            time.sleep(0.5)
        else:
            self.kill(pid)
            raise RuntimeError(f"cannot load the agent into game {pid}: {r.get('error')}")
        # To the main menu. While the intro videos play the game does not run the agent's
        # commands; Esc (posted to its window, not typed) skips a video, so post it and retry.
        end = time.time() + 90
        while True:
            r = self.agent(pid, "quit", timeout=10)
            if r.get("ok") or time.time() > end:
                break
            hwnd = window_of(pid)
            if hwnd:
                user32.PostMessageW(hwnd, 0x0100, 0x1B, 0x00010001)            # WM_KEYDOWN Esc
                user32.PostMessageW(hwnd, 0x0101, 0x1B, 0xC0010001)            # WM_KEYUP
            time.sleep(1)
        if not r.get("ok"):
            log(f"game {pid}: cannot reach the main menu: {r.get('error')}")
        else:
            log(f"game {pid} is at the main menu")
        # The game puts itself on core 0 while it starts (every game on one core): pin it now that
        # it is up. The health check pins it again should it move.
        self.repin(pid)
        return {"pid": pid, "menu": bool(r.get("ok")), "core": core}

    def repin(self, pid):
        with self.lock:
            core = self.games.get(pid, {}).get("core")
        if core is not None and pinned_to(pid) != 1 << core:
            log(f"game {pid} pinned to core {core}" if pin(pid, core) else f"game {pid}: cannot pin to core {core}")

    def kill(self, pid):
        with self.lock:
            link = self.links.pop(pid, None)
        if link:
            link.close()
        gone = terminate(pid)
        self._forget(pid)
        log(f"killed game {pid}" + ("" if gone else " (it may still be closing)"))
        return gone

    def describe(self, pid):
        with self.lock:
            core = self.games.get(pid, {}).get("core")
        d = {"pid": pid, "running": alive(pid), "window": bool(window_of(pid)), "core": core}
        if d["running"]:
            r = self.agent(pid, "peek i32 0xD19EA8 0xD19E58 0xD81614", timeout=10, wait=2)
            if r.get("ok"):
                mode, screen, tick = r["values"]
                d.update(agent=True, game_mode=mode, screen=screen, tick=tick,
                         at_menu=(mode == 0 and screen == 41))
            elif r.get("busy"):
                d.update(agent=True, busy=True)
            else:
                d.update(agent=False, error=r.get("error"))
        return d

    def health(self):
        """Every few seconds: drop dead games, relaunch to `keep`, kill a game that stops answering.
        A game busy with a command is in use, so it is not pinged (and not counted as stuck)."""
        with self.lock:
            pids = list(self.games)
        for pid in pids:
            if not alive(pid):
                log(f"game {pid} is gone")
                self._forget(pid)
                continue
            self.repin(pid)
            r = self.agent(pid, "ping", timeout=15, wait=0)
            if r.get("ok") or r.get("busy"):
                self.misses[pid] = 0
                continue
            self.misses[pid] = self.misses.get(pid, 0) + 1
            log(f"game {pid} did not answer ({self.misses[pid]}): {r.get('error')}")
            if self.misses[pid] >= 3:
                log(f"game {pid} is stuck: ending it")
                self.kill(pid)
        while len(self.games) < min(self.keep, max_games()):
            try:
                with self.building:
                    self.launch_one()
            except Exception as e:
                log(f"relaunch failed: {e}")
                break

    def build(self):
        """Unload the agent everywhere, build, load it again. Waits for running commands to end."""
        with self.building:
            with self.lock:
                pids = list(self.games)
            locks = [self.game_lock(pid) for pid in pids]
            for l in locks:
                l.acquire()
            try:
                for pid in pids:
                    self.agent(pid, "unload", timeout=20)
                    with self.lock:
                        link = self.links.pop(pid, None)
                    if link:
                        link.close()
                p = subprocess.run([str(CARGO), "build", "--release"], cwd=str(REPO), capture_output=True,
                                   text=True, creationflags=NO_WINDOW)
                out = (p.stdout + p.stderr).strip().splitlines()
                loaded = {pid: shc("--game", pid, "inject", timeout=30).get("ok", False) for pid in pids}
                return {"ok": p.returncode == 0, "cargo": out[-15:], "reloaded": loaded}
            finally:
                for l in locks:
                    l.release()

    # --- commands ----------------------------------------------------------------------------
    def run(self, cmd):
        op, *a = cmd.split()
        if op == "ping":
            return {"ok": True, "games": len(self.games), "keep": self.keep, "max": max_games()}
        if op == "games":
            with self.lock:
                pids = sorted(self.games)
            return {"ok": True, "keep": self.keep, "max": max_games(), "games": [self.describe(p) for p in pids]}
        if op == "launch":
            n = int(a[0]) if a and a[0].isdigit() else 1
            watch = "watch" in a        # launch [N] [watch]: watch may use the slot kept for watching
            out = []
            with self.building:         # one game starts at a time
                for _ in range(n):
                    out.append(self.launch_one(watch))
            return {"ok": True, "launched": out}
        if op == "kill":
            with self.lock:
                pids = list(self.games) if a == ["all"] else [int(a[0])]
                for pid in pids:
                    if pid not in self.games:
                        return {"ok": False, "error": f"game {pid} is not one this manager launched"}
                if a == ["all"]:
                    self.keep = 0       # otherwise the health check would bring them back
                    self._save()
            return {"ok": True, "killed": {pid: self.kill(pid) for pid in pids}}
        if op == "agent":
            return self.agent(int(a[0]), " ".join(a[1:]))
        if op == "release":
            with self.lock:
                link = self.links.pop(int(a[0]), None)
            if link:
                link.close()
            return {"ok": True}
        if op == "keep":
            self.keep = max(0, int(a[0]))
            self._save()
            return {"ok": True, "keep": self.keep}
        if op == "build":
            return self.build()
        if op == "log":
            n = int(a[0]) if a else 30
            lines = LOG.read_text(encoding="utf-8").splitlines() if LOG.exists() else []
            return {"ok": True, "log": lines[-n:]}
        return {"ok": False, "error": f"unknown command {op!r}"}


def clean_temp():
    """Remove the agent's per-load DLL copies left by games that have ended."""
    for f in TEMP.glob("shc-agent-*-*.dll"):
        try:
            if not alive(int(f.name.split("-")[2])):
                f.unlink()
        except (ValueError, OSError):
            pass


def main():
    QUEUE.mkdir(exist_ok=True)
    kernel32.CreateMutexW(None, False, "Local\\shcman")
    if kernel32.GetLastError() == 183:                  # ERROR_ALREADY_EXISTS
        print("shcman is already running", flush=True)
        sys.exit(3)
    for f in QUEUE.glob("req-*.json"):
        f.unlink()
    clean_temp()
    m = Manager()
    log(f"shcman up: queue {QUEUE}, {len(m.games)} games, keep {m.keep}")

    def background():
        while True:
            try:
                tmp = QUEUE / "alive.tmp"
                tmp.write_text(json.dumps({"pid": os.getpid(), "time": time.time()}))
                tmp.replace(QUEUE / "alive.json")
            except OSError:
                pass
            time.sleep(1)

    def watchdog():
        while True:
            time.sleep(5)
            try:
                m.health()
            except Exception:
                log("health check failed: " + traceback.format_exc(limit=3))

    threading.Thread(target=background, daemon=True).start()
    threading.Thread(target=watchdog, daemon=True).start()

    # Each request runs on its own thread, its commands in order. Commands to one game queue on
    # that game's lock; requests for different games do not wait for each other.
    def serve(req, cmds):
        t0, out = time.time(), []
        for c in cmds:
            try:
                out.append(m.run(c))
            except Exception as e:
                out.append({"ok": False, "error": f"{type(e).__name__}: {e}"})
        res = QUEUE / req.name.replace("req-", "res-")
        tmp = res.with_suffix(".tmp")
        tmp.write_text(json.dumps({"results": out, "ms": round((time.time() - t0) * 1000)}))
        tmp.replace(res)

    while True:
        reqs = sorted(QUEUE.glob("req-*.json"))
        if not reqs:
            time.sleep(0.005)
            continue
        for req in reqs:
            try:
                cmds = json.loads(req.read_text())
            except (OSError, ValueError):
                continue        # still being written
            req.unlink()
            threading.Thread(target=serve, args=(req, cmds), daemon=True).start()


if __name__ == "__main__":
    main()
