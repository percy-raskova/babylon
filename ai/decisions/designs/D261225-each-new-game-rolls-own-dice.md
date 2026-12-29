+++
date = "2026-12-25T13:00Z"
topics = ["determinism", "decision-model", "interface"]
status = "accepted"
decided_by = "claude: Percy asked on 2026-11-27 that the random numbers trace back to a seed and still have randomness (ADR328); she merges this by its number"
issue = "PER-389"
open = []
readings = []
changes = []
+++
# Each new game rolls its own dice

A game that a player starts picks its own seed, keeps it with the save and shows it in the campaign menu. The same
number and the same orders give the same game again.

## Why

Every new game of a kind had the one seed, 319. A second game opened on the same turns as the first, and the City PD's
dice fell the same way against the same orders. Percy, 2026-11-27 (ADR328): "if we can trace the random numbers to a
seed generated every turn it has randomness so entertainment, but also mathematical rigor".

## Decision

R1. A game that the player starts from the title, in Wayne County or across Michigan, picks a whole number of six
digits. The save already had a place for it, and nothing in the save changes.

R2. The campaign menu tells the number. The settings have a row where a player types one for the next new game, up to
nine digits. It is for that one game, and no file keeps it. The launcher takes one too: `--new --seed 482913`.

R3. A game started without naming a seed keeps 319: the tests, the nightly runs, the launcher's own checks, and any
comparison of two versions. So do the games to watch, which are there to be compared with one another.

R4. Every branch of one campaign still draws from the same seed (ADR329).

## Measured

Six games of a newcomer who does only what the home screen's plan says, on dev d466aaa4b, one for each number. The
target was the same in all six: Wayne County's household services, the families who hire people.

| Number | Called | Settled | Result | Raise |
| --- | --- | --- | --- | --- |
| 319 | turn 10 | turn 12 | won | 20% |
| 482913 | turn 10 | turn 12 | won | 20% |
| 150726 | turn 10 | turn 12 | won | 20% |
| 667204 | turn 10 | turn 12 | won | 20% |
| 215988 | turn 10 | turn 12 | won | 20% |
| 774401 | turn 10 | turn 12 | won | 17.5% |

So a newcomer can win within fifteen turns under dice that nobody picked. No turn was refused.

## Not chosen

A seed in the settings file: every later game would then have the same dice without the player knowing.
