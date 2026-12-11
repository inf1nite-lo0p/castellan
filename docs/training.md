# Training

How the agent learns, what it is given, and what keeps a long run from falling apart. The
figures are those of the current run, econ8.

![One training round](images/training-loop.svg)

## The task

Ten game minutes (24,000 ticks, the skirmish's no-rush period) on one map, starting from the
game's standard deathmatch goods. Economy only. At the end:

```
score = sqrt( wealth / 13,017  x  people / 300 ) x 100
wealth = gold + the goods in store at the game's own selling prices
```

13,017 gold and 300 people are the round figures of one good human game, which scores 106.2 on
this rule. The square root of a product means neither gold nor people can be traded away for
the other: a rich empty town and a crowded poor one both score badly.

Earlier runs used gold and people only. Goods were added because a town that turns wood into
bows has made something, and a score that ignores it teaches the agent to sell everything on
the last tick.

## The rule: mechanics, no strategy

The agent is given what the game shows a player or enforces on one, and nothing about what is
wise.

- Allowed: which moves are legal right now; what a building costs; that a quarry must stand on
  stone; how far workers of each kind are walking; what the scribe's book says about popularity.
- Not allowed: an order to build in; a bonus for any building, good or habit; removing a move
  because it is usually a mistake; correcting a bad habit by hand; training on a person's game.

The human game is a yardstick and one style among many. The agent is never steered toward it.

## What it sees: 1,004 inputs

Read inside the game at each decision (`bridge/shc-agent/src/policy/`):

- **The town's accounts:** gold, people, housing, popularity and each of its causes, tax and
  ration settings, time left.
- **Goods:** per good, the stock, what was made, used, bought, sold and lost, what is on its way.
- **Buildings, per kind:** how many, how many staffed, asleep, waiting for a worker; how long
  since the last delivery; how far its workers walk.
- **Ground:** free space near each of a dozen landmarks (the keep, the stockpile, trees, stone,
  iron, the last building), and what lies under a site (stone, iron, fertile ground).
- **Money flows:** what each tax level has brought in.

Inputs are scaled to a common range before the network sees them, with the scale learned from
the games themselves.

## What it can do: 768 moves

Every 50 ticks (480 decisions a game) it picks one:

| Kind | Count | |
|---|---|---|
| Build | 374 | a building type near a landmark; the game picks the nearest tile it allows |
| Market | 200 | buy or sell a good, in several lot sizes |
| Delete | 93 | remove a building of a kind |
| Sleep | 66 | put every building of a kind to sleep, or wake them |
| Tax, rations | 17 | the game's own levels |
| Workshop choice | 6 | what a workshop makes |
| Placement | 11 | which side of a landmark, how much gap between buildings, how far to reach |
| Nothing | 1 | |

Moves that are impossible at this moment (no gold, no marketplace, nothing to delete) are hidden
before the choice, so it never wastes a decision on a move the game would refuse.

The list is made from the game itself (`trainer/shctrain/build_space.py`): every building type
the game will place, every good it trades.

## The learner

PPO with two small networks, each one hidden layer of 256 units: one chooses, one predicts the
final score from the current town.

| Setting | Value | |
|---|---|---|
| Games a round | 128, plus 13 practice games | |
| Learning rate | 1e-5 (chooser), 3e-4 (predictor) | |
| Limit on each update | KL 0.01 | the step is halved until the new network is this close to the old |
| Entropy bonus | 0.007 | keeps choices from hardening too early |
| Discount of credit over time | lambda 0.99 | |
| Reward | the growth of the score through the game | so credit arrives near the move that earned it |

The choice is made in steps down a tree (kind of move, then a group, then the move), so what is
learned about "selling" is shared by every sell move.

## What keeps a long run healthy

Each of these was added after a specific failure.

- **Exams.** Every 4th round, 64 games on fixed seeds with no exploration aids. Round averages
  move with luck and with whatever is being tried; the exam is the figure progress is judged by.
- **The safety net.** The best network so far is kept. If the round average falls far below it
  and stays there, training returns to it. An early run collapsed from 28 to 6 in four rounds
  and took thousands of games to climb back.
- **Small steps.** The KL limit above. Most collapses began with one update that moved too far.
- **Moods.** A quarter of the games are played with a random lean for that whole game (keener on
  some kinds of move, less keen on others). Single random moves never add up to trying a whole
  different way of playing; a lean held for a game does.
- **Practice games.** Thirteen games a round replay one of the agent's own games exactly up to
  a random decision, force a different legal move there, and let it play on. It learns only from
  the decisions after the forced one. This puts it in towns it would never have reached.
- **Hidden impossible moves.** See above. Before this, a third of some rounds' decisions were
  refused by the game and taught nothing.

## Tried and dropped

| Idea | What happened |
|---|---|
| A stronger curiosity bonus for unseen towns | More novelty, lower exam score; it explored into worse play |
| An army as the goal (soldiers affordable at the end) | Learning was very poor and the run was stopped early |
| People alone as the goal | A town can hold people it cannot pay for or keep; replaced by wealth x people |
| Small pictures of the ground around each landmark | 4,885 inputs and rounds several times slower; trimmed back to 1,004 |
| Starting a new run from the previous champion | It kept the champion's habits, including making no use of the market; later runs start fresh |

## What tests of its habits have shown

Because games repeat exactly, a habit can be tested: replay the same game with one decision
changed and the same dice afterwards, and compare.

- Its first granary always goes near a second stone outcrop, which blocks a second quarry. In 16
  paired games, every other site for the granary scored worse, the best by 4.6 points.
- Moving any single building to another landmark, over 889 paired replays: no site was reliably
  better than its own choice.
- A blind search making small random edits to its best game (drop a step, shift it, change a tax
  level) raised it from 109 to 114 in about 1,100 tries, nearly all from the timing of tax and
  rations in the last fifth of the game. So the opening is sound and the late game is loose.

## Where the limit is

Every training game is a real game process, one per CPU core. On the eight fast cores of one
desktop CPU a round of 141 games takes a few minutes, so a run of tens of thousands of games
takes days. The method, not the hardware, is where most of the remaining gain is expected:
the agent's average is about nine points below its own best game.
