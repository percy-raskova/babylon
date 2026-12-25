+++
date = "2026-12-25T10:00Z"
topics = ["labor", "production"]
status = "accepted"
decided_by = "claude: it closes a gap in the bound on hiring and sets no new number; Percy said to merge it on 2026-12-25 (#1417)"
issue = "PER-405"
open = []
readings = []
changes = ["ADR392"]
+++
# A workplace that was refused a service hires for less

In the adjusted economy a maker that got less of a service than it asked for hires for what it got and half of what it
was refused, and for one batch at least (`hiring_reads_refused_services`). A public provider keeps its staff.

## Why

A workplace that gets no space makes nothing, whatever else it bought. The bound on hiring asked only whether the
providers of the whole country plan enough, so a refusal never cut it. In a game in which all six regions had left, the
food maker of St. Louis County, Minnesota, got no space at turns 57 and 58, paid 209 and then 236 million dollars for a
crew and for services it could not use, and had no money left at turn 59.

## Decision

R1. The bound on hiring reads what the workplace asked its own providers for against what any provider performed for it.
What it was refused counts for half. Refused again and again, it halves each period.

R2. It does not stop at once. A workplace that works no batch bids for nothing, and in a full market it would then be
shut out for good, whatever it could pay (ADR312).

R3. The turn it is refused in is paid whole: its crew has worked it, and its other services are bought by then.

## Measured

One pair on the same dice from turn 55 to 105, all six regions gone by turn 15. Over turns 96 to 105 it held 138.1
million at work against 136.3, and 0.2 million went without against 5.0. Hours lost to short supplies over turns 86 to
105 were 13.0 billion against 23.6. Up to turn 85 jobs are the same. Landlords' machines run down alike in both.

## Not chosen

Stopping a refused workplace at once, for R2's reason.
