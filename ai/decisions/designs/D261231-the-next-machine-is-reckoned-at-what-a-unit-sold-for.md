+++
date = "2026-12-31T02:00Z"
topics = ["machines", "production"]
status = "accepted"
decided_by = "ADR463"
issue = "PER-425"
open = []
readings = []
changes = ["ADR463 R1: what a machine's batches sell for is what a unit really sold for in the period, not the posted price"]
sets = []
+++
# The next machine is reckoned at what a unit really sold for

A business puts its money where it earns most a year (ADR463, on Percy's word of December 24). It reckoned that at the
price it posts. Where buyers can pay for more than there is, they outbid each other and pay more than that (ADR312), and
the business never saw it.

## Why

Household services in Canada, in a game with nobody acting: the workplace sold out in most turns from turn 39 on. At turn
110 it posted 97 dollars a unit, a unit cost it 113, and its buyers paid 176. It cleared 52 thousand million dollars that
turn after wear, and the rule told it that one more machine would lose money. So it replaced none, handed all of it to its
owners and wore down, until in the 243rd turn its last machines aged out and 1.4 million people were let go at once.

The posted price does not catch up. ADR313 O5, that a product covers its cost, is a check of the opening alone, at home and
abroad. After it a price moves by one step a turn, a fortieth of the opening price, whatever the cost does, and stops at
four times the opening price.

## Decision

R1. What a unit of a product really sold for in a period is what its buyers paid over what they bought, over all its
markets in the period.

R2. Where that is above the posted price, one more machine's batches are reckoned at it. Else at the posted price, as
before: a business that sold little or nothing is not told that it earned nothing on a unit.

R3. The same holds for what those batches use up. An input whose makers sold it above the posted price costs that. A
business that sees its own scarcity and not its suppliers' would order machines it can't earn on.

R4. Only the return on one more machine reads it. What a business needs for a period, what it saves for its plan's
machines, and every posted price are as they were.

## What it can do

One turn's price can call many businesses to order at once. The most a business adds in a turn (`most_added_bps`, ADR463
R4) is all that slows it. If games show a rush and then idle machines, that is to be said and
decided, not smoothed with a number.

## Played

Two games to turn 130 on 2026-12-31 from one start, nobody acting, one of them with this rule. It costs no jobs: 147.0
million at work at the end against 146.1 million. The worst 13 turns lose 5.66 percent against 6.29. A full business abroad
that added machines was under 90 percent busy afterwards 446 times of 1,909, against 483 of 1,904, so there is no rush.
Household services in Canada kept 7.2 million at work where they had fallen to 4.1 million. In the year to turn 52 it was
behind by 0.4 million.
