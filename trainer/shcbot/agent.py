"""Talk to the in-game agent (the bridge): one command, one JSON reply.

Through shcman (the Windows-side game manager) when it runs and manages that game: that needs
no way to start Windows programs from WSL. Otherwise through `shc.exe --game PID -`."""
import json
import os
import subprocess

from shcbot import man

# (The repository's own build of the client: trainer/shcbot/ is two folders below its root.)
SHC = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "target", "i686-pc-windows-msvc", "release", "shc.exe")


class AgentError(RuntimeError):
    pass


class Agent:
    def __init__(self, pid):
        self.pid = pid
        self.p = None
        if man.up():
            games = man.call("games").get("games", [])
            if any(g["pid"] == pid for g in games):
                return          # the manager relays every command
        self.p = subprocess.Popen([SHC, "--game", str(pid), "-"], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True, bufsize=1)

    def raw(self, cmd):
        """Send one command; return the reply dict, ok or not."""
        if self.p is None:
            try:
                return man.call(f"agent {self.pid} {cmd}")
            except man.ManagerDown as e:
                raise AgentError(str(e))
        self.p.stdin.write(cmd + "\n")
        self.p.stdin.flush()
        line = self.p.stdout.readline()
        if not line:
            raise AgentError(f"agent closed the stream after {cmd!r}")
        return json.loads(line)

    def __call__(self, cmd):
        """Send one command; raise AgentError unless the reply is ok."""
        r = self.raw(cmd)
        if not r.get("ok"):
            raise AgentError(f"{cmd!r}: {r.get('error', r)}")
        return r

    def close(self):
        if self.p is not None and self.p.poll() is None:
            self.p.stdin.close()
            self.p.wait(timeout=10)

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()
