"""Archiving a finished run's raw logs once every game is converted and verified.

games.jsonl -> raw/games.jsonl.zst (zstd), frames.jsonl.gz -> raw/frames.jsonl.gz (a copy: it is
compressed already). Each copy is read back and its SHA-256 compared with the original's. The
originals are removed only with --remove-originals, and only after that check; nothing is ever
removed silently. After removal the index's log_off/log_len no longer point anywhere (meta
raw = archived): readers use the Parquet files (api.game does).
"""
import hashlib
import json
import os
import shutil
import time

import pyarrow as pa

from shctrain.store import convert as C, index


def _sha(path, zstd=False):
    h = hashlib.sha256()
    if zstd:
        with pa.CompressedInputStream(pa.OSFile(path, "rb"), "zstd") as f:
            while True:
                b = f.read(1 << 22)
                if not b:
                    break
                h.update(b)
    else:
        with open(path, "rb") as f:
            for b in iter(lambda: f.read(1 << 22), b""):
                h.update(b)
    return h.hexdigest()


def ready(d, quiet=3600):
    """None when the run can be archived, else why not."""
    st = C.load_state(os.path.join(d, "parquet"), None)
    if not st.get("chunks"):
        return "nothing is converted"
    conv = C.Converter(d, log=lambda *a: None, clean=False)
    last, bad = conv.scan()
    if conv.idle_for() < quiet:
        return f"the run wrote to its logs {conv.idle_for():.0f} s ago (wanted: {quiet} s of quiet)"
    for c in range(last // st["chunk"] + 1):
        info = st["chunks"].get(str(c))
        if not info:
            return f"chunk {c} is not converted"
        if info["last"] < min(last, (c + 1) * st["chunk"] - 1):
            return f"chunk {c} was converted before its last games came"
        p = C.verify_chunk(os.path.join(d, "parquet"), c, info, os.path.join(d, "games.jsonl"))
        if p:
            return f"chunk {c} does not verify: {p[0]}"
    return None


def archive(d, yes=False, remove=False, quiet=3600, log=print):
    why = ready(d, quiet)
    if why:
        raise SystemExit(f"not archived: {why}")
    if not yes:
        raise SystemExit("ready to archive; run again with --yes")
    raw = os.path.join(d, "raw")
    os.makedirs(raw, exist_ok=True)
    done = {}
    g = os.path.join(d, "games.jsonl")
    if os.path.exists(g):
        out = os.path.join(raw, "games.jsonl.zst")
        tmp = out + ".tmp"
        with open(g, "rb") as src, pa.CompressedOutputStream(tmp, "zstd") as dst:
            for b in iter(lambda: src.read(1 << 22), b""):
                dst.write(b)
        want = _sha(g)
        if _sha(tmp, zstd=True) != want:
            os.remove(tmp)
            raise SystemExit("the zstd copy of games.jsonl does not read back the same: nothing changed")
        os.replace(tmp, out)
        done["games.jsonl"] = {"to": "raw/games.jsonl.zst", "sha256": want}
    f = os.path.join(d, "frames.jsonl.gz")
    if os.path.exists(f):
        out = os.path.join(raw, "frames.jsonl.gz")
        shutil.copyfile(f, out + ".tmp")
        want = _sha(f)
        if _sha(out + ".tmp") != want:
            raise SystemExit("the copy of frames.jsonl.gz does not read back the same")
        os.replace(out + ".tmp", out)
        done["frames.jsonl.gz"] = {"to": "raw/frames.jsonl.gz", "sha256": want}
    manifest = {"archived": time.strftime("%Y-%m-%d %H:%M:%S"), "files": done, "originals_removed": remove}
    json.dump(manifest, open(os.path.join(raw, "MANIFEST.json"), "w"), indent=1)
    if remove:
        for name in done:
            os.remove(os.path.join(d, name))
            log(f"removed {name} (its verified copy: raw/{os.path.basename(done[name]['to'])})")
        if os.path.exists(index.path_of(d)):
            db = index.connect(d, timeout=30)
            db.execute("INSERT OR REPLACE INTO meta VALUES ('raw', 'archived')")
            db.close()
    log(f"archived {', '.join(done)} to {raw}")
    return manifest
