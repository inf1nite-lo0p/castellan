# History

How the project got here, and what each stage taught.

## The mouse bot

The first version played like a person: it moved a real cursor and read the screen. Digits
were recognised from screenshots, buildings were placed by clicking and checking that the
picture changed. It could run a scripted town for a couple of game years. It was slow, the
cursor drifted, and everything it knew about the town came through a keyhole. It is kept in
`legacy/mouse-bot/`.

## The bridge

The game has no API, so one was made: a DLL inside the game that reads its memory and queues
its own commands (`bridge/`). The decisive property turned out to be determinism. Once a game
could be repeated exactly from a seed and a list of actions on ticks, a game became a small
file, a benchmark became possible, and so did running thousands of games at many times normal
speed.

## econ1 to econ4: searching for a plan

The first learners did not look at the town at all. A "plan" was a fixed list of timed actions,
and an evolutionary search changed plans at random and kept the better ones, spread over a grid
of different town styles so it would not all converge on one.

- **econ2** ran 59,587 games. Its best plan scored 52 against the human game's 100 on the
  gold-and-people score of the time. Progress flattened: a plan cannot react, so every change
  risks breaking the timing of everything after it.
- **econ3** and **econ4** tried building the town forward a stretch at a time, and using each
  game's own readouts to aim changes. Neither passed econ2.

The lesson: more games were not the answer. The method was the limit.

## econ5: a network that looks at the town

A small network that sees the town and picks the next move, trained with PPO. It began by
imitating the plan search's own games, then learned by playing.

It collapsed repeatedly at first. The fixes are still in use: hide moves the game would refuse,
limit how far one update may move, keep the best network and return to it. After that it held
an average of 53, and its average game was better than the best plan econ2 ever found. Then it
flattened too. It made no use of the market, and raising its curiosity made it worse.

## econ6 and econ7: looking for the right goal

- **econ6** changed the goal to an army: the soldiers the town could afford at the end. It was
  too indirect and was stopped early. The tree of move kinds dates from here.
- **econ7** tried people alone as the goal. It was replaced within a day.

## econ8: wealth and people, a fresh start

Everything learned so far, applied at once and from a random start:

- the score became wealth x people, counting goods in store;
- the inputs grew from about 700 to 1,004, the moves to 768, including sleep, workshop
  choices, and control over how buildings are placed;
- moods and, later, practice games for exploration;
- exams on fixed seeds as the measure.

Among the things it found unprompted:
woodcutters beside the trees, apple farms on the oasis, iron mined and sold, extra rations
funded by taxes, cheap workplaces to hold more people. After about 47,000 games its exams
average about 100 and its best game scores 109.2 against the human game's 106.2.

![Score per training round](images/econ8-learning-curve.svg)

What it found, with screenshots: [findings.md](findings.md).

## What is next

Its average is still nine points under its own best, and tests of its habits say the looseness
is in the late game. Ideas being weighed: starting some games from the middle of its own past
games, scoring shortened games with its own prediction of the end, and learning from searched
improvements of its own games. After the economy: soldiers, walls, and an opponent.
