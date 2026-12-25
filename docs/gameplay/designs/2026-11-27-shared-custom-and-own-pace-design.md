# Shared custom and each place's own pace: design

**Date:** 27 November 2026. **Status:** approved by the Director on 27 November 2026 (ADR328:
"Approve as written (Recommended)"), after one check by an independent reader. The question of
section 6 is ruled: "Each seller sees its share (Recommended)". The plan is written from this text.

**In one paragraph.** A household buys each thing from several sellers: the sellers of its own place
first, each in proportion to what it can make, and what its place cannot serve from sellers with
room elsewhere. When a seller shrinks or shuts, its buyers' custom moves to their other sellers. And
every private job in the data is needed on day one: where a place has more or fewer workers of a
local trade than its own people need at the country's one recipe, its sellers work at their own pace
and their prices follow their own cost.

**Why.** The rebuilt country's first months were played on 27 November and did not hold (ADR327).
The builder's accounts are right for the country and for no single seller. With one seller a
household, 14% of the asks for care and schools, 11% of those for housing and 8% of those for power
land at sellers that cannot serve them while others stand idle; 283 of 703 shops are asked more
hours than they hold and 420 hold spare. The engine's rules then do what they were built to do with
a seller that is over-asked or idle: prices jump, plans are cut, people are laid off. The Director
ruled both remedies on 27 November: "Now, before the long run (Recommended)" and "Every job busy,
pace differs (Recommended)".

## 1. What the player sees

- On day one no clinic stands idle while the next one is overrun. Every job the data gives a place
  exists and is busy.
- When a clinic shuts, its patients are not stranded. The other sellers they reach take them, get
  busier, may raise their price, and hire if people there are looking for work.
- Rent, care and shop prices differ a little more from place to place than today, because a seller's
  price follows its own cost.
- Nothing else changes on the screen. A household's page still shows what it bought and what it
  paid, summed over its sellers.

## 2. Goals, and what this is not

**Goals.** The opening is at rest seller by seller: on day one every private seller and every shop
is asked what it can make, within a small rounding. No household depends on one seller where its
area has two. The rules ruled so far stay as they are, but for the one question of section 6.

**Not goals.** Sellers do not compete for custom by price or by growing: the rule "the cheapest
seller first" (ADR314, A4 in full) stays held, as ADR326 left it. Workplaces keep the fixed shares
over their providers that were built on 26 November. Public provision is not touched: it does not
clear by price (ADR312), and until the agencies are built a public body keeps its staff and pays
their cost (ADR327, S4).

**It would be a failure if** a household's money could be spent twice across its sellers, if the
shipped world's bytes moved, or if what a seller is asked or paid came to depend on the order of the
sellers' ids.

## 3. The rules

### Shared custom (ADR327, S1)

**C1. Rows by seller.** For each product a household account holds one row for each seller it
reaches. A row carries its opening share: the units a period the account takes from that seller at
the opening.

**C2. Whom an account reaches.** The sellers of its own place first. What its place's sellers cannot
make for it comes from sellers with room elsewhere in the product's area, the nearest first. The
area is its state for housing and for care and schools. It is the country for power, leisure and
offices' work, its own state before the others (the ruling of 26 November, ADR326 S5). Goods are
bought at the shops of the account's own place.

**C3. Never one seller alone.** Where a product's area has two sellers, an account reaches at least
two, if only for one unit a period.

**C4. The split.** Each period an account's ask of a product is split over its rows by weight. A
row's weight is its opening share while its seller could make what it could at the opening. It is
cut in proportion when the seller's people at work and machines could make less, and it is never
raised above the opening share. A seller that is shut weighs nothing. The others' parts grow in
proportion. The weight reads people and machines, never the seller's plan: a plan follows last
period's custom and would feed on itself. Units are whole: largest remainder, ties to the lower
seller id.

**C5. Each seller sees its share of the buyer.** The part an account asks of a seller carries the
same share of the money the account may spend on the product this period, and of what it holds back
for the things ahead in its list. The parts never add up to more than the account's money. A need as
a whole still bids with the household's whole purse; one short seller can take only its share of it.
This changes how an approved call works and is the Director's to rule (section 6).

**C6. What a seller cannot serve moves on.** What a seller could not serve of an account's part is
asked of the account's next sellers in the same period, with the money that went with it, as far as
they have room. So a need goes unmet only when all of an account's sellers are short.

**C7. Each seller's market clears as today,** at its own posted price, by the price rule of ADR312.
A business still bids only to its cost price.

**C8. One household, one record.** What an account bought of a product is the sum over its sellers;
the price it paid is the average by units. A need is met when the sum meets it. The benefit of a
household with no earner is what its needs cost at its own sellers' prices, by their shares (ADR326
S3).

**C9. The shipped world keeps every byte.** One row a product is the same arithmetic as today.

### Each place's own pace (ADR327, S2)

**P1. A seller's own pace.** A batch of a seller of housing or of care and schools, and an hour of a
shop, yields its own units. Its hours, its machines and its inputs a batch stay the country's. So
every job runs, and what the trade buys from other trades does not move.

**P2. By state, and by place for shops.** The pace is one figure for a state's sellers of housing,
one for its sellers of care and schools, and one for the shops of a place: what their buyers ask on
day one over what their people can make at the country's recipe. (ADR327 recorded the reading "by
shop for the shops". With custom shared among a place's shops by what each can make, one figure a
place is enough.)

**P3. The price follows the seller's own cost:** its own wage (rule O5 of the opening design) and
its own pace. Where a state has many of these workers for its people, each serves fewer and the
service costs a little more there. What a seller's own providers charge it stays the country's
figure in its price, as rule O5 has it today; whether that should change waits for the bench's
records.

**P4. Where the figures come from.** A recorder plays the opening's first period, reads what each
state's sellers and each place's shops were asked and could make, writes the pace, and repeats until
it rests. The table is committed beside the scenario and read by the compiler, as the opening's
census is written by its recorder and pinned by its digest. It is recorded again whenever the
numbers change.

**P5. Power, leisure and offices' work keep the country's pace.** They are sold across the country
and balance there.

## 4. Approaches

1. **Rows by seller (chosen).** The form already built for workplaces on 26 November, taken to
   households. Each seller's market, receipt and plan stay as they are. The shipped world is the
   case of one row. About ten engine files, as many readers of the stored world, and the compiler's
   dealing. Its risks are speed and the engine's row bounds: an account has several rows a product
   where it has one, so the household markets are counted, profiled and indexed as part of the work.
2. **One market for a product in an area.** Every seller of an area offers into one market and every
   buyer buys from it. It is what a player would read on a map, and it needs no splitting of a
   household's money. But it rewrites the clearing for every buyer, workplaces included, changes the
   stored receipts, and gives the shipped world a second path to keep byte for byte. It can be built
   later on top of rows if the map wants it.
3. **Split the household accounts** so that every seller has its own buyers. Not picked by the
   Director: about 13 times the accounts, and a closure still strands a household.

## 5. How we know it works

1. **Day one is at rest.** The test that plays the first periods asserts, for period 1: every
   private service seller and every shop is asked between 99% and 101% of what it can make, and no
   short market pays more than 1% above posted prices in all. The figures are those of the throwaway
   emulation of 27 November, which reached them by repetition.
2. **A seller shuts.** In the small world, a place with two clinics loses one. From the next period
   its patients are served by the other; no household's need goes unmet for want of a seller.
3. **A seller is short.** In the small world, one of two clinics can serve half of what it is asked.
   In the same period the other serves the rest, and the short one is paid no more than its share of
   each buyer's money.
4. **Nothing else moved.** The shipped world's bytes, and the digests of the adjustment bench's
   runs, are as they were.
5. **The long run** is then measured as the opening design asks (its section 8), and brought with
   its numbers. This design promises day one, not the long run.

## 6. For the Director

**Ruled on 27 November (ADR328, D5): each seller sees its share.** The question was how a need bids
when it has several sellers. The opening design's call 20, approved,
reads "A need still bids with the whole purse, as today." It was written when a household had one
seller of each thing. With several, there are two ways to read it:

- **Each seller sees its share (rule C5, recommended).** The need still bids everything the
  household has, split among its sellers by what it asks of each. A short clinic can take only its
  share of a patient's money, and what it cannot serve goes on to the patient's other clinics with
  the rest.
- **The whole purse at every seller in turn.** As the call reads to the letter. The first short
  seller a household meets in a period can take everything it has, and the sellers after it get what
  is left. Which seller that is follows the order in which the engine clears its markets, not
  anything a player can see.

**Calls made here, to check:**

1. **The own place first,** for every product, also for the three sold across the country: own
   place, then own state, then the rest. The Director's pick reads "the sellers it can reach, in
   proportion to what each can make". Reach is taken this way so that a household's clinic is in its
   own place where there is one, and so that an account has a handful of rows and not thousands.
2. **A seller that grows gets no more than its opening share** of a buyer. What a seller can make
   moves a row's weight down and back, never above the opening. New custom comes when another seller
   shrinks. Sellers do not yet win custom from each other.
3. **"What each can make" is its people at work and its machines,** not its plan.
4. **The pace is by state** for housing and for care and schools, as the question put it ("where a
   state has many of these workers for its people"), and by place for shops, which sell only in
   their place.
5. **The pace is recorded by playing the first period,** not worked out from the accounts. What a
   household's money reaches depends on prices, and prices on the pace; the engine already does that
   sum.
6. **Workplaces keep fixed shares.** A workplace whose provider shuts loses that part, as today. It
   is brought with numbers if the bench shows it matters.
7. **Public schools and hospitals** sit with private care in the data and sell in the same markets
   (the opening design's call 7: households pay for them). They get the pace with it; they keep the
   staff the data gives them. Whether they leave that trade is a question of the agencies' design.

## 7. Left to the plan

The first task counts and tries before anything is fixed: the rows and markets the rebuilt country
gets (the engine bounds purchase rows at 131,072 and a period's hand-overs of goods at 65,536), and
rule C5's rounding on the country's own first-period rows. Then: the shapes of the rows and of the
pace table; the ids of an order by seller; a household's list, which holds one seller a product
today; the readers of the stored world that join on one seller; the benefit amounts and the census,
which read one seller a product; the restart, which reads one shop a product; a shop's hours a unit,
which move in steps of about 2% today and must move finer; the order of the recorder and the
builder's own run, since the pace and the dealing move the tax each place collects and so the
figures behind "every place opens even"; and the speed of the household markets.
