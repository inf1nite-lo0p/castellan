"""Training the economy bot: a search over plans, played in real game windows.

    genome.py     what a plan is (a build order in lanes plus timed actions), how it changes
    space.py      what the bot may choose from: building types, sites, goods, levels (mechanics, no strategy)
    evaluator.py  plays plans in a pool of game windows, in parallel; scores, traces, replays
    search.py     the search: quality-diversity evolution over plans

The environment (evaluator) knows nothing about the search, and the search nothing about the game
beyond the space it is given: another method (a learned policy, another search) uses the same two.
"""
