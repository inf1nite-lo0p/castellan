# What it found on its own

Nobody told the agent any of this. It was given the game's rules as numbers (what is legal, what
things cost, what the town looks like now) and a score at the end. Everything below is from
econ8, mostly from one of its two best games (game 45,104: 5,782 gold, 390 people, score 109.15
against the human game's 106.23; its best is 109.24). The pictures are screenshots of that game replayed in the real
game; the labels were added afterwards.

## Where it started

![Four games from four stages of training](images/game/stages.jpg)

The same spot at the end of four games. In round 1 it presses buttons: shrines, gardens, a
dancing bear, a ducking stool, and four people in the whole town. By round 15 it has found the
delete button and is tearing down what it builds, stockpile included: 130 deletions in that game,
a score of 0.5. By round 106 it has wood, food and housing, and 218 people. Round 346 is the town
the rest of this page is about.

![Four habits through the run](images/econ8-habits.svg)

Four things it does, counted over all 47,000 games. None was taught and none is rewarded
directly; each line is the score at the end of the game slowly reaching back to the move that
caused it.

- **Deleting.** It rises to about 45 deletions a game, then drops to about 10 and stays there.
  (A bug in how deletions were carried out was also fixed early in this run, so not all of that
  fall is its own doing. That it has kept away from the button since is.)
- **Buying wood at the start.** Every building needs wood, and the starting stock is small. In
  the first rounds 2% of games bought wood in the first 75 seconds. From about round 60, every
  game does. In its best games it opens a marketplace and buys 500 wood ten seconds in.
- **Woodcutters and trees.** See below.
- **Taxing at the end.** See below. This one switched on late, around round 230.

## Woodcutters, then and now

![Woodcutters in round 1 and round 346](images/game/woodcutters.jpg)

On the left, round 1: two woodcutters' huts on bare sand, 41 tiles from the nearest tree, with
the game's own "no workers" sign on them. On the right, the same agent 345 rounds later: a row of
huts pressed against the palm grove, built in the first minute.

This is the slowest lesson of the four, and it is not finished. The first huts of a game stood a
median of 49 tiles from a tree at the start of training and 15 now, and the line is still
falling. Nothing tells it that distance matters. It sees how long each kind of worker spends
walking, and the score.

## The tax trick

![The same view at minutes 2, 5 and 10](images/game/growth.jpg)

Look at the scribe's book in the corner of each frame. The top number is popularity: **97, 99,
then 0**. Read alone, the 0 looks like a town in ruins. It is the opposite, and it is probably
the cleverest thing it has found.

The game's rule, measured in [`population.md`](../trainer/atlas/mechanics/population.md): new
peasants arrive only while popularity is above 50, and nobody leaves until it falls below 50.
The top tax level costs 24 popularity points a month and pays the most gold. So a town at
popularity 100 is sitting on a reserve: it can be taxed at the top rate for about two months
before the first peasant packs up, and a ten-minute game is only thirty months long.

What it does in this game:

| Game time | What it does | Gold | People |
|---|---|---|---|
| Minutes 0 to 8 | Low tax (level 4 of 11), popularity held at 97 to 99, so the town fills as fast as the game allows | 1,923 at minute 8 | 353 |
| Minutes 8.5 to 10 | Switches between the top tax (level 11, -24 a month) and level 9 (-16), with rations up and down, spending the popularity it saved | 5,782 at the end | 390 |

Two thirds of its final gold arrives in the last two minutes, and it ends with more people than
it had when it started squeezing. Popularity reaches 0 as the game ends, when it no longer
matters.

Many human players never find this. It did not have it for most of training either: in rounds
61 to 120 not one game ended on high taxes, and its round-106 town above finishes with popularity
94 and a third of the gold. The habit appears around round 230 and within thirty rounds is in
nearly every game (96% now).

It is also an honest example of what a score does. Ten minutes is the whole world to this agent,
so it burns the town's goodwill at the end. Give it a game that continues and this would be a
mistake, and it would have to learn something else.

## The finished town

![The town at the end](images/game/town.jpg)

A human town has a few of each building. This one has dozens of windmills and hunters' posts.
They are not there for flour or meat. Each is a cheap workplace, a workplace gives a peasant a
job, and the game sends new peasants only while there is room for them. The agent discovered
that **jobs are the cheapest way to hold a population**, and that it does not much matter what
the job is.

## Housing where nothing else can go

![Hovels on the plateau](images/game/plateau.jpg)

The map has a plateau cut off by cliffs. No worker can walk there, so a workplace there would
never be staffed. Housing needs no visitors. The agent was allowed to place two kinds of
building on high ground, and it filled the plateau with hovels, keeping the flat land by the
keep for buildings that need a road. The human game it is measured against did the same thing;
the agent was never shown that game.

## Food

![Apple orchards](images/game/orchards.jpg)

Apple orchards are its farms, and its granary is red with apples. The same game has one dairy
farm, nine bakeries and those dozens of mills, and not a single wheat farm: the mills grind
nothing. They are there for the jobs.

## The list

| What it does | Where it shows |
|---|---|
| Builds woodcutters' huts beside the trees | Then and now, above |
| Opens a market and buys wood in the first seconds | 2% of games at the start, every game now |
| Stopped tearing its own town down | 45 deletions a game at the worst, about 10 now |
| Puts an iron mine on the ore in nearly every game and sells the iron | Iron sells for more than any other raw good; a new human player finds the same thing |
| Gives extra rations and pays for them with taxes | Popularity 97 and 99 in the frames above |
| Fills the town with cheap workplaces to hold people | Mills, hunters' posts, ox tethers, and earlier in training water pots |
| Houses people on the cut-off plateau | Above |
| Saves popularity all game and spends it on top taxes at the end | The tax trick, above |
| Puts whole kinds of building to sleep and wakes them | Eight sleep moves in its best game |
| Leaves gaps between buildings when a spot gets crowded | It can pack buildings tightly or leave walking room, and switches ten times in its best game |

## Where it is still loose

It is not a finished player, and the same tools that show its discoveries show its gaps.

- **Its average is nine points under its best.** Its exams average about 100; its best game is
  109.
- **The last two minutes.** A blind search that made small random edits to its best game (drop
  a step, move one, change a tax level) took it from 109 to 114 in about 1,100 tries. Nearly all
  the gain was in the timing of taxes and rations near the end.
- **A habit that looked like a mistake and was not.** Its first granary always sits beside a
  second stone outcrop, blocking a second quarry. Moving the granary anywhere else, in 16 paired
  replays with identical luck, made the game worse every time, the best alternative by 4.6
  points. The habit that annoyed the humans watching was the right call.
- **One map.** Nothing here has been tested on another map or another start.

## How we know

Because the game repeats exactly from a seed and a list of moves, these are not impressions.
Any game can be replayed in the real game and watched, and a single decision can be changed
with everything else held the same, so that the difference in score belongs to that decision.
See [training.md](training.md) and reference [12] in [references.md](references.md).
