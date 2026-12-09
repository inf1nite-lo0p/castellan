"""Turn a recorded human game (record.py) into a replay plan for the agent.

    python3 human_plan.py runs/human-1.jsonl runs/human-1-plan.json [--until TICK]

Commands about one building (29 delete, 33 production choice) name its record number and
stamp. Record numbers are shared by every player, so in a replay with another opponent the
same building gets another number. Those become `commandat KIND X Y ID ...`: the agent looks
up the local player's building of that kind at that tile when it runs, and fills in its record
and stamp. The recording's building lists (every 5 s) give each record's kind and tile.

Ticks: the recording has the game's month about twice a second, not its tick. A command gets
the tick of the month it was issued in, interpolated by real time between month changes
(tick = months since July 1181 x 800).
"""
import argparse
import bisect
import json

SKIP = {12, 117,    # the multiplayer sync check and network text: not the simulation
        39, 94}     # sent in pairs with a large id and a hash: not a player action (unknown)
BY_BUILDING = {29, 33}  # params [record, x, stamp]
TAX = 34                # params [level 0..=11, ?]


def last_session(lines):
    """The recording appends; its last session starts where the time goes back."""
    starts = [i for i in range(1, len(lines)) if lines[i]["t"] < lines[i - 1]["t"]]
    return lines[starts[-1]:] if starts else lines


def month_clock(lines):
    """(times, ticks) at each month change, for interpolating a command's tick."""
    times, ticks, last = [], [], None
    for l in lines:
        st = l.get("state")
        if not st or not st.get("ok") or not st.get("year"):
            continue
        tick = (st["year"] * 12 + st["month"] - 14178) * 800
        if tick != last:
            times.append(l["t"])
            ticks.append(tick)
            last = tick
    return times, ticks


def tick_at(clock, t):
    return max(1, _tick_at(clock, t))


def _tick_at(clock, t):
    times, ticks = clock
    i = bisect.bisect_right(times, t) - 1
    if i < 0:
        # Before the first month change the game already ran (the recorder saw the year late):
        # go back at the first month's pace.
        rate = (ticks[1] - ticks[0]) / (times[1] - times[0])
        return max(1, ticks[0] + int((t - times[0]) * rate))
    if i + 1 < len(times):
        frac = (t - times[i]) / (times[i + 1] - times[i])
        return ticks[i] + int(frac * (ticks[i + 1] - ticks[i]))
    return ticks[i]


def where(snaps, record, t):
    """Kind and tile of `record` at time `t`: the last building list before `t` that has it,
    else the first after (a building issued a command right after it was placed)."""
    i = bisect.bisect_right([s[0] for s in snaps], t)
    for _, blds in list(reversed(snaps[:i])) + snaps[i:]:
        b = blds.get(record)
        if b:
            return b["kind"], b["x"], b["y"]
    return None


def raw(step):
    """A plan step's command as the recording had it (`commandat` back to `command`)."""
    w = step["cmd"].split()
    if w[0] == "tax":
        return f"command {TAX} {w[1]}"
    return " ".join(["command"] + w[4:]) if w[0] == "commandat" else step["cmd"]


def keep_ticks(plan, old):
    """Give the commands an earlier plan also has (in the same order) that plan's ticks, and
    shift the rest by the offset at the last match."""
    j, shift, kept = 0, 0, 0
    for step in plan:
        k = j
        while k < len(old) and raw(old[k]).split()[:3] != raw(step).split()[:3] or (
                k < len(old) and not raw(step).startswith(f"command {TAX} ") and raw(old[k]) != raw(step)):
            k += 1
        if k < len(old):
            shift = old[k]["tick"] - step["tick"]
            step["tick"], j, kept = old[k]["tick"], k + 1, kept + 1
        else:
            step["tick"] += shift
    return kept


def build(lines, until=None):
    lines = last_session(lines)
    clock = month_clock(lines)
    snaps = [(l["t"], {b["id"]: b for b in l["buildings"] if b["owner"] == 1})
             for l in lines if l.get("buildings")]
    # The game starts with the player's first build command (the lobby's commands come first).
    cmds = [(l["t"], c) for l in lines for c in l.get("commands", []) if c["id"] not in SKIP]
    first = next(i for i, (_, c) in enumerate(cmds) if c["id"] in (15, 28))
    plan, missing = [], []
    for t, c in cmds[first:]:
        tick = tick_at(clock, t)
        if until is not None and tick > until:
            break
        p = c["params"]
        if c["id"] in BY_BUILDING:
            at = where(snaps, p[0], t)
            if at is None:
                missing.append((t, c))
                continue
            kind, x, y = at
            cmd = f"commandat {kind} {x} {y} {c['id']} " + " ".join(map(str, p))
        elif c["id"] == TAX:
            # The tax slider's command does not take offline; the agent's `tax` does the same.
            cmd = f"tax {p[0]}"
        else:
            cmd = f"command {c['id']} " + " ".join(map(str, p))
        plan.append({"tick": tick, "cmd": cmd})
    return plan, missing


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("recording")
    ap.add_argument("out")
    ap.add_argument("--until", type=int)
    ap.add_argument("--keep-ticks", help="an earlier plan of the same recording: keep its ticks")
    a = ap.parse_args()
    lines = [json.loads(l) for l in open(a.recording)]
    plan, missing = build(lines, None if a.keep_ticks else a.until)
    if a.keep_ticks:
        print("kept ticks of", keep_ticks(plan, json.load(open(a.keep_ticks))), "commands")
        plan = [s for s in plan if a.until is None or s["tick"] <= a.until]
    json.dump(plan, open(a.out, "w"), indent=1)
    ats = sum(s["cmd"].startswith("commandat") for s in plan)
    print(f"{len(plan)} commands ({ats} by building position), ticks {plan[0]['tick']}..{plan[-1]['tick']}")
    for t, c in missing:
        print("  no building for", c, "at", t)


if __name__ == "__main__":
    main()
