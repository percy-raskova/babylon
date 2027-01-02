+++
date = "2026-12-24T10:03Z"
topics = ["abroad", "imperial-rent"]
status = "accepted"
decided_by = "claude: she picked reading the split from the books on 28 November (ADR334 V8); the line and its measure are Claude's"
issue = "PER-425"
replaces = []
changes = ["ADR420 K9: which countries are the first world is ADR461 R9's line, not profit against the world's average"]
open = ["A game in which regions leave early, or with other dice, was not tried."]
readings = []
+++
# Which countries are the first world is read from the books

A country that its own owners hold is of the first world when they draw more profit from other countries, a
person, than was drawn in the countries that rulers on a cut held as the game opened. ADR461 R9 holds the rule. This
record keeps what was measured and which lines failed. No rule of the game reads the split.

This text was written into ADR420 on 24 December 2026, on a branch. A record that dev holds is not edited, so
it stands here.

## Why

The countries held that way at the opening stay in the average for the whole game, so the line does not move
because one of them left.

It gave the split of ADR334's table, rivals too, in all 52 periods of a test game on `902c8ecb3`, in which Africa
south of the Sahara left in period 48 and Mexico in period 49. It reads the same over 1, 4 or 13 periods.
The lowest of the first world stands at least 42 times over the line, and China at most 0.27 of it.

Dollars a person a period, average of periods 40 to 52, against a line of 0.12:

| Country | Dollars |
| --- | --- |
| United States | 117.25 |
| Canada | 20.78 |
| Rest of Europe | 6.93 |
| Japan | 6.75 |
| European Union | 5.01 |
| Mexico | 0.48 |
| Latin America | 0.25 |
| Rest of Asia | 0.23 |
| West Asia and North Africa | 0.13 |
| China | 0.032 |
| India | 0.012 |
| Africa south of the Sahara | 0.007 |
| Russia | 0 |

Who owns what abroad is set as the game opens and nobody trades it yet, so for now only a change of who holds a
country moves it.

## Not chosen

Six other lines failed in test games.

- Pay that buys more than the world's average put Africa south of the Sahara in the first world.
- Pay above halfway from the least to the most put Latin America there from period 33.
- Profit from abroad above the whole world's average a person dropped the European Union in 50 of 52 periods, and
  Japan and the rest of Europe in some, because the United States is in that average.
- The widest gap between neighbours, in dollars, left the United States alone.
- The same gap in multiples fell between West Asia and India.
- Profit received less profit sent put the European Union below zero.
