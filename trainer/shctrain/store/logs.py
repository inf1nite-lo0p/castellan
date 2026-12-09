"""Reading the search's raw logs as they are on disk, including what a crash leaves. Standard library only.

games.jsonl: one JSON line a game. A crash can leave a last line without its newline; a resumed
search then appends its next line to it, so one line holds a cut-off game and a whole one. The
reader stops at a line that is not finished yet (the search may be writing it) and takes the whole
game back out of a glued line (from its last '{"id":').

frames.jsonl.gz: one gzip stream per search session ("at" mode), flushed every 50 games. A crash
leaves that session's stream cut off, and the next session's stream starts right after it; a
plain gzip reader stops with an error at the cut and never reaches what follows. This reader
finds the next stream's header and goes on; the games written after the last flush are lost
(their games read with has_frames false). Before it fails, the decoder can turn the first bytes of
the next stream into garbage, so the cut-off line may come out with garbage after it: such a line
does not parse, and the converter counts it as missing (`unreadable` in the chunk's state).
"""
import json
import os
import re
import zlib
from collections import deque

ID = re.compile(rb'^\{"id":\s*(-?\d+)')
MAGIC = b"\x1f\x8b\x08"
BLOCK = 1 << 20


def line_id(raw):
    """The game id at the head of a log line (bytes), or None."""
    m = ID.match(raw)
    return int(m.group(1)) if m else None


def _parse(raw):
    """A log line (bytes, without its newline) -> (record, skip): skip = bytes of a cut-off game
    glued in front of the record (0 if none); record None when nothing could be read."""
    try:
        return json.loads(raw), 0
    except ValueError:
        k = raw.rfind(b'{"id":')
        if k > 0:
            try:
                return json.loads(raw[k:]), k
            except ValueError:
                pass
    return None, 0


def iter_games(path, start=0):
    """(offset, length, record, raw bytes) for each finished line of games.jsonl from byte `start`.
    offset/length cover the record's own bytes (without its newline; without a glued cut-off game).
    record None: a line that does not parse at all (counted by the caller)."""
    with open(path, "rb") as f:
        f.seek(start)
        off = start
        for raw in f:
            if not raw.endswith(b"\n"):
                break               # not finished (being written, or cut by a crash with nothing after it)
            n = len(raw)
            body = raw[:-1]
            e, skip = _parse(body)
            yield off + skip, n - 1 - skip, e, body[skip:]
            off += n


def read_game_line(path, off, length):
    with open(path, "rb") as f:
        f.seek(off)
        return json.loads(f.read(length))


class Frames:
    """frames.jsonl.gz as a sequence of (id, line bytes), robust to cut-off streams.

    Forward only. `upto(hi)` yields the lines with id < hi that come next and leaves the first one
    at or past hi for the next call. It can be called again after the file has grown (--watch). A
    line whose id is not above the last one handed out is counted in `disorder` and dropped (the
    search writes in id order)."""

    PIECE = 64 * 1024

    def __init__(self, path):
        self.path = path
        self.f = open(path, "rb") if os.path.exists(path) else None
        self.pos = 0                    # file offset of the next compressed byte to read
        self.member = 0                 # file offset where the current gzip stream began
        self.d = zlib.decompressobj(31)
        self.text = b""                 # decompressed bytes not yet split into lines
        self.queue = deque()            # (id, raw) read and not yet handed out
        self.last = -1                  # highest id handed out or passed
        self.cuts = 0                   # cut-off streams stepped over
        self.bad = 0                    # lines that were not a frames record
        self.disorder = 0

    def _feed(self, data):
        """Decompress `data` (starting at file offset self.pos) across stream ends; returns the bytes
        out. On a cut stream: what came out before the cut, and the position of the next stream."""
        out = []
        while data:
            n = min(len(data), self.PIECE)
            piece = data[:n]
            keep = self.d.copy()
            try:
                o = self.d.decompress(piece)
            except zlib.error:
                # Again a byte at a time, to keep what came out before the cut.
                self.d = keep
                for k in range(n):
                    try:
                        out.append(self.d.decompress(piece[k:k + 1]))
                    except zlib.error:
                        break
                self._cut(out)
                return b"".join(out)
            out.append(o)
            if self.d.eof:
                used = n - len(self.d.unused_data)
                self.pos += used
                self.member = self.pos
                self.d = zlib.decompressobj(31)
                data = data[used:]
            else:
                self.pos += n
                data = data[n:]
        return b"".join(out)

    def _cut(self, out):
        """The current stream is cut off: drop its half line, go to the next stream."""
        tail = self.text + b"".join(out)
        out.clear()
        k = tail.rfind(b"\n")
        out.append(tail[:k + 1] if k >= 0 else b"")
        self.text = b""
        self.cuts += 1
        nxt = self._next_member(self.member + 1)
        self.pos = nxt if nxt is not None else os.fstat(self.f.fileno()).st_size
        self.member = self.pos
        self.d = zlib.decompressobj(31)

    def _next_member(self, at):
        """File offset of the next gzip header from `at` that starts a stream that decompresses."""
        while True:
            self.f.seek(at)
            buf = self.f.read(BLOCK + 2)
            if len(buf) < 3:
                return None
            k = buf.find(MAGIC)
            if k < 0:
                at += max(1, len(buf) - 2)
                continue
            cand = at + k
            self.f.seek(cand)
            probe = self.f.read(64 * 1024)
            try:
                zlib.decompressobj(31).decompress(probe)
                return cand
            except zlib.error:
                at = cand + 1

    def _fill(self):
        """Read until a line is queued; False at the (current) end of the file."""
        if self.f is None:
            return False
        while not self.queue:
            self.f.seek(self.pos)
            block = self.f.read(BLOCK)
            if not block:
                return False
            cut = self.cuts
            out = self._feed(block)
            if self.cuts != cut:            # (the half line was dropped and `text` is empty)
                data = out
            else:
                data = self.text + out
            if b"\n" not in data:
                self.text = data
                continue
            *lines, self.text = data.split(b"\n")
            for raw in lines:
                if not raw:
                    continue
                i = line_id(raw)
                if i is None:
                    try:
                        i = json.loads(raw).get("id")
                    except (ValueError, AttributeError):
                        i = None
                if not isinstance(i, int):
                    self.bad += 1
                    continue
                self.queue.append((i, raw))
        return True

    def peek_id(self):
        """The id of the next line; None at the (current) end of the file."""
        return self.queue[0][0] if self._fill() else None

    def upto(self, hi):
        """(id, raw line) for the next lines with id < hi."""
        while self._fill():
            i, raw = self.queue[0]
            if i >= hi:
                return
            self.queue.popleft()
            if i <= self.last:
                self.disorder += 1
                continue
            self.last = i
            yield i, raw

    def close(self):
        if self.f:
            self.f.close()
