+++
date = "2026-12-30T01:00Z"
topics = ["land", "abroad", "production"]
status = "accepted"
decided_by = "ADR510"
issue = "PER-405"
open = ["The parts that car plants buy of one another, from Mexico too, are left out: a break takes the cars that are sold here, not the parts that the plants here build with.", "Firms put off a truck they can't get. The game has no purchase that can wait but machines, and only makers of machines sell those."]
readings = []
changes = ["ADR510", "D261229-copper-is-a-trade-of-its-own", "D261229-chips-are-a-trade-of-their-own"]
sets = []
+++
# Iron ore, steel and cars are trades of their own

Minnesota ore goes to a steel mill, the steel to a Wayne car plant. Each workplace says what stops if it stops. Three
trades leave the wide ones they were counted in: iron mines leave extraction, steel mills leave manufacturing, and car
plants leave the trade that also makes clothes and furniture. Car plants now buy copper and chips as well.

## Why

Step 3 of the land and raw materials design that Percy approved on 24 December: "A chain that is all inside the US: 8
mines, then the mills, then cars", and "Pick a target by what stops downstream. In Wayne that's the car plants, parts
plants, steel mills, refinery and power." Copper and chips were built first, with car plants still among the clothes
makers, so neither could reach Wayne's plants.

## Decision

R1. **The trades.** Iron ore is NAICS 212210. Steel is 331110 (mills), 331210, 331221 and 331222 (pipe, bars and wire out
of bought steel). Cars are 3361, 3362 and 3363. Foundries stay with manufacturing. The counts are the BLS's; a withheld
six-digit count is read only where the wider code is published, and is marked derived. In 2024 that makes 3,800, 133,800
and 829,600 jobs, 50,000 of them in Wayne's car plants and 1,700 in its steel works.

R2. **The books.** The 2017 detail tables (BEA) tell what each one sells and buys, with its own margins. Steel is carried
to 2024 by the Geological Survey's tonnes and the price index of mill products, cars by the BEA's output of the trade and
the customs' growth of imports and exports. Iron ore is the Survey's own 2024 figures: 44.2 million tonnes at 100.10
dollars. Iron ore's purchases have the mix of all metal mines but copper, which the table doesn't tell apart.

R3. **Who buys ore and steel.** Ore goes to steel alone (98 in 100, the Survey). Designed: steel goes to makers of machines
and to car plants, split as their own purchases of 2017 were (62 and 38 in 100). What metal shops and builders buy stays
inside the materials they buy, and an equal value of these two trades' materials is named steel. A steel shortage must not
stop a paper mill or a landlord. No trade's total costs move.

R4. **Who buys cars.** Designed: households and buyers abroad. Firms and governments buy half of the cars sold here, but a
workplace in the game stops when it lacks something it buys, and no office closes for want of a car. So their cars stay
inside the consumer goods they buy, and an equal value of what households buy is named cars. It makes a household's
spending on cars about two and a half times what it is, and its spending on other goods smaller by as much. It doesn't
touch how many people work in car plants or how many cars go short.

R5. **Scrap.** Two thirds of US steel is melted from scrap. The accounts give scrap a row that no trade sells. Designed: the
metal shops of manufacturing sell it, out of what that trade buys of itself.

R6. **Copper and chips reach the car plants.** Copper splits 70 to 30 between makers of machines and car plants, by their
purchases of 2017. Chips split 86 to 14, by the world's sales of 2024 to computers, telephones, industry and government
against cars. This replaces R3 of both records above.

R7. **What comes from abroad.** Of what is used beyond the makers' own trade: steel 19 in 100, cars 38, iron ore 7. The
sellers are named from the customs' 2024 table and the Survey: cars mostly Mexico (36), then the European Union, Japan,
South Korea and Canada; steel mostly Canada (25) and the European Union (21); ore mostly Brazil.

R8. **Stocks.** Iron ore: 2.07 periods, the Survey's stocks at mines, docks and steel plants. Steel: one period, the least
the game allows a trade, for the 0.93 the Survey counts in service centers. A maker's own shelf is that of the trade it
left, since no figure was read for it alone.

R9. **Machines and pay.** Class lives of Rev. Proc. 87-56: 10 years for mines (10.0), 15 for steel (33.4), 12 for cars
(37.11). The spread of pay inside each is that of the trade it left.

R9.1. **Hidden pay.** Where the source withholds a county's payroll and the filling leaves jobs with none, a place that
holds only such rows pays what the trade pays in its state, as a place without jobs does already.

R9.2. **Companies.** Every trade has two national companies and a regional one in each census division where it has a site
at work. A division with no iron mine has no mining company, where the game refused such a trade before. The trades that
work in all nine keep their eleven companies.

R10. Wayne's car plants still carry Japan's claim, and Canada's still carry Wayne's: the pair moves with them from consumer
goods to cars.

## Not chosen

- **Trucks as machines.** They are, but only one trade makes machines for a buyer, and a firm would then wait for a truck
  from a maker of lathes.
- **Every trade buying its own cars.** The game would shut hospitals when a car plant strikes.
- **Fabricated metal as a trade of its own.** It would carry steel to builders. It isn't in the approved design.
