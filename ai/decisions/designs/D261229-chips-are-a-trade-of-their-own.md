+++
date = "2026-12-29T23:45Z"
topics = ["land", "abroad", "production"]
status = "accepted"
decided_by = "ADR510"
issue = "PER-405"
open = ["Car plants share a trade with clothes, so they don't buy chips yet. They join when they stand apart."]
readings = []
changes = ["ADR460"]
sets = []
+++
# Chips are a trade of their own, and most that come from abroad come from the rest of Asia

The game has a fourteenth trade: chip plants. Makers of machines and electronics can't work without chips. When the rest of Asia leaves, about three quarters of the imported chips leave with it.

## Why

Percy approved chips in place of raw silicon on 24 December ("I approve of your design"), as step 4 of the design for
land and raw materials, with their real sellers. Copper came first (`D261229-copper-is-a-trade-of-its-own.md`), and this
follows its rules R1, R4 and R6.

## Decision

R1. **The trade** is NAICS 334413, semiconductors and related devices, taken out of capital goods. The code also holds
solar cells and light-emitting diodes, and designers who own no plant.

R2. **The accounts.** The 2017 detail table (BEA) gives what the makers made, bought, sent out and what was brought in.
Imports and exports are carried to 2024 by the growth of the Census Bureau's own line for semiconductors. Output is carried
by the makers' own payroll (BLS), which grew by 79 in 100. The growth of all computers and electronics (16 in 100)
would leave less than the payroll to pay it with. This makes the country less dependent on imports than the other
choice would: 44 in 100 of what is used at home, not 63.

R3. **The buyers.** Designed: capital goods alone, as with copper. Makers of machines and electronics take 77 in 100 of the
world's chips (the industry's Factbook, 2024). Cars take 13 and consumer goods 10, but here they share a trade with
clothes, and a chip shortage must not stop a clothes maker. The 2017 table can't say who buys: it sends half the chips to
drug wholesalers.

R4. **Where they come from.** U.S. imports of 2024: rest of Asia and the Pacific 73.5 in 100, West Asia 6.3, European Union
6.0, Mexico 3.4, China 3.2, Japan 3.0, India 2.0, Latin America 1.7. The 0.9 of the others are spread over these.

R5. **Stocks.** Buyers keep 40 days of use, the median the Department of Commerce found for 2019. It had fallen under
5 days by 2021, in the shortage; no later figure is published. The makers' own shelf and the spread of pay are capital goods'.

R6. Machines last 6 years, asset class 36.0 (Rev. Proc. 87-56). The machines that make the chips themselves are 5.

R7. **Whole units on day one.** What a household wants is written in whole units, and rounding can leave a good over 1 in
100 off what households buy in the accounts: a unit of housing is 2 in 100 of all housing bought. ADR510 let one good
take another of its nearest whole numbers when a tier's money was off. That step now also runs when a good is off, and may
then go one unit past the nearest. The bound of 1 in 100 stays. Designed, no source.

## Not chosen

- **Five days of stock.** It's the shortage's figure, and would make the loss harder than an ordinary year's.
- **Raw silicon.** It goes mostly to aluminum, steel and silicones.
