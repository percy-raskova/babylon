+++
date = "2026-12-31T04:30Z"
topics = ["production", "labor", "freight"]
status = "accepted"
decided_by = "claude: ADR326 S5 shares each buyer's demand over providers by what they can make, and the dealing didn't"
issue = "PER-425"
open = []
readings = []
changes = []
+++
# Orders follow what a workplace asks for

The jobs of a new game stand where the published counts have them. The orders didn't follow them. In turn 2 Wayne let
51,000 of its 812,000 people go while the country gained: its business services opened with orders for 76% of what their
crew can do, and its car plants for 81%. Portland, Oakland, Madison and Milwaukee lost most for the same reason. Of the
1.7 million let go in turn 2 outside restaurants, 1.2 million were at the 385 workplaces, of 5,619, that opened with
orders for under 90% of their crew.

## Decision

R1. **A service of the country counts a workplace by the units it asks for**, whatever its trade, the biggest first.
Before, each trade's custom counted as much as any other's, so steel's 0.4 billion units weighed as much as care's 34
billion, and 279 of 624 providers were asked for more than their share by workplaces alone. Homes are dealt apart, by
their persons. Business services, utility and leisure are the three (ADR326 S5: "each buyer's demand shared over
providers by what they can make").

R2. **A maker's customers count by what they order on day one**, not by the most they may ever buy. A shop's orders are
its place's row of the table of day-one demand; a workplace's are what its planned batches use. A region abroad that
orders nothing on day one is dealt apart, so it takes no room from the others.

R3. **A buyer's last maker is the nearest with room for all of the rest**, or the one with the most room where none has
enough. Before, the third maker took whatever was left, with room or not, so the near ones were asked for more than they
make and the far ones for a sixth. The limit of three makers stays: more ties cost memory and time in every turn.

The dealing of machines keeps its old rule.

## Measured

One start (seed 319), nobody acting, four turns, day one recorded again with the rule. People at work at a turn's end:

| | turn 1 | turn 2 | turn 3 | turn 4 |
| --- | --- | --- | --- | --- |
| Wayne, before | 812,025 | 760,614 | 739,776 | 752,638 |
| Wayne, after | 818,721 | 832,185 | 830,084 | 823,639 |
| The country, before (millions) | 161.7 | 162.2 | 164.2 | 162.4 |
| The country, after (millions) | 162.0 | 164.5 | 166.3 | 164.1 |

Workplaces let 0.9 million go in turn 2, where they let 2.5 million go before. Jobs at places under 95% of their trade's
orders: business services 450,000 to 1,300, cars 96,000 to 0, food 101,000 to 100, factories 95,000 to 12,200. Shops
have about as many makers as before (cars 299 to 337 ties, food 2,011 to 2,043, factories 2,756 to 2,776).

## Left open

The country's car plants open with orders for 91% of their crew (84% before). Machine makers' orders come in lumps, and
some have next to none in turn 1.
