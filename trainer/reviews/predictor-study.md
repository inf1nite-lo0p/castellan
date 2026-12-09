# Can a model pre-screen plans? (offline study, 2026-12-09)

Script: `attic/predictor_study.py` (run with `.venv-study/bin/python`; needs numpy, scikit-learn,
scipy, which the trainer itself does not use). No games were played. A gradient-boosting model was
trained on the first 15,972 logged games and tested on the 3,993 after them, as a pre-screen would
be used: it sees only the plan (how many of each building, where each first appears in its lane,
counts of tax / rations / market steps, where houses and woodcutters stand) and the parent's score.

| what is predicted | result on the later games |
|---|---|
| final score, from the plan alone | rank correlation 0.83 |
| final score, plan + parent's score | 0.84 |
| final score, parent's score alone | 0.71 |
| gain of a child over its parent | 0.57 |

The number that matters for the search is the last one. 12.2% of children beat their parent; of the
fifth of children the model liked best, 23.6% did. So a screen that makes five children and plays
the model's favourite would about double the share of games that improve on their parent.

Cautions:
- "Beat the parent" includes lucky games (the game is slightly noisy), and the model may partly
  be learning which parents were lucky.
- A screen narrows what gets tried. Part of each batch must stay unscreened, or the search only
  repeats what the model already believes.
- It should be tried as a side-by-side run against the present search, measured in new bests and
  new kinds of town per 1,000 games, not switched on blind.
