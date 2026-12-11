# The data folder

Run data is not in the repository. It lives in the folder named by `SHC_DATA` in `local.env`
(`tools/setup.sh --data FOLDER` creates it).

```
DATA/
  runs/
    train/          one folder per training run, with its log beside it
      NAME/
      NAME.log
    human/          games played by a person: recordings and the plans made from them
    bot/            benchmark records (bench.py), which the console lists
    research/       notes and one-off analysis scripts
```

## Inside a run

| | |
|---|---|
| `settings.json` | The run's settings, and how its score is counted (the console reads this) |
| `spec.json` | The exact lists of inputs and moves the network was built for |
| `net.pt`, `net-best.pt` | The networks now, and at the best exam so far |
| `weights.bin` | `net.pt` in the form the bridge loads |
| `checkpoints/` | A copy of the network every few rounds |
| `keep/` | Copies made by hand before a change, and the files of older set-ups |
| `games.jsonl` | One line a game: seed, actions on their ticks, score. Enough to replay any game. Never rewritten |
| `rounds.jsonl`, `exams.jsonl` | One line a round, one line an exam: what the charts are drawn from |
| `openings.jsonl`, `greedy.jsonl`, `drift.jsonl`, `taxed.jsonl`, `moodsteps.jsonl` | Further per-round figures |
| `now.json`, `safety.json` | What the trainer is doing right now; the safety net's state |
| `rec/`, `exam/` | One record file a game: the inputs, legal moves and chosen move at every decision. By far the largest part |
| `frames.jsonl.gz` | The town at checkpoints of every game, for the charts |

A run of about 47,000 games is roughly 100 GB, nearly all of it `rec/`. The part needed to
replay every game and reload the network (`games.jsonl`, the settings, the networks) is about
2 GB.

The older plan search (econ2 to econ4) keeps a different, smaller set of files; see
[plan-search-store.md](plan-search-store.md).
