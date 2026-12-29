+++
date = "2026-12-25T11:17Z"
topics = ["machines", "production"]
status = "proposed"
issue = "PER-370"
open = ["Should each region's opening ages reflect its own investment history?"]
readings = []
changes = ["ADR371"]
+++
# Large workplaces open with more machine ages

PR #1462 proposes a change to the opening in ADR371. Each workplace keeps the class life for its trade.
At home and abroad the opening assigns eight ages through 40,000 machines, then adds one for each
additional 5,000 machines or part thereof, up to fifty. The age groups span the class life evenly.
This is a design assumption. It represents equal numbers of replacements each period. Actual investment
can come in waves, and a growing region can have younger machines.

## Why

One workplace represents a whole trade in a region abroad. With eight ages, one eighth of that trade's
machines could wear out in one turn. For a twelve-year life this recurred every 19 or 20 turns.
At turn 73, four large groups came due together. Orders fell from $1.5 trillion per turn to between
$0.3 and $0.6 trillion. At home, about 300 workplaces per trade spread replacement across turns.

Cooper, Haltiwanger and Power, *Machine Replacement and the Business Cycle* (NBER Working Paper 5260,
1995), discuss the uneven timing of plant investment. The limit of fifty is a game design choice.

## Evidence from the trial in #1462

Two starts ran for 84 turns each with growth out of surplus and again without it. The trial gave a
region's workplace fifty ages. From turn 74 to 80, employment abroad fell 2.4% and 2.9% with growth
and 2.4% and 2.6% without it. The corresponding earlier falls were 8.0% and 5.1%. US employment
at turn 80 was between 156.6 and 156.9 million. With growth, employment abroad at turn 80 was
2.8% and 3.7% lower than without growth.

The test `many_machines_open_with_many_ages` checks the group sizes. The combined build still needs
the three starts that measure when the first region leaves under ADR392 B10.
