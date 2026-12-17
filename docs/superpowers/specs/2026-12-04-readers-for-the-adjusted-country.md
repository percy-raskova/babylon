# Readers for the adjusted country: two designs

Date: 4 December 2026. Issue: PER-371. Status: design only; nothing here is built.

The adjusted country writes receipts of format 23. Five families are new: market clearings (tag 42), household
wants (43), household tiers (44), public programs (45) and adjustments (46). The tick, the stored records, the
economic flows and the staffing accounts read them. Two readers do not: the production projection, which feeds
the client's production panels, and the household report, which feeds the household panel of the money map.
Both still project a period of the adjusted country, but they show nothing of markets, wants, tiers or
benefits. This note says what each should show, in what record, and how large that is.

Both designs follow the rule the staffing accounts set on 4 December: a new field is left out of the record
when it is empty, so a period of a world without the adjustment keeps the bytes it has today, and a reader
that does not know the field refuses a record that has it.

Sizes are of the national country, counted in three closed periods by
`every_payment_of_the_adjusted_country_has_its_parties`: 167,430 want rows, 3,836 tier rows and 2,216 program
rows in every period; 2,821, 1,424 and 2,531 market rows; 25,541, 23,705 and 25,769 adjustment rows. A
projected row is JSON and costs about 250 to 400 bytes; nothing below is stored, every record is projected on
read.

## 1. The production projection

**What it should show.** The goods price account of a seller (`ProductionGoodsPriceAccount`) explains a price
by the old rule only: unserved demand, excess stock or cost pressure. With a market policy the price a buyer
paid is the market's, and three things happened that the account cannot say:

1. *The market.* For each seller, product and moment: the quote, the clearing price, the supply, the demand at
   the quote, the units sold, the bidders and those served (family 42).
2. *The seller's own step.* What it offered, sold and kept, and the gain it planned for the price it posted
   (adjustment kind 8); whether its price rested because it employed nobody (kind 4) or was raised to cost
   (kind 5).
3. *The workplace's standing.* The bound on hiring and what set it (kind 1), the stop rule's decision (kind 3),
   and a restart with its money (kinds 6 and 7). These belong on the site, beside staffing.

**Record shape.** Two additions, both optional and left out when empty.

- `CompletedGoodsPrice.market: Option<CompletedGoodsMarket>` with `moment`, `quote_micro`, `clearing_micro`,
  `supply`, `demand_at_quote`, `sold`, `bidders`, `served`; and `offer: Option<CompletedGoodsOffer>` with
  `offered`, `sold`, `kept`, `planned_gain`, `rested: bool`, `raised_from_micro: Option<i128>`. A seller with
  two moments in a period carries the later one; the earlier is in the receipts.
- `ProductionSite.standing: Option<CompletedSiteStanding>` with `hiring_bound: Option<{asked_hours,
  bound_hours, limit}>`, `stop: Option<{decision, quiet_periods}>`, `restart: Option<{passed, money_micro,
  batch_cost_micro}>`.

The service market account gains the same `market` field from the service rows of family 42. Equipment paid at
delivery needs no new record: `ProductionEvent` already carries deliveries, and the funding receipt (kind 10)
only explains money.

**Joins the projection must check.** A market row's seller and product must be a price account of the period;
`sold` must equal the units the receipts realised for that seller at that moment; the clearing price must be
the price of the period's purchases from it. A row that joins nothing refuses the period, as every other
family does.

**Size.** One market object for each priced product of each seller with a market: at most the 131,072 rows of
the family, in the three periods 1,424 to 2,821. With an offer or a standing from some of the 25,000
adjustment rows, at 300 bytes each, a whole-country snapshot grows by under 10 MB. The client never asks for
the whole country: the production panel reads one site, so a site's answer grows by a few hundred bytes a
product.

**What the client reads.** `production/readings.rs` builds the lines of the production panel from the price
and staffing accounts. It would add, under a product's price: "market cleared at X (quote Y); N of M bidders
served", and under staffing: "may hire to H hours (bound by Z)", "stopped: quiet for Q periods", "restarted
with M". `campaign_browser/state.rs` needs only the new fields defaulted. No panel is new.

## 2. The household report

**What it should show.** `HouseholdPeriodReport` (version 3) lists goods and services as needs: required,
purchased, consumed, unmet. A household of the adjusted country also buys wants in tiers when its money
reaches them, and may be paid a benefit. Today a want's purchase is missing from `goods` (it has no demand
row), and a benefit appears only as an unnamed public payment.

1. *The standard of living.* For each tier (comfort, luxury): the value wanted and the value bought (family
   44). This is the single line a player reads: how far up the ladder this household got this period.
2. *The wants.* For each want: tier, seller, product, units wanted and bought, the posted price and the price
   paid (family 43). Goods and services alike.
3. *The benefits.* For each program that names this household: the program's key and payer, the persons
   covered, and the money due, paid and unfunded (family 45). A layoff benefit shows the periods it has left
   from the record in the state's tail.

**Record shape.** Version 4 of the report; a version 3 reader refuses it. Three fields, each left out when
empty, so a household without them writes version 3's fields unchanged apart from the version number.

- `standard: Vec<HouseholdTier>`: `tier`, `wanted_micros`, `bought_micros`.
- `wants: Vec<HouseholdWant>`: `tier`, `seller_site_id`, `seller_name`, `good`, `unit`, `wanted`, `bought`,
  `posted_micros`, `paid_micros`.
- `benefits: Vec<HouseholdBenefit>`: `program`, `public_payer`, `covered_persons`, `due_micros`,
  `paid_micros`, `unfunded_micros`, `periods_left: Option<u8>`.

`income_support` stays as it is for the programs of older worlds; a benefit of family 45 is listed in
`benefits` and not twice. `cash.other_income_received.public_support` already includes the money and must
equal the sum of `paid_micros` plus the older support: the report checks that sum.

**Joins the report must check.** Each want row's money must be the household's settlements under the want's
order (the economic flows now bind these); each tier's bought value must be the sum of its wants at the price
paid; each benefit's paid money must be a transfer from the payer to the household in the period.

**Size.** The report is of one household account and one period. The counts give about 44 want rows
for each tier row (87 for an account, if each account with wants has both tiers): 15 to 35 KB more for such an
account, which the panel should list folded under its tier. Read for every account of the country (the devtools audit does this)
it is the 167,430 want rows, the 3,836 tier rows and the 2,216 program rows once each: about 45 to 70 MB of
JSON a period, and it is streamed, not held.

**What the client reads.** `money_map/household.rs` draws the household panel from this report. It would add
a "standard of living" bar for each tier (bought over wanted), list wants under the needs with the price paid
beside the posted price where they differ, and name each benefit with what was due and paid, marking an
unfunded part. The class reading (ADR342) already places receipts on household nodes and needs no change.

## Order and cost

The household report is the smaller piece and the one a player sees first: one record version, three joins,
one panel. The production projection touches three accounts and the site, and its market join needs the
moment of each purchase, which the receipts carry only through the market row itself; it should follow.
Neither needs SQL, a migration or a change of stored bytes.
