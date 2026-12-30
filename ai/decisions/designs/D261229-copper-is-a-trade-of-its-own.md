+++
date = "2026-12-29T23:30Z"
topics = ["land", "abroad", "production"]
status = "accepted"
decided_by = "ADR510"
issue = "PER-405"
open = ["The makers of machines, wire and electronics are the only buyers. Cars join them when car plants stand apart."]
readings = []
changes = ["ADR460"]
sets = []
+++
# Copper is a trade of its own, and it comes from its real sellers

The game has a thirteenth trade, copper: the mines, the smelters and the mills. Machine makers can't work without it,
and what comes from abroad comes from the regions that really send it. When Latin America leaves, seven tenths of the
imported copper leave with it.

## Why

When all six regions abroad had left, no jobs were lost at home: makers at home took over everything
(`imperial-rent/what-the-breaks-do-now.md`, 29 December). Percy ruled on 17 December that losing the periphery is half
of what makes a revolution possible. Her approved design for land and raw materials (24 December) puts it back by its
real causes, with copper and battery metals as step 4 and 5: "A material only works if the workplaces that need it
stand apart from those that don't. Otherwise a copper shortage stops paper mills."

## Decision

R1. **The trade.** Copper is NAICS 212230 (copper, nickel, lead and zinc mines), 331410 (smelting and refining of
nonferrous metals but aluminum) and 331420 (copper mills). They leave extraction and manufacturing. The county counts
are the BLS's, as the project's release holds them: a withheld count is read only where the wider code is published, and
is marked derived. Every other trade keeps its jobs. No source has a code of copper alone, so refiners of gold, silver,
zinc and lead are in it.

R2. **The accounts.** The 2024 table has no line for copper. The 2017 detail table does (BEA). What its mills sold at
home then is carried to 2024 by the Geological Survey's price and tonnage, and so is what the three codes bought.

R3. **The buyers.** Designed: capital goods alone. The mills' largest buyers are makers of machines, wire, motors and
electronics, and they already stand apart. The copper that other trades buy stays inside the materials they buy, and an
equal value of capital goods' materials is named copper instead. No trade's total costs move.

R4. **What comes from abroad.** 45 in 100 of what is used, the Survey's net import reliance for 2024. Exports are netted
out, as they are for machines. `[markets.import_origins]` names each region's part, from 2024 customs figures: Latin
America 70.4, Canada 19.2, Mexico 5.3, Africa south of the Sahara 3.5; the 1.6 of all others are spread over these.
Every buyer takes from every one of them at its part. A good that isn't named there still comes from one region to a
buyer, all regions alike.

R5. **Stocks.** The Survey counts 123 thousand tonnes at the end of 2024 against 1,860 used in the year: 0.86 of a
period. A buyer keeps one period, the least the game allows a trade, in place of the 2.4 it keeps of its other supplies
(`supplies_of_bps`). A copper maker's own shelf is manufacturing's (0.63), since no public figure splits it.

R6. **After a break nothing new is written.** The region stops sending. The other regions and the makers at home can send
more, as far as their machines and hands go. No number says how hard the loss hits.

R7. Machines last 14 years, the class life of asset class 33.2 (Rev. Proc. 87-56). The spread of pay inside the trade is
manufacturing's, until the BLS's own is read.

## Not chosen

- **Buyers by their real uses** (building 42 in 100, electrical goods 23, transport 18). Construction and real estate are
  one trade here, so a copper shortage would stop people's rent. Car plants share a trade with clothes.
- **A figure for how much a shortage costs.** The loss has to follow from the shares and the stocks.
- **Ore that runs out.** The Survey's reserves (47 million tonnes) last about 45 years at the pace of 2024, longer than a campaign.
- **Swapping in aluminum.** It happens in some wire. The game has no aluminum, so the loss is somewhat too hard there.
