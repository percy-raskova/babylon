+++
date = "2026-12-31T02:34Z"
topics = ["prices", "production", "public-money"]
status = "accepted"
decided_by = "claude: ADR330 T1 ends the country's pace once the numbers close, and ADR313 O5 asks that no product opens under its cost"
issue = "PER-425"
open = []
readings = []
changes = ["ADR330", "ADR381"]
+++
# Restaurants and hotels cover their cost on day one

Restaurants, hotels and recreation opened with prices 18% under their cost, so they lost $15 billion in turn 1 and were
sold out in every turn after. Three things of ours made it. Each is mended at its source.

## Decision

R1. **What homes buy is worked out at what each home pays.** The builder sized every want at one national price, and
the game's homes pay their own place's sellers (utility, leisure and business services excepted: ADR326 S5). Most money
lies where prices are above the nation's, and leisure is bought last, so it got what was left. The builder's own table
of jobs at own prices said 82% and no test read it.

R2. **The country's three trades open at the units their recipe makes.** ADR330 T1 slowed them to day one's demand
"until the numbers close", with the price left at the recipe's 5,000 units. The numbers close now, so `country_pace` is
off in both side files, and P5 holds to the letter.

R3. **Homes open with the support an ordinary turn pays.** From turn 2 a public budget pays its people what its grants
leave (ADR381 R2). The opening knew nothing of it, so day one was poorer than any later day. Each home now opens with
what the third turn pays it above the first, out of its own place's budget, as if it had been paid the turn before. No
money is added to the country. The second turn isn't the measure: it also pays out, once, what the budgets had in reserve
and the grants offices didn't need.

R4. **A price is held to the units a crew serves at the opening**, not to the recipe's. The check of ADR313 O5 is asked
again once every crew has its pace. It refuses the old opening and names this trade.

A region abroad keeps its opening money. Its budgets pay out far more and far less evenly, and nothing there was under
its cost.

## The published figures

| | Published | Opening |
| --- | --- | --- |
| Private jobs in leisure and hospitality | 16.5 million (QCEW, 2024) | 16,544,226 |
| Pay a year | $33,125 (QCEW, 2024) | the same |
| Homes on food services and lodging, and on recreation services, 2024 | $1,429 and $779 billion of $19,827 (BEA) | |
| Homes on the trade's output | $1,817 billion of $19,896 (BEA supply and use) | $84.7 billion a turn |

So jobs, pay and spending were right, and the money didn't reach the trade. No job, wage or total moves.

## What the mend moves elsewhere

What a person wants of each product, in the units of the table: business services 121 and 122 to 117 and 117, food 21
and 13 to 22 and 11, power 22 and 14 to 23 and 12, everyday goods 41 and 41 to 41 and 40, housing 10 and 7 to 10 and 4,
care 35 and 24 to 35 and 19, leisure 1,435 to 1,526. Every trade's crews are needed for 99.6 to 100.4% of their hours,
and leisure's for 98.2%. Leisure can't come nearer: with contents that need no rounding it stands at 98.4%, because
homes in dear places pay more for all the rest. Its two tests allow it 2% where every other trade has 1%.
Abroad, 15 in 10,000 of a region's jobs move from business services to shops and transport.

## Measured

The played game, seed 319 (a second start, seed 7, plays the same through turn 7), before and after:

| Turn | 1 | 2 | 3 | 4 | 5 | 6 |
| --- | --- | --- | --- | --- | --- | --- |
| Units sold, thousand millions, before | 37.2 | 35.7 | 36.1 | 37.7 | 36.8 | 36.4 |
| after | 44.4 | 42.4 | 43.3 | 47.4 | 46.5 | 46.6 |
| The trade's profit or loss, $bn, before | -14.9 | -12.5 | 17.5 | 3.5 | 5.5 | 4.9 |
| after | -3.1 | -1.0 | 23.8 | 12.0 | 6.4 | 9.2 |
| US jobs, millions, before | 161.4 | 163.2 | 165.9 | 164.8 | 164.0 | 163.1 |
| after | 161.7 | 162.2 | 164.2 | 162.4 | 162.3 | 161.8 |

Support a turn pays the counties' people: $0.4 billion in turn 1, 65 in turn 2, then 16, 17, 12, 11, 10 and 11. The
opening gives them 15.2 of it.

## Left open

Turn 2 still pays out about $50 billion at once, and turn 3 asks for 57 billion units of leisure because of it. That is
how the budgets start, and it is for the audit before the cards.

## Sources

- Bureau of Economic Analysis, GDP fourth quarter 2024, second estimate, table 3; series DFSARC1A027NBEA.
- Bureau of Labor Statistics, Quarterly Census of Employment and Wages 2024; employment by major industry sector.
