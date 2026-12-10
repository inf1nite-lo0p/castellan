"""His openings: the families his games fall into by what he builds first, how often he plays
each and how it scores. A measurement only: nothing here reaches the bot.

An opening is named by the kinds of building he placed most in the first OPENING ticks (the TOP
of them, whatever their order): "Apple Orchard + Hovel + Woodcutter". A game with no building by
then is "nothing built".

    python -m shctrain.openings RUN [--last N]      his openings over the run's last N games
A run writes one line a round to RUN/openings.jsonl (rl.Run), which the console reads."""
import collections, json, os, sys

OPENING = 3000      # ticks: an eighth of the game
TOP = 3


def opening(timed, names, until=OPENING, top=TOP):
    """The opening of one game. timed: [[tick, step]] (a game's "genome"."timed");
    names: building type -> name."""
    n = collections.Counter(names.get(st[1], str(st[1])) for t, st in timed if st[0] == "build" and t <= until)
    if not n:
        return "nothing built"
    return " + ".join(sorted(k for k, _ in sorted(n.items(), key=lambda kv: (-kv[1], kv[0]))[:top]))


def families(games, names, keep=8):
    """games: [{"score": [score, ...], "genome": {"timed": ...}}] -> the openings played, the most
    played first: [{"name", "n", "share", "mean", "best"}]; past `keep` they are one row "others"
    (with "kinds": how many)."""
    by = collections.defaultdict(list)
    for g in games:
        by[opening(g["genome"]["timed"], names)].append(float(g["score"][0]))
    rows = sorted(by.items(), key=lambda kv: (-len(kv[1]), kv[0]))
    row = lambda name, s, **more: {"name": name, "n": len(s), "share": round(len(s) / max(len(games), 1), 4),
                                   "mean": round(sum(s) / len(s), 2), "best": round(max(s), 2), **more}
    out = [row(k, s) for k, s in rows[:keep]]
    rest = [x for _, s in rows[keep:] for x in s]
    if rest:
        out.append(row("others", rest, kinds=len(rows) - keep))
    return out


def in_a_line(rows, most=4):
    return "; ".join(f"{r['name']} {r['share'] * 100:.0f}% (mean {r['mean']}, best {r['best']})" for r in rows[:most])


def main(argv):
    from . import rl
    run, last = argv[0], int(argv[argv.index("--last") + 1]) if "--last" in argv else 2048
    names = {t: v["name"] for t, v in rl.the_space().types.items()}
    games = [g for g in (json.loads(l) for l in open(os.path.join(rl.RUNS, run, "games.jsonl"))) if "id" in g][-last:]
    print(f"{run}: his openings over the last {len(games)} games (the {TOP} kinds built most by tick {OPENING})")
    for r in families(games, names, keep=12):
        print(f"  {r['share'] * 100:5.1f}%  {r['n']:5d} games  mean {r['mean']:6.2f}  best {r['best']:6.2f}  {r['name']}" + (f" ({r['kinds']} openings)" if "kinds" in r else ""))


if __name__ == "__main__":
    main(sys.argv[1:])
