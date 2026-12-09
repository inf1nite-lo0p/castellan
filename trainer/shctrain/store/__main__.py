"""python3 -m shctrain.store COMMAND RUN ...      (RUN: a name under runs/train, or a run folder)

    convert RUN [--watch] [--final] [--jobs J] [--idle S] [--chunk N] [--group G] [--level L]
        Finished chunks of the log -> runs/train/RUN/parquet/ (verified; idempotent; resumable).
        --watch: keep going as the run plays (and keep the index in step). --final: the run is over,
        convert its last, partial chunk now (otherwise that happens after --idle seconds, 900, with
        no new game).
    index RUN [--sync | --rebuild]
        runs/train/RUN/index.sqlite: --sync adds the games it lacks; --rebuild writes every row again.
    verify RUN
        Check every converted chunk again (row counts, sample games against the log).
    archive RUN --yes
        After every chunk is converted and verified and the run is over: games.jsonl and
        frames.jsonl.gz -> raw/ as .zst copies, checked byte for byte; the originals are kept
        unless --remove-originals is given too.
    game RUN ID
        Print one game (its log line and frames line, rebuilt) as JSON.
    status RUN
        Chunks converted, rows, sizes.

convert, verify, archive, game and status need the venv: .venv-store/bin/python -m shctrain.store ...
"""
import argparse
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
from ..paths import RUNS


def run_dir(name):
    if os.path.isdir(name):
        return os.path.abspath(name)
    p = os.path.join(RUNS, name)
    if not os.path.isdir(p):
        sys.exit(f"no run {name!r} (looked for {p})")
    return p


def main(argv=None):
    ap = argparse.ArgumentParser(prog="python3 -m shctrain.store", description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("command", choices=["convert", "index", "verify", "archive", "game", "status"])
    ap.add_argument("run")
    ap.add_argument("id", nargs="?", type=int)
    ap.add_argument("--watch", action="store_true")
    ap.add_argument("--final", action="store_true")
    ap.add_argument("--idle", type=float, default=900)
    ap.add_argument("--every", type=float, default=30)
    ap.add_argument("--chunk", type=int)
    ap.add_argument("--group", type=int, default=200, help="games per Parquet row group")
    ap.add_argument("--level", type=int, default=3, help="zstd level")
    ap.add_argument("--jobs", type=int, default=1, help="chunks converted at once (processes)")
    ap.add_argument("--sync", action="store_true")
    ap.add_argument("--rebuild", action="store_true")
    ap.add_argument("--yes", action="store_true")
    ap.add_argument("--remove-originals", action="store_true")
    a = ap.parse_args(argv)
    d = run_dir(a.run)
    if a.command == "index":
        from shctrain.store import index
        index.sync(d, rebuild=a.rebuild)
        return
    from shctrain.store import convert as C
    if a.command == "convert":
        kw = dict(chunk=a.chunk, group=a.group, level=a.level)
        if a.watch:
            C.watch(d, every=a.every, idle=a.idle, **kw)
        else:
            conv = C.Converter(d, **kw)
            done = conv.run_once(final=a.final, idle=a.idle, jobs=a.jobs)
            s = conv.stats
            print(f"{len(done)} chunks converted, {s['games']} games in {s['secs']:.1f} s"
                  + (f" ({s['games'] / s['secs']:.0f} games/s)" if s["secs"] else ""))
    elif a.command == "verify":
        st = C.load_state(os.path.join(d, "parquet"), None)
        bad = 0
        for c, info in sorted(st["chunks"].items(), key=lambda kv: int(kv[0])):
            p = C.verify_chunk(os.path.join(d, "parquet"), int(c), info, os.path.join(d, "games.jsonl"))
            print(f"chunk {c}: " + ("ok" if not p else "; ".join(p)))
            bad += bool(p)
        sys.exit(1 if bad else 0)
    elif a.command == "archive":
        from shctrain.store import archive
        archive.archive(d, yes=a.yes, remove=a.remove_originals)
    elif a.command == "game":
        from shctrain.store import api
        g = api.game(d, a.id)
        print(json.dumps({"source": g["source"], "line": g["line"], "frames": g["frames"]}))
    elif a.command == "status":
        st = C.load_state(os.path.join(d, "parquet"), None)
        print(f"chunk size {st['chunk']}, {len(st['chunks'])} chunks converted, last id in the log {st.get('last_id')}")
        for c, info in sorted(st["chunks"].items(), key=lambda kv: int(kv[0])):
            print(f"  chunk {c}: ids {info['first']}..{info['last']} ({'full' if info['full'] else 'partial'}), "
                  f"{info['games']} games, {info['with_frames']} with frames, {info['converted']}")


if __name__ == "__main__":
    main()
