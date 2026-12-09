"""The search's data kept for good: raw logs -> Parquet tables, a SQLite index, a reading API.

    python3 -m shctrain.store convert RUN [--watch]     # logs -> runs/train/RUN/parquet/ (needs .venv-store)
    python3 -m shctrain.store index RUN --rebuild       # runs/train/RUN/index.sqlite from the log

docs/data.md describes every table and column.

Importing this package costs nothing and needs only the standard library: the search imports
`shctrain.store.index` from `record`. The reading API (pyarrow, duckdb) loads on first use:

    from shctrain import store
    store.games("econ2", where="people >= 100")         # pandas
    store.game("econ2", 1234)                           # everything of one game
    store.table("works", run="econ3", where="tick = 24000")
    store.lineage("econ2", 1234)
    for s in store.samples("econ3"): ...                # (state, actions, next state)
"""

_API = ("connect", "table", "games", "game", "lineage", "children", "samples", "runs", "index_db", "sql")


def __getattr__(name):
    if name in _API:
        from shctrain.store import api
        return getattr(api, name)
    raise AttributeError(name)
