+++
date = "2026-12-25T09:49Z"
topics = ["machines", "production"]
status = "accepted"
decided_by = "claude: it counts what ADR380's test left out and moves no number; Percy said to merge it on 2026-12-25 (#1412)"
issue = "PER-405"
open = []
readings = []
changes = ["ADR380"]
+++
# A stopped plant counts the orders it could not fill and its suppliers' idle machines

In the adjusted economy the test that restarts a stopped plant also counts the orders waiting with it, and it counts a
supplier with idle machines for what those could make (`restart_counts_orders_and_idle_machines`). The rest of ADR380
stays.

## Why

A maker of machines sells by order and clears no market, so the test always found it without a buyer. At turn 86 of a
game in which every region abroad had left, 109 private makers of machines at home stood still and failed the test,
while buyers at home waited for 83,595 machines more than their makers held.

## Decision

R1. The test counts orders. What a maker's buyers have on order with it and it has not sent, beyond the stock it holds,
counts with what its markets turned away, in the test and in ADR380 R2.

R2. The test of inputs counts idle machines. A supplier that works, and whose plan the bound on hiring leaves whole,
counts for what all its machines could make, less what its other buyers took. Its plan follows what it sold, so by the
plan alone it never had anything over for a buyer that had stopped. It may have to hire for it. A supplier that is short
of inputs or money itself counts for what those leave of its plan, and a full one has nothing over.

## Measured

One pair of games on the same dice, nobody acting, all six regions abroad gone by turn 15, the switch on from turn 60 in
one of them, both to turn 105. Over turns 96 to 105 it held 137.6 million at work against 136.3. Up to turn 86 the two
are nearly the same, and a gap this small may be chance.

At turn 86, 114 private makers of machines stand still in both games. Without the switch all 114 fail because the orders
waiting with them are not counted. With it 28 still have too few buyers, 66 cannot get a service they need (36 business
services, 14 space, 10 power, 6 others), and 20 are short only of money, which their owners do not have. 45 of the 66
have a provider at home that already runs every machine it has. This rule clears its own obstacle and leaves that one.

## Not chosen

Money for a plant whose owner has none: that is a loan, and it waits for banks (the design of 2026-11-21, A9).
