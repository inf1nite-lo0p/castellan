# Trainer

Plays games in real game windows and learns from them. See
[docs/training.md](../docs/training.md) for the method and
[docs/getting-started.md](../docs/getting-started.md) for running it.

| Path | What it is |
|---|---|
| `shctrain/rl.py` | The learning run: play a round, learn, repeat (`python3 -m shctrain.rl play NAME --pids ...`) |
| `shctrain/learn.py` | PPO, the value network, moods, the safety net's arithmetic |
| `shctrain/policy_io.py`, `policy_play.py` | The files exchanged with the bridge's policy mode, and playing a game with it |
| `shctrain/branch.py` | Practice games: a game replayed with one decision changed |
| `shctrain/space.py`, `build_space.py`, `add_*.py` | What the agent may choose from, made from the game itself |
| `shctrain/evaluator.py` | Playing plans in several game windows at once |
| `shctrain/search.py`, `genome.py`, `mutate.py`, `staged.py`, `store/` | The older plan search (econ2 to econ4) and its data store |
| `shctrain/openings.py`, `why.py`, `diagnose.py` | Reading what a run's games did |
| `shcbot/` | `man.py` (client for the game manager), `agent.py`, `local.py` (this PC's settings) |
| `bench.py`, `play.py`, `record.py`, `human_plan.py`, `replay.py`, `play_replay.py` | The benchmark's referee, and recording and replaying a person's game |
| `mech/`, `atlas/mechanics/` | Scripts that measured the game's rules, and what they found |
| `presets/` | Skirmish settings (map, lords, starting goods) as the game stores them |
| `tests/` | Unit tests: `python3 -m unittest discover -s tests -t .` |

Dependencies: `pip install -r requirements.txt` (PyTorch, NumPy). The data folder is `SHC_DATA`
in the repository's `local.env`.
