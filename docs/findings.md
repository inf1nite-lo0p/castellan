# What it found on its own

Nobody told the agent any of this. It was given the game's rules as numbers (what is legal, what
things cost, what the town looks like now) and a score at the end. Everything below is from
econ8, mostly from its best game so far (game 45,104: 5,782 gold, 390 people, score 109.2
against the human game's 106.2). The pictures are screenshots of that game replayed in the real
game; the labels were added afterwards.

## Ten minutes, three moments

![The same view at minutes 2, 5 and 10](images/game/growth.jpg)

Look at the scribe's book in the corner of each frame. The top number is popularity: **97, 99,
then 0**. It keeps the people as happy as possible for nine and a half minutes, because happy
towns grow, then raises taxes to the maximum in the last seconds, when nobody has time left to
leave. A human would call that cynical. It is exactly what the score rewards, and it found the
timing itself.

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
| Builds woodcutters' huts beside the trees | Wood is the only way to build anything else |
| Puts an iron mine on the ore in nearly every game and sells the iron | Iron sells for more than any other raw good; a new human player finds the same thing |
| Gives extra rations and pays for them with taxes | Popularity 97 and 99 in the frames above |
| Fills the town with cheap workplaces to hold people | Mills, hunters' posts, ox tethers, and earlier in training water pots |
| Houses people on the cut-off plateau | Above |
| Squeezes taxes at the very end | Popularity 0 on the last tick, above |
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
