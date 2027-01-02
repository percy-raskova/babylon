+++
date = "2026-12-25T12:24Z"
topics = ["labor", "wages", "production"]
status = "proposed"
decided_by = "Percy approved building it on 2026-12-25 (R261225-commutes-built-first-commuting-zones-after)"
issue = "PER-405"
open = []
readings = []
changes = ["ADR296", "ADR494"]
+++
# People live in one region and work in another

A new game opens with the thousand largest commutes between its regions, at the Census Bureau's own counts. The work is
done where the workplace stands, and the pay goes home with whoever did it. People look for work in every region their
neighbors work in, on the one list of each.

## Why

The opening gave every county as many jobs as it has working residents, so nobody ever crossed a line to work. Wayne's
wages stayed in Wayne. In the survey 183,000 people leave Wayne to work and 243,000 come in, and those who come in are
the better paid.

## Decision

R1. ONE SET OF BOOKS A REGION. ADR296 split a region in up to three by the share of its counties' people who are out of
work, and nobody could take a job in the other part. The game's regions are whole now (`state_faf_regions`), which also
halves their workplaces and the time of a turn. The ten-trade world keeps its split.

R2. THE SURVEY'S COUNTS. The survey's county pairs (2016 to 2020, Observed) are added up by region. Each commute carries
the share of the home region's employees that the survey has on it. The thousand largest are kept (`[grain.commutes]`,
Designed). The people of the others work at home, and the opening's witness says how many they are.

R3. THE BETTER PAID GO TO THE BETTER-PAID JOBS. The payroll record gives the share of a pair's jobs that pay over
$3,333 a month (Derived). That share of a commute comes from the home region's best-paid employees and goes to the other
region's best-paid jobs, the rest to the rest, each household and each workplace by what it has. People and jobs are
matched corner by corner, so a commute is some thirty rows and every sum is exact.

R4. A WORKPLACE'S STOCK AND MONEY FOLLOW ITS PEOPLE. A workplace whose headcount changes opens with what it would have
with those people.

R5. PEOPLE LOOK WHERE THEIR NEIGHBORS WORK. A household can look for work in each region where it has a row: at every
workplace of its own, and where it commutes, at those it came in to at the opening. Its people who look are divided over
those regions by how many people of its home work there or last worked there, and never less than one, so an empty
commute can fill again. Each region's openings are shared over everyone on its list as ADR494 has it, whoever lives
there or comes in. Whoever finds nothing looks again where openings are left.

R6. EVERYTHING ELSE STAYS WHERE IT WAS. A household shops, rents, votes and pays the tax on its wages at home. The tax on
profit, a picket line and the output it stops are where the workplace stands.

R7. SHOWN ONLY. A county's page says who comes in, who goes out, their hours, their pay and what each earns. No rule reads
those figures.

R8. PAY STILL LOOKS AT HOME. A workplace weighs a cut in pay against the people on the lists of its own region (ADR314
A15), as before: those who live there and commuters who last worked there. Those who could start to come in are not
counted. It is a gap, and the next change to that rule can close it.

## Measured

2026-12-25, nobody acting, 52 turns from two starts, against the same version without commutes, four games side by
side on one machine.

- People at work: 163.4 and 163.9 million on average against 161.3 and 161.6; at turn 52 157.7 and 158.9 against 156.4
  and 159.0. The worst 13 turns lose 3.2% and 2.7% against 3.0% and 2.3%. No turn was refused.
- Turns 40 to 52: prices are 8% lower, pay for a job 8.5% lower, and people buy 2.2% more. More hands can reach each
  opening, so pay is bid up less.
- A turn takes 48 seconds against 81, and the most memory is 2.6 GB against 4.0. The one set of books a region (R1) does
  that; the commutes cost a little of it.
- The regions abroad move the same way with and without through turn 38, so the first break does not move (that check
  stopped there, out of memory).
- At turn 38 one game with commutes has 25.7 million people leaning fascist against 8.0 million without, 19.3 million
  stranded against 32.6, and 26% more hours of imperial rent. More people hold work that the rent pays for. The class
  rules (PER-405, #1410) read both, so this is measured again on them.

## Not chosen

A row for every household at every workplace it might come in to: 80,782 rows against 29,327, and 38 seconds more a turn.

The payroll record's own counts. It places a job at the employer's address, and has 47% of workers leave their county
where the survey, which asks people, has 27%.

A limit on how fast a place takes people on, so that finding work takes time. It was tried on this version and Percy left
it out (R261230-finding-work-takes-no-time, which has the figures).
