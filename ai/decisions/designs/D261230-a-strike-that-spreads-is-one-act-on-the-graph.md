+++
date = "2026-12-30T18:00Z"
topics = ["graph", "solidarity", "strikes"]
status = "accepted"
decided_by = "R261224-the-social-side-goes-on-the-graph"
issue = "PER-210"
open = []
readings = []
changes = []
sets = []
+++
# A strike that spreads is one act on the graph

What spreading does stands in ADR506. This record says how the stored graph and its reading hold it.

## Decision

R1. A strike keeps one stored tie for each workplace where people walked out, because the hours, the periods and the end
differ from one workplace to the next.

R2. Every one of these ties holds `strike/called`: the period in which the organization called the whole strike. A walkout
that nobody called holds its own first period.

R3. The reading puts the ties of one call together. It is one act with every workplace it came to, and what each group gave
stands by group and workplace. So two groups that never worked in one place meet in it.

R4. City PD's file names each member who walks out by the call at that member's own workplace. A strike that spreads names
nobody who stayed at work.

## Not chosen

One stored tie over all workplaces. A raise won at one of them would then have no place to stand while the strike goes on at
the others.
