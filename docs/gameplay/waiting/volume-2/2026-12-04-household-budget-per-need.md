# A Household Budget for Each Need (PER-378)

**Ruling.** Decided under the economy delegation: gouging in a shortage is kept and prices move with supply
and demand. A household's bid for a need spends at most the posted cost of what it asks in that market. The
bid carries no limit price.

**Branch.** `feature/PER-378-household-budget-per-need`, stacked on `feature/PER-379-equipment-advance`.

## Why

A household bid its whole cash in every market (`recurring/households.rs::bid_purse`), with no limit price.
`clear_market` raises the price of a short market to where what the buyers can pay for equals the offer, so
one market short by 0.06% took ten times the posted price from abroad's households and left nothing for the
needs that clear after it. With a purse equal to the posted cost, a household's demand for a need is
unit-elastic: the same money for fewer units. The price rises as the shortage does, and the money of the
other needs stays.

## The rule

**Flag.** `MarketClearingPolicy::households_budget_each_need`, catalog version 23, default off.

- *The budget* is the quantity the need asks in the market times the seller's posted price
  (`clearing/budget.rs::of_need`).
- *A bid of one rung* (a catalog without wants: `recurring/households.rs::price_needs`,
  `services/admission.rs::price_stage_market`) has the purse `min(purse, budget)`.
- *A bid with rungs* (`price_rungs`, `services/tiers.rs::household_seat`) carries the budget in
  `LadderBid::need_budget`. The need's rung pays for `min(wanted, floor(min(budget, purse) / p))`
  (`clearing/ladder.rs::Reading::rungs_at`).
- *No limit price.* The clearing rule, the order of paying, the reserves of the wants and the purse a seller
  of a shared product sees are as before.
- *Short of cash.* A household whose cash is under the posted cost of its needs is served in the order of
  paying as before; nothing is split in proportion.
- *No stored field, no wire change.* `LadderBid` is not in a state.

**One point where the code departs from "the want rungs stay as they are".** A need that its budget does not
fill holds the whole budget against the rungs after it. Without that, the part of the budget the need's last
unit leaves unspent passed to the household's wants of the same product, a want could reach a unit in a short
market that the posted price does not reach, and the country's first period was refused
(`MarketClearingInvariant`, `services/tiers.rs::price_market`). At the posted price nothing differs.

**Unmet demand is still seen.** A market's receipt counts what the bids could pay for at the posted price
(`demand_at_quote`). With a budget of the posted cost that is the whole need, as before, so what was asked
and not sold is still `priced_out` in `clearing/table.rs`; `recurring/prices.rs::unserved_by_product` reads it
for goods and `services/market.rs::quote` (`PricedOut`) for services. Test:
`a_short_need_raises_the_posted_price_of_the_next_period`.

**The price is the least one.** The price is the lowest at which the bids ask for no more than the offer.
With whole units that is just above `budget / (units + 1)`: for a household asking 100,000 units the price of
a market short by 2% is 1.0204 times the posted one, and of a market short by half 1.99996 times.

## Measured

Thirteen periods of the rebuilt country, three makers a home process, `COUNT_HOLDERS` on
(`the_mended_country_counts_the_parts_asked_for`; `COUNT_PARTS` takes "9" for this flag). People at work in
thousands; money in thousand millions of dollars.

| | a: parts 1 to 5 | e: a + budget | f: a + advance + budget |
| --- | --- | --- | --- |
| People at work, close 1 | 162,273.9 | 162,485.5 | 162,485.5 |
| close 5 | 134,849.4 | 146,017.7 | 146,316.4 |
| close 9 | 124,868.7 | 140,015.2 | 139,784.5 |
| close 13 | 118,052.9 | 135,084.1 | 136,602.6 |
| Goods made at close 13 | 142.185 | 161.973 | 170.606 |
| Services made at close 13 | 519.466 | 645.942 | 653.517 |
| Cash of the counties' service providers, close 13 | 835.039 | 909.586 | 900.188 |
| Cash of abroad's service providers, close 13 | 5,448.974 | 11,485.194 | 11,231.403 |

The money total is equal at every close and no period is refused. Close 13 is below close 9 in e and in f, so
neither was carried to 26 periods. With the budget people at work at close 13 are 14.4% more than in a, and
with the advance beside it 15.7% more. The fall goes on, slower: from close 5 to close 13, 12.5% in a, 7.5% in
e and 6.6% in f.

What the short markets took above the posted price, by the sellers' region and the moment. The figure is of
every buyer of the moment, businesses included at utilities and local services; the prints do not part them.

| Close | Counties: goods a / e / f | utilities a / e / f | local services a / e / f | Abroad: goods a / e / f | local services a / e / f |
| --- | --- | --- | --- | --- | --- |
| 1 | 4.878 / 4.878 / 4.878 | 12.353 / 5.979 / 5.979 | 14.803 / 16.658 / 16.658 | 0 / 0 / 0 | 0 / 0 / 0 |
| 2 | 54.495 / 57.778 / 57.778 | 2.119 / 1.510 / 1.510 | 7.886 / 5.568 / 5.568 | 4,214.300 / 0.285 / 0.285 | 50.101 / 0.874 / 0.880 |
| 3 | 40.632 / 42.584 / 43.563 | 33.190 / 6.644 / 6.659 | 21.754 / 25.208 / 25.164 | 5,328.355 / 3.201 / 2.870 | 380.682 / 212.920 / 213.067 |
| 5 | 23.167 / 17.127 / 16.683 | 61.885 / 18.555 / 18.567 | 40.729 / 66.807 / 64.418 | 5,713.794 / 75.920 / 67.890 | 798.616 / 378.450 / 431.672 |
| 9 | 51.842 / 42.551 / 44.539 | 34.537 / 16.981 / 15.441 | 12.590 / 14.908 / 14.989 | 6,412.741 / 123.486 / 130.015 | 342.129 / 208.702 / 217.316 |
| 13 | 44.193 / 46.940 / 41.268 | 38.579 / 15.358 / 19.187 | 16.203 / 16.862 / 23.155 | 5,912.595 / 0.186 / 8.261 | 373.093 / 416.433 / 506.697 |

Abroad's utilities took nothing above the posted price in a and e, and 40.299 at close 11 of f alone.

Abroad's households' services, asked and admitted:

| Close | Household services a | e | f | Housing a | e | f | Utility a | e | f |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | 4,517.861 / 4,326.365 | same | same | 345.660 / 345.660 | same | same | 181.248 / 181.248 | same | same |
| 2 | 4,462.418 / 849.144 | 4,412.978 / 4,161.293 | 4,412.984 / 4,161.293 | 318.269 / 56.969 | 318.269 / 318.269 | 318.269 / 318.269 | 171.011 / 23.435 | 171.011 / 171.011 | 171.011 / 171.011 |
| 3 | 4,666.184 / 1,057.125 | 4,332.829 / 3,951.657 | 4,332.827 / 3,951.658 | 310.108 / 48.761 | 310.108 / 310.108 | 310.108 / 310.108 | 174.455 / 19.818 | 174.455 / 174.455 | 174.455 / 174.455 |
| 13 | 4,000.472 / 1,061.908 | 4,831.177 / 4,438.691 | 4,880.935 / 4,487.672 | 258.580 / 50.750 | 306.138 / 306.138 | 307.870 / 307.870 | 156.236 / 20.712 | 173.060 / 173.060 | 169.028 / 169.028 |

The highest price over the posted one in a single short market (the ratio, and the share of what the buyers
could pay for at the posted price that was on offer):

| Sellers and moment | Close | a | e | f |
| --- | --- | --- | --- | --- |
| Abroad, households' goods (materials, one bidder) | 2 | 9.971 at 99.94% | 1.000598 at 99.94% | 1.000598 at 99.94% |
| | 13 | 41.174 at 10.89% | 1.001441 at 99.86% | 1.099220 at 90.97% |
| Abroad, local services | 2 | 1.465 at 99.20% (household services) | 1.008103 at 99.20% | 1.008158 at 99.19% |
| | 13 | 133.5 at 65.9% (leisure) | 156.3 at 78.1% (leisure) | 156.3 at 78.1% (leisure) |
| Counties, households' goods | 2 | 3,217,927 at 9.5% (consumer goods, 85 units) | 3,221,725 at 9.5% | 3,221,725 at 9.5% |
| | 13 | 92,086 at 79.1% (food, 254 units) | 56,097 at 69.8% (consumer goods) | 59,236 at 69.2% (consumer goods) |
| Counties, local services | 2 | 547.2 at 0.18% (leisure) | 326.0 at 0.31% (leisure) | 326.0 at 0.31% (leisure) |
| | 13 | 217.4 at 0.46% (leisure) | 589.4 at 3.8% (household services) | 218.1 at 12.4% (household services) |

Net payments of the counties to abroad (the counties paid abroad less abroad paid the counties, every kind of
settlement):

| Close | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| a | -28.205 | -6.048 | 3.052 | 7.468 | 21.309 | 3.195 | 10.756 | 13.718 | 12.782 | 10.717 | 13.753 | 10.698 | 14.321 |
| e | -28.043 | -6.049 | -21.308 | -0.239 | 9.846 | -9.791 | 7.730 | 10.240 | 10.171 | 3.075 | 0.777 | 11.296 | 3.161 |
| f | -26.074 | -3.885 | -17.846 | 1.045 | 11.455 | -0.127 | 9.544 | 10.961 | 12.222 | 14.577 | 0.263 | 16.521 | 2.989 |

What the figures show:

- *Where a need alone is bid for, the price follows the shortage.* Abroad's materials market, 0.06% short at
  close 2, sold at 9.97 times the posted price in a and at 1.0006 times in e. In f at close 13 it was 9.0%
  short and sold at 1.099 times. Abroad's households paid 4,214 to 6,413 above the posted price for goods at
  each close of a, and at most 243 in e.
- *The money of the later needs stays.* Abroad's households' services were admitted for a fifth of what was
  asked from close 2 in a, and for nine tenths and more in e and f. The cash of abroad's service providers at
  close 13 is twice a's.
- *Gouging remains where wants bid.* In the counties the short markets for consumer goods and leisure, and
  the highest ratios there, are about as in a. Those markets are small (tens to thousands of units, a dozen
  bidders). Read as: the bids there are rungs of wants, which the rule leaves with the purse less their
  reserves. That reading was not traced bid by bid.
- *Businesses bid as before* at utilities and local services, up to their limit prices.

## Consequences to weigh

- *A want of the same product still bids spare money.* A household's comfort or luxury of a product bids the
  cash beyond the posted cost of what is ahead of it in the other products. In a shortage of that product it
  pays the market's price with that money. The rule as ruled leaves this.
- *A need holds its budget.* See above: the unspent remainder of a need's budget in a short market does not
  pass to the wants of the same product in that market. It stays in the household's cash for the markets
  after it.
- *Small markets round hard.* A household asking a few units pays noticeably less than the shortage's ratio,
  because the price is the least at which the units asked fit the offer.

## Tests

- `rust/crates/babylon-material-circuit/src/clearing/ladder.rs`: six unit tests (the budget bounds the need,
  a budget above the purse, the posted price unchanged, a want of the same product, a need cut short, demand
  never rises with the price).
- `rust/crates/babylon-material-circuit/src/clearing/budget.rs`: the purse of a need.
- `rust/crates/babylon-material-circuit/tests/market_clearing/need_budget.rs`: a small world of three
  households and two needs, one short by 2% and one by half; the same without the flag; a household short of
  cash; the next period's posted price.
- `rust/crates/babylon-material-circuit/src/catalog.rs`: the flag writes version 23 in its place.

## Not built, not changed

- No limit price for households, no proportional split of a short purse.
- The want rungs' reserves, the order of paying, the clearing rule and the businesses' bids.
- No state field, no state wire change and no schema change.
