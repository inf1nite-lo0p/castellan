"""The tables: names, columns and types. Standard library only (the converter maps the type
names to Arrow types).

Adding a table that the agent sends as rows (a list of lists) at each checkpoint, or once a game,
is one entry in ROW_TABLES: its place in the log and its columns in the agent's order. Until it
has an entry, such data is not lost: it goes to the `extra` table as JSON (see docs/data.md).
A row longer than its spec keeps the rest in `more_json`; a value of the wrong type keeps the
whole row in `raw_json`. Adding columns at the end of a spec needs no migration: older chunk
files lack them and read as NULL (the readers union columns by name).
"""

FORMAT = 2                  # the converter's output format; a chunk of another format is redone
CHUNK = 10_000              # games per chunk file (per run; kept in the run's state file)

# Type names: i32, i64, f64, str, bool, json (a JSON text), list<str>, list<i32>, map<str,i32>, and for
# row tables' values "any" (any JSON value, stored as its JSON text).

# Tables whose source is a list of rows. src and path: where the rows are in a game's frames line:
#   "frame": frames[tick][path...]     keys (run, id, tick, seq)
#   "check": checks[tick][path...]     keys (run, id, tick, seq)
#   "line":  line[path...]             keys (run, id, seq)
# (path defaults to [key]. When the path goes into a dict, the rest of that dict is kept in `extra`
# with the paths taken out, and put back together when a game is rebuilt.)
# Every one also has: width (the row's length in the log), more_json (values past the spec's
# columns), raw_json (the whole row, when it is not a list or a value does not fit its type).
ROW_TABLES = {
    # works.rs `json`: what each building's workers did so far this game.
    "works": dict(src="frame", key="works", cols=[
        ("kind", "i32"), ("x", "i32"), ("y", "i32"), ("good", "str"), ("delivered", "i32"), ("trips", "i32"),
        ("first", "i32"), ("last", "i32"), ("input", "str"), ("taken", "i32"), ("looks", "i32"),
        ("walking", "i32"), ("waiting", "i32"), ("tiles", "i32")]),
    # building.rs `json`: each building with a job, as a player sees it by clicking on it.
    "detail": dict(src="frame", key="detail", cols=[
        ("kind", "i32"), ("x", "i32"), ("y", "i32"), ("workers", "i32"), ("missing", "i32"), ("working", "i32"),
        ("progress", "i32"), ("asleep", "i32"), ("waiting", "i32"), ("drink", "i32"), ("crop", "i32"),
        ("phase", "i32"), ("delivered", "i32"), ("trips", "i32"), ("held", "map<str,i32>")]),
    # works.rs `workers_json`: every unit of the player at the checkpoint.
    "workers": dict(src="frame", key="workers", cols=[
        ("unit", "i32"), ("kind", "i32"), ("x", "i32"), ("y", "i32"), ("to_x", "i32"), ("to_y", "i32"),
        ("target_kind", "i32"), ("target_x", "i32"), ("target_y", "i32"), ("hand", "i32"), ("step", "i32"),
        ("moving", "i32"), ("work_kind", "i32"), ("work_x", "i32"), ("work_y", "i32"),
        ("before_x", "i32"), ("before_y", "i32")]),
    # works.rs `legs_json`: how the looks at each building's workers split.
    "legs": dict(src="frame", key="legs", cols=[
        ("kind", "i32"), ("x", "i32"), ("y", "i32"), ("looks", "i32"), ("walking", "i32"), ("loaded", "i32"),
        ("waiting", "i32"), ("at_store", "i32"), ("tiles", "i32")]),
    # evaluator.Result._town "idle": buildings of ours with a job and not all their workers.
    "idle": dict(src="check", key="idle", cols=[("kind", "i32"), ("x", "i32"), ("y", "i32")]),
    # evaluator.Result.trace: every step the plan ran, with its tick.
    "trace": dict(src="line", key="trace", cols=[
        ("tick", "i32"), ("cmd", "str"), ("ok", "bool"), ("lane", "i32"), ("error", "str")],
        derived=[("verb", "str")]),
    # prints.rs: fingerprints of the game's state every 200 ticks.
    "prints": dict(src="line", key="prints", cols=[
        ("tick", "i32"), ("goods", "str"), ("buildings", "str"), ("units", "str"), ("raw", "str")]),
    # evaluator.Result.whys: why each refused step was refused (the agent's "why" object, as JSON).
    "whys": dict(src="line", key="whys", cols=[("tick", "i32"), ("cmd", "str"), ("why", "any")]),
    # evaluator.Result.saws: what each wait and rule saw when its turn came, and the least and most while it held.
    "saws": dict(src="line", key="saws", cols=[
        ("tick", "i32"), ("cmd", "str"), ("lane", "i32"), ("rule", "i32"), ("saw", "f64"), ("first", "f64"),
        ("min", "f64"), ("max", "f64")]),
    # Once a game (frames line "once", from the snapshot at tick 24,000).
    # people.rs timeline_json: each building the plan placed, the tick of each stage (0: not yet).
    "timeline": dict(src="line", path=["once", "timeline", "rows"], cols=[
        ("type", "i32"), ("kind", "i32"), ("x", "i32"), ("y", "i32"), ("ordered", "i32"), ("placed", "i32"),
        ("stands", "i32"), ("assigned", "i32"), ("arrived", "i32"), ("delivered", "i32"), ("gone", "i32")]),
    # events.rs json "log": the map's events that ran.
    "events": dict(src="line", path=["once", "events", "log"], cols=[
        ("tick", "i32"), ("event", "i32"), ("action", "i32"), ("trigger", "i32"), ("month", "i32"), ("year", "i32")]),
    # events.rs json "list": the map's scripted events.
    "event_list": dict(src="line", path=["once", "events", "list"], cols=[
        ("month", "i32"), ("year", "i32"), ("trigger", "i32"), ("action", "i32"), ("done", "i32")]),
    # econ.rs prices_json: the market's prices for 5 of a good.
    "prices": dict(src="line", path=["once", "prices"], cols=[
        ("good", "i32"), ("name", "str"), ("buy", "i32"), ("sell", "i32")]),
    # econ.rs taxes_json: each tax level's popularity points a month and gold a month per 10 people.
    "taxes": dict(src="line", path=["once", "taxes", "levels"], cols=[("level", "i32"), ("popularity", "f64"), ("gold", "f64")]),
    # nature.rs traffic_json: looks that found one of the player's units walking on each tile (sparse).
    "traffic": dict(src="line", path=["once", "traffic", "rows"], cols=[("x", "i32"), ("y", "i32"), ("looks", "i32")]),
    # At each checkpoint (frames[tick]):
    # nature.rs json "series": trees and wild animals every 200 ticks so far.
    "nature_series": dict(src="frame", path=["nature", "series"], cols=[
        ("at_tick", "i32"), ("trees_standing", "i32"), ("trees_being_cut", "i32"), ("trees_felled", "i32"),
        ("animals", "i32")]),
    # nature.rs json "huts": each woodcutter's hut, its nearest standing tree and the trees around it.
    "nature_huts": dict(src="frame", path=["nature", "huts"], cols=[
        ("hut_x", "i32"), ("hut_y", "i32"), ("nearest_tree", "i32"), ("trees_10", "i32"), ("trees_20", "i32"),
        ("trees_40", "i32")]),
    # nature.rs json "animal_list": every unit of no player.
    "animals": dict(src="frame", path=["nature", "animal_list"], cols=[
        ("unit", "i32"), ("kind", "i32"), ("x", "i32"), ("y", "i32"), ("home_kind", "i32")]),
    # nature.rs json "animal_kinds": wild animals by kind.
    "animal_kinds": dict(src="frame", path=["nature", "animal_kinds"], cols=[
        ("kind", "i32"), ("count", "i32"), ("mean_x", "i32"), ("mean_y", "i32")]),
    # econ.rs json "months": the popularity report at each month start so far (MONTH_COLUMNS).
    "months": dict(src="frame", path=["economy", "months"], cols=[
        ("month_tick", "i32"), ("people", "i32"), ("popularity", "i32"), ("eaten", "i32"), ("ale_to_inns", "i32"),
        ("drink_used", "i32"), ("tax", "i32"), ("idle", "i32"), ("ale_coverage", "f64"), ("food", "i32"),
        ("tax_pts", "i32"), ("crowding", "i32"), ("fear", "i32"), ("religion", "i32"), ("ale_pts", "i32"),
        ("total", "i32")]),
    # people.rs inns_json: each inn's drink now, used and carried in so far (1/160 ale).
    "inns": dict(src="frame", path=["economy", "inns"], cols=[
        ("x", "i32"), ("y", "i32"), ("drink", "i32"), ("drink_used", "i32"), ("drink_in", "i32")]),
    # people.rs campfire_json "open": buildings with open jobs.
    "campfire_open": dict(src="frame", path=["campfire", "open"], cols=[
        ("kind", "i32"), ("x", "i32"), ("y", "i32"), ("open_jobs", "i32"), ("oldest_open", "i32")]),
    # people.rs campfire_json "histogram": how long peasants waited at the campfire.
    "campfire_waits": dict(src="frame", path=["campfire", "histogram"], cols=[("upper_edge", "i32"), ("count", "i32")]),
    # people.rs things_json "buildings": per building, how its workers' looks went to good and bad things.
    "things": dict(src="frame", path=["things", "buildings"], cols=[
        ("kind", "i32"), ("x", "i32"), ("y", "i32"), ("looks", "i32"), ("going_good", "i32"), ("at_good", "i32"),
        ("going_bad", "i32"), ("at_bad", "i32"), ("breaks", "i32"), ("break_ticks", "i32")]),
    # people.rs things_json "visits": which thing each building's workers visited.
    "thing_visits": dict(src="frame", path=["things", "visits"], cols=[
        ("work_kind", "i32"), ("x", "i32"), ("y", "i32"), ("thing_kind", "i32"), ("thing_x", "i32"),
        ("thing_y", "i32"), ("looks", "i32"), ("breaks", "i32")]),
}
for _name, _spec in ROW_TABLES.items():
    _spec.setdefault("path", [_spec.get("key", _name)])


def scope(src):
    """{top key: [(table, path)]} of the row tables found in one kind of place."""
    out = {}
    for name, spec in ROW_TABLES.items():
        if spec["src"] == src:
            out.setdefault(spec["path"][0], []).append((name, spec["path"]))
    return out

GAME_KEYS = ["id", "parent", "ops", "key", "score", "cell", "summary", "refused", "genome", "t",
             "diag", "arms", "twice", "win", "ran"]

GAMES = [
    ("run", "str"), ("id", "i64"), ("chunk", "i32"), ("parent", "i64"), ("key", "str"),
    ("score", "f64"), ("gold", "i32"), ("people", "i32"), ("peak", "i32"),
    ("cell", "list<i32>"), ("ops", "list<str>"), ("n_ops", "i32"), ("t", "f64"), ("twice", "bool"),
    ("failed", "i32"), ("steps", "i32"), ("secs", "f64"), ("pid", "i32"), ("kinds", "i32"), ("goods", "i32"),
    ("refused_n", "i32"), ("has_frames", "bool"), ("log_off", "i64"), ("log_len", "i32"),
    ("score_json", "json"), ("summary_json", "json"), ("refused_json", "json"), ("genome_json", "json"),
    ("diag_json", "json"), ("arms_json", "json"), ("win_json", "json"), ("ran_json", "json"),
    ("extra_json", "json"), ("missing_keys", "list<str>"), ("frames_layout", "json"),
]

POPULARITY = ["food", "tax", "crowding", "fear", "religion", "ale"]
CHECK_KEYS = ["gold", "people", "housing", "stock", "idle", "ledger", "work_speed", "popularity"]
CHECKS = [
    ("run", "str"), ("id", "i64"), ("tick", "i32"), ("src", "str"),
    ("gold", "i32"), ("people", "i32"), ("housing", "i32"), ("work_speed", "i32"),
] + [("pop_" + k, "i32") for k in POPULARITY] + [
    ("n_idle", "i32"), ("missing_keys", "list<str>"), ("extra_json", "json"),
]

LEDGER_COLS = ["start", "made", "bought", "sold", "built", "used", "refunded"]
LEDGER = [("run", "str"), ("id", "i64"), ("tick", "i32"), ("good", "str"), ("stock", "i32"),
          ("in_ledger", "bool")] + [(c, "i32") for c in LEDGER_COLS] + [("extra_json", "json")]

STEPS = [("run", "str"), ("id", "i64"), ("part", "str"), ("idx", "i32"), ("pos", "i32"), ("tick", "i32"),
         ("op", "str"), ("type", "i32"), ("x", "i32"), ("y", "i32"), ("what", "str"), ("n", "i32"),
         ("mode", "str"), ("every", "i32"), ("times", "i32"), ("step_json", "json")]

EXTRA = [("run", "str"), ("id", "i64"), ("tick", "i32"), ("src", "str"), ("key", "str"), ("json", "json"),
         ("taken", "list<str>")]

# Per-run tables, written whole from the run's small files at every pass.
RECHECKS = [("run", "str"), ("after", "i64"), ("of", "i64"), ("score", "f64"), ("gold", "i32"),
            ("people", "i32"), ("cell", "list<i32>"), ("was_json", "json"), ("score_json", "json"),
            ("summary_json", "json"), ("win_json", "json"), ("extra_json", "json")]
MILESTONES = [("run", "str"), ("id", "i64"), ("why", "list<str>"), ("score", "f64"), ("gold", "i32"),
              ("people", "i32"), ("peak", "i32"), ("replay", "str"), ("extra_json", "json")]
RUN_FILES = [("run", "str"), ("name", "str"), ("bytes", "i64"), ("sha256", "str"), ("content", "str")]


def row_columns(name):
    """All columns of a row table, in file order."""
    spec = ROW_TABLES[name]
    keys = [("run", "str"), ("id", "i64")] + ([] if spec["src"] == "line" else [("tick", "i32")]) + [("seq", "i32")]
    cols = keys + spec["cols"] + spec.get("derived", []) + [("width", "i32"), ("more_json", "json"), ("raw_json", "json")]
    names = [c for c, _ in cols]
    if len(set(names)) != len(names):
        raise ValueError(f"table {name}: a column name is used twice (the keys are {[c for c, _ in keys]})")
    return cols


def columns(name):
    if name in ROW_TABLES:
        return row_columns(name)
    return {"games": GAMES, "checks": CHECKS, "ledger": LEDGER, "steps": STEPS, "extra": EXTRA,
            "rechecks": RECHECKS, "milestones": MILESTONES, "run_files": RUN_FILES}[name]


CHUNK_TABLES = ["games", "checks", "ledger", "steps", "extra"] + list(ROW_TABLES)
RUN_TABLES = ["rechecks", "milestones", "run_files"]
ALL_TABLES = CHUNK_TABLES + RUN_TABLES
