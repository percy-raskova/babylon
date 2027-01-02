+++
date = "2026-12-30T07:05Z"
topics = ["machines", "production"]
status = "proposed"
issue = "PER-370"
open = []
readings = []
changes = ["ADR371", "ADR379", "D261225-machine-ages"]
+++
# Machines wear out a few at a time, and each order for one is planned once

ADR313 O14 (Percy, "Approve: plan and build", 20 November 2026): "Equipment wears out a little every period.
A workplace opens with machines of every age." Two things in the game kept that from happening.

## R1. A workplace opens with one age for every 100 machines

From eight ages to fifty, as before. D261225-machine-ages gave one age for every 5,000 machines, which
reaches the large trades abroad. A middling maker of machines at home owns about 2,400 to 4,000 and still
opened with eight ages, so an eighth of its machines wore out at one close, 10 to 20 turns after the last
eighth. Its cash at the opening pays for far fewer, and its orders came in lumps for the whole game.

The opening has more rows of machines. `ages` still holds the least number of ages under the table's old
bound; the ages above it count against `MAX_INSTALLED_EQUIPMENT_COHORTS`.

## R2. A maker of machines plans what it has orders for, and a part of what its shelf lacks

Machines are ordered at a close and sent in the period after it. ADR379 has a maker plan what its buyers took
and wait for, and a quarter of what its stock lacks of its buffer. For a good that is ordered and sent in one
period those are two amounts. For machines they are one order counted twice: at the close it waits, and at the
next close it was taken. A maker hired for twice its orders, stopped when its shelf was full, and came to rest
only with four turns of orders unsold beside its buffer. Before ADR379 it came to rest with one.

A maker of machines now plans what waits, and a quarter of what its stock lacks of its buffer and one turn of
what it sent. It rests with one turn of orders beside its buffer. Every other good is planned as before, and
the check on a plan's receipt (ADR379 R2) is unchanged.

## Measured

National economy, `national-tick`, nobody acting, 52 periods, on the version with growth out of surplus
(dacab9ea2). One opening.

| | Without | R1 alone | R1 and R2 |
|---|---|---|---|
| Machine makers at home, of 160, that ever fall to a tenth of their mean or to nobody | 130 | 55 | 9 |
| Turns in which a maker halves or doubles | 26% | 10% | 6% |
| Unsold machines at makers, period 52 | 193,000 | not read | 40,000 |
| Machines sent a period | 52,400 | not read | 49,300 |
| At work in the counties, mean of 52 periods (million) | 162.3 | 163.9 | 163.3 |
| The same without machine makers | 158.7 | 160.4 | 160.2 |
| Worst period, worst 13 periods | -0.7%, -1.8% | -0.8%, -2.2% | -0.7%, -1.5% |
| Wayne's makers (thousand people) | 3 to 36 | 3 to 32 | 7 to 21 |

R2 alone was read for 29 periods: 40 of 160 makers. An opening order that looks two periods ahead, as the
purchase decision does, was read alone too: it takes away the dip of period 2 and leaves 126 of 160.

## Not changed

What a business asks for (`asked`) and how it steers to its best return (`steer`), the machines a maker can run
with its own machines, and the choice of a maker by its buyers.
