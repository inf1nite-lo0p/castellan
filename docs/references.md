# References

The methods this project uses, where they come from, and what was changed. Nothing here was
invented from nothing: the work was in fitting known pieces to a game that has no simulator.

Numbers in square brackets are used across the docs.

## Learning algorithm

**[1] Proximal Policy Optimization.**
J. Schulman, F. Wolski, P. Dhariwal, A. Radford, O. Klimov. *Proximal Policy Optimization
Algorithms.* 2017. [arXiv:1707.06347](https://arxiv.org/abs/1707.06347) ·
[pdf](https://arxiv.org/pdf/1707.06347)
*Used for:* the policy update (clipped surrogate objective, several passes over each round).
*Changed:* the clip alone did not prevent collapses here, so a hard limit on the KL distance is
checked after every gradient step (see [2]).

**[2] Trust Region Policy Optimization.**
J. Schulman, S. Levine, P. Moritz, M. Jordan, P. Abbeel. *Trust Region Policy Optimization.*
ICML 2015. [arXiv:1502.05477](https://arxiv.org/abs/1502.05477) ·
[pdf](https://arxiv.org/pdf/1502.05477)
*Used for:* the idea that each update must stay within a fixed KL distance of the policy that
gathered the data.
*Changed:* enforced by backtracking instead of a constrained solve: a step that crosses the
limit is undone and retried at half the learning rate. The distance is the larger of the two KL
directions, so a rare move suddenly becoming likely is caught as well as a common one fading.

**[3] Generalized Advantage Estimation.**
J. Schulman, P. Moritz, S. Levine, M. Jordan, P. Abbeel. *High-Dimensional Continuous Control
Using Generalized Advantage Estimation.* ICLR 2016.
[arXiv:1506.02438](https://arxiv.org/abs/1506.02438) · [pdf](https://arxiv.org/pdf/1506.02438)
*Used for:* per-decision credit, with γ = 1 (a game always ends) and λ = 0.99.

**[4] Separate policy and value networks.**
K. Cobbe, J. Hilton, O. Klimov, J. Schulman. *Phasic Policy Gradient.* ICML 2021.
[arXiv:2009.04416](https://arxiv.org/abs/2009.04416) · [pdf](https://arxiv.org/pdf/2009.04416)
M. Andrychowicz et al. *What Matters in On-Policy Reinforcement Learning? A Large-Scale
Empirical Study.* ICLR 2021. [arXiv:2006.05990](https://arxiv.org/abs/2006.05990) ·
[pdf](https://arxiv.org/pdf/2006.05990)
*Used for:* the value network has its own weights, optimiser and learning rate, and keeps
learning in a round after the policy has reached its KL limit. Input normalisation and the
small initial scale of the policy's last layer also follow the second paper's findings.

**[5] Entropy regularisation.**
V. Mnih et al. *Asynchronous Methods for Deep Reinforcement Learning.* ICML 2016.
[arXiv:1602.01783](https://arxiv.org/abs/1602.01783) · [pdf](https://arxiv.org/pdf/1602.01783)
R. J. Williams, J. Peng. *Function Optimization Using Connectionist Reinforcement Learning
Algorithms.* Connection Science, 1991.

## Reward

**[6] Potential-based reward shaping.**
A. Y. Ng, D. Harada, S. Russell. *Policy Invariance Under Reward Transformations: Theory and
Application to Reward Shaping.* ICML 1999.
[pdf](https://people.eecs.berkeley.edu/~russell/papers/icml99-shaping.pdf)
*Used for:* the reward at each decision is the change in the score since the last one. The
rewards of a game sum to its final score, so the best policy is unchanged; only the timing of
the credit is.

## Actions

**[7] Invalid action masking.**
S. Huang, S. Ontañón. *A Closer Look at Invalid Action Masking in Policy Gradient Algorithms.*
FLAIRS 2022. [arXiv:2006.14171](https://arxiv.org/abs/2006.14171) ·
[pdf](https://arxiv.org/pdf/2006.14171)
*Used for:* moves the game would refuse are removed before the choice.
*Changed:* the mask is computed inside the game, by the bridge, from the game's own rules.

**[8] Structured action spaces in large strategy games.**
O. Vinyals et al. *Grandmaster level in StarCraft II using multi-agent reinforcement learning.*
Nature 575, 2019. [doi:10.1038/s41586-019-1724-z](https://doi.org/10.1038/s41586-019-1724-z)
C. Berner et al. *Dota 2 with Large Scale Deep Reinforcement Learning.* 2019.
[arXiv:1912.06680](https://arxiv.org/abs/1912.06680) · [pdf](https://arxiv.org/pdf/1912.06680)
*Used for:* the idea of choosing a kind of action and then its details, and much of the
engineering outlook (the game as it is, fixed-seed evaluation, the surgery of carrying a
network over when inputs or actions are added).
*Changed:* far smaller. Here a move's logit is the sum of its own, its group's and its kind's,
all read from one small body, so what is learned about selling is shared by every sell move.

## Exploration

**[9] Random Network Distillation.**
Y. Burda, H. Edwards, A. Storkey, O. Klimov. *Exploration by Random Network Distillation.*
ICLR 2019. [arXiv:1810.12894](https://arxiv.org/abs/1810.12894) ·
[pdf](https://arxiv.org/pdf/1810.12894)
*Used for:* a small bonus for towns rarely seen (weight 0.003). Raising it made play worse.

**[10] Exploration held over a whole episode.**
M. Plappert et al. *Parameter Space Noise for Exploration.* ICLR 2018.
[arXiv:1706.01905](https://arxiv.org/abs/1706.01905) · [pdf](https://arxiv.org/pdf/1706.01905)
I. Osband, C. Blundell, A. Pritzel, B. Van Roy. *Deep Exploration via Bootstrapped DQN.*
NeurIPS 2016. [arXiv:1602.04621](https://arxiv.org/abs/1602.04621) ·
[pdf](https://arxiv.org/pdf/1602.04621)
*Used for:* "moods". These papers argue that exploring by one random action at a time is
shallow, and that a consistent change held for a whole episode explores deeper.
*Changed:* a mood is a random offset on the logits of each *group* of moves, fixed for one
game and drawn from the game's seed. The value network is told the mood.

**[11] Returning to a state and exploring from it.**
A. Ecoffet, J. Huizinga, J. Lehman, K. O. Stanley, J. Clune. *First return, then explore.*
Nature 590, 2021. [arXiv:2004.12919](https://arxiv.org/abs/2004.12919) ·
[pdf](https://arxiv.org/pdf/2004.12919)
*Used for:* "practice games". A deterministic game can be returned to exactly, by replaying
it; exploration then starts from there.
*Changed:* the return point is a random decision of one of the agent's own recent games, one
different legal move is forced there, and it learns only from what it does afterwards.

## Evaluation

**[12] Common random numbers.**
A. Y. Ng, M. Jordan. *PEGASUS: A policy search method for large MDPs and POMDPs.* UAI 2000.
[arXiv:1301.3878](https://arxiv.org/abs/1301.3878) · [pdf](https://arxiv.org/pdf/1301.3878)
*Used for:* exams on fixed seeds, and the paired tests of the agent's habits: the same game
replayed with one decision changed and the same randomness after it, so the difference in score
is the decision's and not luck's.

**[13] Reporting.**
P. Henderson et al. *Deep Reinforcement Learning that Matters.* AAAI 2018.
[arXiv:1709.06560](https://arxiv.org/abs/1709.06560) · [pdf](https://arxiv.org/pdf/1709.06560)
*Used for:* the habit of judging by a held-out exam and not by training rounds, and of saying
plainly that these results are one run on one map.

## The plan search (econ2 to econ4)

**[14] MAP-Elites.**
J.-B. Mouret, J. Clune. *Illuminating search spaces by mapping elites.* 2015.
[arXiv:1504.04909](https://arxiv.org/abs/1504.04909) · [pdf](https://arxiv.org/pdf/1504.04909)
*Used for:* the first learners kept the best plan found for each cell of a grid of town styles,
so the search did not collapse onto one way of playing.

## The game

Stronghold Crusader (2002) is by Firefly Studios. Everything this project relies on about its
rules was measured in the running game and is written up, with the method, in
[`trainer/atlas/mechanics/`](../trainer/atlas/mechanics/). Claims from the player community
(for example the worker bugs listed by the
[UnofficialCrusaderPatch](https://github.com/UnofficialCrusaderPatch/UnofficialCrusaderPatch)
project) were treated as hypotheses and tested the same way; no code from other projects is
used.
