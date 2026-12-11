# What the log says (offline study, 2026-12-09)

From `runs/train/econ2/games.jsonl`, the last 6,000 of 16,840 games. No games were played for this.

## How well a checkpoint predicts the end of the game

| tick | rank correlation of the score then with the final score | of the final top 10%, share already in the top 30% then |
|---|---|---|
| 2,400 | 0.67 | 96% |
| 4,800 | 0.81 | 97% |
| 9,600 | 0.84 | 97% |
| 12,000 | 0.86 | 99% |
| 16,800 | 0.94 | 99% |
| 21,600 | 0.99 | 100% |

A game's rank is largely settled early: stopping the bottom 70% at tick 4,800 would lose about 3%
of the games that end in the top tenth.

It is not worth doing now, though: playing the 24,000 ticks takes about 1.4 s of a game's 3 to 5 s;
the rest is setting the game up and talking to it through the manager. Stopping early would save
well under a second a game. The thing to cut is the set-up time, not the ticks.

The same numbers say a predictor of the final score from the plan alone (the research report's
step 3) is plausible: most of what decides a game is in its first fifth.
