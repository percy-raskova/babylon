+++
date = "2026-12-30T06:15Z"
topics = ["production", "value-theory"]
status = "accepted"
decided_by = "R261224-businesses-chase-the-profit-rate"
issue = "PER-370"
open = []
readings = []
changes = []
sets = []
+++
# One more machine is reckoned over a year

This is no rule of its own. It corrects how the growth out of surplus (ADR463) reckons the year in which a machine earns.

## Why

ADR463 has a business add a machine where the machine earns the least return of a year. It reckoned that year as if
every turn were the one that closes. In a full turn the answer is good, so the business bought every machine its plan
lacked, and in the slack turns after it let 1 in 400 go. It climbed to its busiest turn and stayed there.

In one game with copper and chips as trades (24 turns, nobody acting), copper makers went from 10,247 machines to
16,261 and chip plants from 49,239 to 72,951, and ran 60 and 66 in 100 of them. Of the machines they added in turns 15 to
24, 97 in 100 went to businesses with 2 in 10 idle in an average turn. When Latin America's copper was then lost, the
idle machines made it good within months. Mines, factories and food plants, whose orders don't swing, gathered none.

## Decision

R1. A machine wears in every turn and earns only in those in which it has work. A business adds one only if it would
have had work in enough of the last 13 turns to earn the least return. How many are enough follows from the price, the
costs and the machine's life. No number is added.

R2. This holds back only what is added. What wears out is replaced and what is let go is let go as ADR463 says.

R3. It holds for the trades that the `site_` rows of `[pace]` name (D261230-a-new-site-takes-time), those with 0 turns
too. Services, shops and offices are reckoned as before.

R4. The turns before the first one count as the opening plan.

R5. For a machine that waits for a new site, the return counts the site's turns as well.

## Consequences

A copper maker with a machine of 14 years that earns 14 in 100 with work in every turn needs work in 8 turns of 10. When
a machine leaves twice as much, 4 of 10 are enough, so a lasting shortage still brings machines. After a sudden loss
abroad a maker at home needs most of a year of full orders before it builds, and then its site takes its turns.

Each business of these trades keeps 13 numbers more in a saved game.

## Not chosen

- The average of the year in place of its turns. A trade that swings between full and a third would still buy for more
  than it can pay for.
- Taking the swings out of the orders. Chip and copper markets have such swings, and a business shouldn't buy machines
  for the top of one whatever makes it.
