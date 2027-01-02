+++
date = "2026-12-30T05:50Z"
topics = ["land", "abroad", "production"]
status = "accepted"
decided_by = "ADR510"
issue = "PER-405"
open = ["Electric cars don't stand apart from other cars, so every car plant needs lithium. No county count tells the plants apart.", "Battery plants share a trade with makers of other goods, so the car plants buy the lithium themselves."]
readings = []
changes = ["ADR510", "D261229-copper-is-a-trade-of-its-own", "D261230-iron-steel-and-car-plants-stand-apart"]
sets = []
+++
# Lithium and cobalt are trades of their own, and they come from their real sellers

Car plants can't work without lithium, and makers of engines and machines can't work without cobalt. When Latin America
leaves, all of the imported lithium leaves with it.

## Why

Step 5 of the land and raw materials design that Percy approved on 24 December. On 30 December the figures were put to her:
7 in 100 new cars run on a battery alone, and in the game a car plant that lacks lithium stops. She was asked whether to
leave the two out for now, and answered "Put them in".

## Decision

R1. **The trades.** Lithium is the brine works at Silver Peak, Nevada, the only one in the country (Geological Survey). In the
job counts it stands under 212390 with other quarries, so the code is read in Esmeralda County alone (`carved_counties`):
33 jobs, a count that the BLS withholds and the project's release fills in. The Survey says 70. Cobalt is what is recovered from
scrap. Designed: 331492 is read in Bradford County, Pennsylvania, alone, where the recycler of tungsten and cobalt stands at
Towanda, 79 jobs, and it stands for all of the country's recovery. The Survey names no recycler.

R2. **The books**, 2024. Lithium: 6,500 tonnes of carbonate made (the works' owner, for 2018; the Survey withholds it) and 7,080
brought in net of exports, at 11,800 dollars a tonne. So 52 in 100 come from abroad; the Survey says more than 50. Cobalt:
2,050 tonnes from scrap and 5,920 brought in net, at 16.77 dollars a pound, 74 in 100 from abroad.

R3. **Who buys.** Designed: car plants buy the lithium, and makers of machines and engines the cobalt. Of the world's lithium 88 in
100 goes into batteries. Of the country's cobalt half goes into superalloys, mainly for jet engines, and no public figure shows
any going into batteries.

R4. **Where they come from.** Lithium: Chile 54, Argentina 43 (2021 to 2024); the other 3 go with them. Cobalt, 2023: Norway,
Canada, Japan, Finland, and about a tenth from Madagascar. It is mined in Congo and comes here refined from elsewhere, so the
approved design's "cobalt from Congo" is corrected.

R5. **Stocks.** Cobalt's users hold 1.59 periods (956 tonnes against 7,830 a year). No public figure gives the stocks of lithium, so
a car plant holds of it what it holds of the rest, one period.

R6. Machines last 10 years in lithium (asset class 10.0) and 14 in cobalt (33.2). The spread of pay is that of the trade each
one left.

R7. **Companies.** A trade has as many of its two national companies as it has working sites left for once each region has its
own (R9.2 of D261230-iron-steel-and-car-plants-stand-apart). So the one lithium works is one company, and so is the one recycler
of cobalt. No other trade is that small, so no other changes.

R8. **Units.** A unit of either metal is a fiftieth of a day's food's worth, about 4 cents, where other goods have the whole. A
car plant spends 3 cents on lithium for every 100 dollars of cars, so in whole units its recipe couldn't come close. A batch of
the metals' own makers may be larger than other trades' for the same reason. Once cars are apart, a unit of other consumer
goods is a tenth: a person buys 4 whole ones a period, and rounding that alone left what homes buy 2% off the accounts, over
the 1% that `national_opening_tiers.py` allows.

R9. **A lone works whose county withholds its jobs.** Elsewhere a withheld workplace takes the average size of its industry. The
cobalt recycler has no other works to average, and would open with one person. It takes the release's fill, 79.

## Not chosen

- **One good for both metals.** Latin America sells a third of the two together, so its leaving would stop nothing.
- **Lithium for a share of the car plants.** It's what the roads show, but it needs a count of plants by the car they build.
- **A softer rule for a small input.** A workplace stops when it lacks one thing it buys, whatever its price. What that does
  is played and reported, not trimmed.
