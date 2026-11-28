# The world outside: traders and agents: design

**Date:** 28 November 2026. **Status:** APPROVED by the Director on 28 November 2026 ("Approve as
written (Recommended)"; ADR334), with that day's rulings folded in (section 8). Its frame is ADR333
(rulings W1 to W6). It rests on Amendment AN (ADR329),
ADR331, ADR313, ADR314, ADR322, ADR323, ADR326 and the porch record of 25 October. Nothing is built
from it before the shared custom plan's last tasks. Each rule is marked RULED (the Director's pick
or words), DELEGATED (handed to the gameplay compass, adjudicated by the lead) or the lead's call.
Section 7 lists the calls; the Director may correct any of them. Facts about the code and the data
were read on 28 November at commit `b0811408b` and in the reference database.

**In one paragraph.** The world outside the country stops being twelve economies and becomes a cast.
Each named state and the European Union is a government with a card: who holds it, what it sells and
buys, its wage, the hours behind its goods, its four purses, its arms, and where its surplus goes.
Each period it may sell or buy more or less, put a tariff or an embargo on the country's goods,
seize what owners abroad hold, buy machines, crack down on its movement or give way, start a war, or
wait. A liberation movement abroad is an organization like the player's, and when it can pay for it,
it may rise. The rest of each region trades by a fixed rule, no dice. Every act is news a period
ahead and lands at home through doors the engine has: border prices, exporters' orders, the hours
ledger and, with the agencies, Washington's answer.

**The Director's words.** The direction, 28 November: "international trade and other countries are
complex and large enough that we can outsource that to the decision probability model imo for more
emergent engaging gameplay dynamics". Then, on how real the cast should be: "Lets keep in mind this
is a game and we want it to be engaging, dynamic, and entertaining with a degree of realism: what
should we do?" And a few minutes later: "internatnional t trade is one of those areas we can have
creative interpretationsw ith".

## 1. Why now, and what the player gets

Today the twelve regions abroad are coarse economies: one workplace a trade, and one household
account for each region's whole population (`opening/external.rs`, `add`). They are 132 of about
7,700 workplaces that hold machines, so cutting them barely speeds a period up (the lead's
correction of 28 November). What they cost is weight: they stand for everyone outside the country,
with 23 times the country's need for food and 18 times its machines in period 1; the country's
numbers must balance against all of it, and the opening's worst shortages are there (counted on 28
November). And nothing abroad decides anything: no ruler cuts output, no movement takes power.

With traders the weight goes and other countries become actors with faces: Riyadh cuts what it
sells, El Salvador's movement strikes, China answers a tariff. Each is news before it lands, and
each reaches a price, a plant or a payroll at home. The porch record's three ways for the player
(choke the arms corridor, fight over the border valve, split protectionists from importers) get
something to act on, one piece at a time (X26).

## 2. It would be a failure if

- a screen showed the rent, a rate, a coefficient or a formula (research 15 header; research 07 Part
  IV ruling 6), or one scalar stood for extraction or solidarity (research 07 ruling 2);
- the world were drawn as a map (ADR057), or the player played as a foreign state (porch record);
- an ending let the core's workers lead (research 15 section 13; research 06 section 5);
- Israel steered the United States: the arrow runs one way (porch record, section 9);
- the model set a price, a storm or what masses do, or a pooled region rolled (Amendment AN);
- the rent were a figure play cannot move, or fell by itself (Article II; research 07 ruling 8);
- growing richer meant a state stopped being drained (research 15 Part VI: no convergence story);
- a state's kind were a label its own accounts do not bear out (Article II);
- taking power were a rolled outcome and not an attempt settled by what each side fields (AJ);
- the engine judged an intervention in the verb and not by its incidence (research 15 section 9);
- a card claimed an authority its data lacks (Article IV), or the game said why an actor chose.

## 3. What exists today

- **The engine is blind to place.** No engine code matches on a foreign location; a location is a
  label compared for equality. The economy abroad is built by the opening builder alone
  (`opening/external.rs`, `markets.rs`, `dealing.rs`, `equipment.rs`).
- **No border.** No inflow from outside, no recurring export sink, no money sink. Money has one
  issue, the opening (`MonetaryBook::open`), and `conserved` refuses any change at close. The one
  way goods leave at a buyer is the finite sink, whose orders exist only at the opening.
- **Twelve places**, foreign transport nodes joined to ports; the transport reference, the policy
  and the audit refuse any other count. Six goods and services cross, bought by shops and
  workplaces, never by households.
- **Wages abroad** are Designed fractions of the United States wage (Canada 8333 basis points, China
  4166, Sub-Saharan Africa 1666). Two claims cross the border: Wayne's car plants to Japan, and
  Canada's site to Wayne (`financial.rs`).
- **Data.** For every named state, United States goods trade in dollars by month, 2010 to 2024; a
  split by product for Canada and Mexico only; a tier per country; one global and one regional
  series of unequal exchange; no wages, hours or services abroad.

## 4. The rules

### Part one: the cast

**X1. The player reads "El Salvador signs", never "Latin America decides".** RULED (W2): "Only
actors that are one authority in life roll". The actor is the government node; the book it steers is
its country's border book (lead's call). A pooled economy never rolls (Amendment AN). The first cast
is twenty-three states and the European Union, twenty-four cards (RULED, section 8, points 1 and
5): Canada, Mexico, China, Russia, India, Japan, Iran, Israel, Saudi Arabia, Bahrain, El Salvador,
Taiwan, Ukraine, Australia, New Zealand, Cuba, Venezuela, the Philippines, Yemen (the government in
Sanaa), Egypt, the Congo, the Republic of Korea and the DPRK. The EU acts "for its
trade", so its menu holds trade acts only (made by the drafter).

**X2. Where no state is named, goods still come and go: the rest of each region is a trader without
dice.** The lead's call, reading W1 with W2 (ADR333, lead's reading 1). It sells what is ordered up
to its capacity at its cost, and spends on the country's goods all it received the period before, by
its basket's shares (X4); it never acts, so it never holds money back. No curve, no turning point
(Amendment AM). It is where the cast's surprises are not.

**X3. A state is a card the player can read, not an economy.** The lead's call, inside W1. A book of
about a dozen figures, held as exact stocks: who holds its government (X6); its people (from the
repository's population reference); its wage an hour; the hours behind a unit of each product it
sells; its capacity and its basket by product; its four purses (X4); how the surplus on its sales is
shared (owners in the United States and in other states, its own owners, its rulers' cut, its
working people); its owners' claims in other books (X8); its money rows with other traders (X13);
its arms held (X18); its movement's members, hours and money. Nothing else exists abroad. DELEGATED
in its reach: "a cast of characters, not a model"; real names, dollar totals and directions; all
else Designed.

**X4. Every purse spends what it received.** The lead's call. A card has four purses: its working
people's, its owners', its government's, and its movement's where one exists. Money the country pays
a trader is split by the card's shares: wages to its people, the surplus to its owners and to owners
abroad, the government's take. The share of owners in the United States is paid into the country
each period, profit brought home, which the hours ledger and the pay fight already read; another
state's owners are paid purse to purse. Its people buy food and consumer goods, its owners machines
and offices' work, its government arms and what it runs on: each purse spends on the country's goods
what it received the period before, by its basket's shares, unless an act holds it back (a reserve;
the country's exporters lose orders). So the world outside steadies the country. A crackdown is paid
from the government's purse (its forces' wages, to its people's purse) and wears its arms; dues come
from the people's purse. The opening is the only issue.

**X5. The figures move with play, and the rent is counted, never typed.** The lead's call. Wages
rise when a movement wins and fall under a crackdown. Hours a unit fall when a state buys machines.
Capacity grows when owners invest and shrinks under war, blockade or strike. Shares change when a
state nationalizes, signs a deal or changes hands; the holder does not change with them (X6). Each
period the engine counts the hours a state's sales carry against the hours it gets back (the
engine's hours in what its purses buy). W1's assumed figure is the hours a unit; the rent is a
result. It keeps "Phi is a residual" (research 15), "Stop paying and it falls" (research 07), and no
convergence story: a state can grow richer and still give more hours than it gets.

**X6. Who holds a state is a fact, and it changes only when the government changes hands.** The
lead's call. A government is held by its own owners, by rulers who live on a cut of what leaves the
country, or by its working people through a movement: a fact, like who governs a city. It is set at
the opening (Designed; ruled in section 8, point 1) and only a rising that wins writes it (X20).
Seizing, a deal or an investment change the book, never the holder.

**X7. A state pursues what the class that holds it takes in a year.** RULED (W4): "A core state: the
profit its owners bring home. A comprador state: its rulers' cut of what leaves the country. A
rival: its own owners' profit. A people's state: the hours its working people get back. A state
changes its aim only by changing hands." The lead's call: the aim follows the holder. Its own
owners: their profit, at home and from abroad. Rulers on a cut: their cut of what leaves. Working
people: the hours they get back. W4's four names stand: a core state and a rival are both held by
their own owners and differ in what their books show, not in the aim's rule (X8). Counted from the
card (made by the drafter): profit and the cut are shares of the surplus on sales, with what claims
bring in; hours back are the engine's hours in what the purses buy from the country, plus the card's
hours in what is kept at home.

**X8. The player reads core and periphery in the books, and no rule reads them.** The lead's call.
They are what the books show each period, in countable things: hours given to the country and got
back; profit its owners bring home from other books and from workplaces in the country; profit
owners abroad take out of its sales; whether it makes machines. A dossier may say "its owners draw
profit from four other states". At the opening every state gives the country more hours than it
gets, since its wage is lower: the picture from inside the United States, not what makes a state
core. A state shows
as core when its owners bring profit home from other books: Canada, Japan, the EU, Australia and New
Zealand open with such claims (Designed money rows between traders; Japan's on a Wayne plant exists
today). Only sums and ratios of sums are shown, so pooling changes nothing. ADR165's "static label
set at campaign start" is superseded (RULED, section 8, point 6).

**X9. A patron pays, and the arrow runs one way: Israel is held by its settler owners, and
Washington pays from the first period.** The lead's call. A patron's grants and arms are rows
between two books; the settler owners' aim is what they take, grants included. Until the agencies,
Washington's row is a declared program row from the federal account, a published figure used as a
Designed number, paid every period as today's programs are; then it becomes an act on a federal
body's menu, by its own aim. A state paid mostly by such rows shows as its patron's franchise, a
reading like core (X8). Israel's acts can start a fight and put a request on Washington's desk,
which answers by its own aim (ADR331); no act of Israel's moves a United States body: "never the
reverse" (porch record, section 9). RULED: "A fifth name: the franchise (Recommended)".

### Part two: the border

**X10. Goods cross at a border account, with receipts the player can count.** The lead's call: the
second shape of section 6. A trader's offer is a declared inflow at the border and its order a
declared outflow, each with a receipt. The purses are in the game's book, the opening their only
issue. Border stock is carried at the card's cost (hours a unit times wage), with a declared
border-receipt credit. The material balance and the audits gain two border columns. The twelve
foreign places stay as gateways with routes, so the count of twelve holds; named states are carved
by ADR165's disjoint taxonomy (Q4), each country in one trader, each trader with its own id and
financial domain (made by the drafter).

**X11. What crosses stays what crosses today.** The lead's call. Food, consumer goods, materials,
resources, machines, and offices' work between businesses (ADR326 S2). Arms are equipment, which
already crosses; no new product (X18). Households buy at their own shops; shops and workplaces buy
at the border. An import carries its card's hours into the hours ledger, flagged as never measured,
by the field design's precedent (ruling 18).

**X12. A state chooses amounts; the engine sets the price.** The lead's call. A menu is a finite
list of declared amounts and deeds, and never names a price. The engine prices a trader's goods by
its rule for every seller: cost first (the card's hours a unit times its wage), then the
short-market rule (ADR312; ADR314 A1). So "Saudi Arabia cuts what it sells" raises the price at the
pump through the market, and no model sets a price (ADR329, forbidden item 7).

**X13. The opening starts from what each state really trades with the country, and a state under
embargo still has a purse.** The lead's call. A trader's size is its share of two-way goods trade
with the United States in dollars, from the repository's own 2024 trade reference (the EU summed
from its members); the builder reads it, the compiler takes the result, no test reads the data
drive. Product character is Designed. Each book opens balanced in money; the real deficit waits for
credit and the public debt; the card shows the real figures as the record of 2024 (Article IV).
Trade among traders is money only: declared rows, purse to purse, each period (Iran sells to its
region and to China, as a row; no goods are simulated), Designed, each with a record. So an
embargoed state can act, and its acts reach the country through the traders it touches.

**X14. Work moved abroad buys capacity in a state.** The lead's call. A company that moves work
abroad (ADR314 A19, A20) buys capacity in a state: it can sell more of that product, at its hours
and wage, and owns that share of the surplus, paid home each period (X4). "Core-owned workplaces
abroad" and the claim on the Canadian plant become such shares; Japan's claim on the Wayne plant
stays, paid into Japan's book (made by the drafter). "Work moved abroad" stays a named payer in the
pay fight, read from these shares (ADR323 F9).

**X15. A book counts people, and nothing yet moves them** (lead's call), so the border valve can
close when migration is built (Article VI). **X16. The dependencies stay simulated**, inside the
country's circuit (ADR333, reading 3). **X17. The shipped world keeps every byte**.

### Part three: the acts

**X18. Each state has a short menu of loud acts, each with a cost, and "wait" always open.** The
lead's call, from the DELEGATED "few, loud acts, each felt at home". First lists, keyed by the
holder (X6), to be cut or grown in the plan:
- any state: sell or buy a step more or less of a product; a tariff or an embargo on the country's
  goods; hold a purse back; seize what owners abroad hold; buy machines or arms; default (when debts
  exist); crack down on its movement, or give way (a wage step up);
- held by its own owners: invest in another state; arm a government or a movement;
- held by rulers on a cut: sign a deal (more to owners abroad for money now); ask for arms;
- paid by a patron's row: start a fight with a neighbour (a burden on its capacity, a request);
- held by its working people: delink (sell less abroad, keep its own market).

A tariff moves money from the buyers' purses to the government's: buyers afford fewer units, the
government buys other things. Arms are machines held for force: equipment for a government or a
movement, held on its card as a stock that wears, made by the country's machine makers (the porch
record's Midwest arms plants) and by states whose owners make machines. "Arm a government" is an
order of equipment paid by the patron and delivered to the client's card; a stoppage at home bites
because the equipment never leaves. "Buy machines" names its seller; between two traders only money
moves (made by the drafter), and the units come off the seller's capacity. Seizing writes off the
owner's claim through retained earnings. Every act needs a purse that can pay.

**X19. A movement abroad is an organization with its own menu, hours and money.** RULED (W3): "a
single organization with its own menu, hours and money, as yours is". The lead's call: it grows by
organizing (hours and money at a declared cost, members gained), strikes (a period's capacity lost
in one product), and loses by crackdown, paid from the government's purse and wearing its arms. No
population abroad is rolled (forbidden item 1; Amendment AM). Members never exceed the card's
people; hours are declared, dues come from the people's purse (made by the drafter). No side is
privileged (ADR184).

**X20. A rising is an attempt, counted in force: hours under arms.** The lead's call, inside W3
("taking power is one of its acts"). "Rise" is open only when the movement can pay. Each side fields
hours: the movement its members' hours, the government the hours its purse can pay at its wage.
Hours count only as far as there are arms to equip them, at a declared rate, as the engine limits
every workplace's output by people and by machines. The side that fields more force holds the
government; if they are level, the government holds. Nothing else is compared; nothing guarantees
either result (Article III). Arms that never left a plant or a port never arrive.

**X21. War and blockade are acts of states; only nature rolls a storm.** The lead's call. They act
on a named neighbour's capacity or a route. An event no actor chose stays a natural-hazard storm
(Amendment AN) and authors no shortage (Article III).

**X22. With the model off, each state takes what its own ranking puts first.** RULED (W5): "until
then each state follows its own ranking": the open act that brings most by its aim for its cost
(dice design A7). The lead's call: for a market act (sell a step less, a tariff, an embargo), what
it brings is the engine's own what-if: the period just closed, the same markets and orders, this one
act applied. No forecast, no second model: the preview Article III asks of every action, and what
the actor's sheet tells the decision model. The plan probes it first on one market; if it cannot be
carried, market acts are valued at last period's prices, and a cut ranks first only when the
decision model picks it. The game is whole without the model.

### Part four: what the player sees and does

**X23. Every act abroad is news a period before it lands.** The lead's call, from the DELEGATED
"news a period ahead": a vote or an order when it is rolled, landing a period later (ADR329 S2: read
at N, roll in N+1, act in N+2). With the model off the ranking takes the draw's place.

**X24. The cast lives in the Wiki and on the rail.** The lead's call. Each card is a dossier; states
sit on the rail at the map's edge (ADR317). No world map. Only countable things show: shipments,
prices, orders, layoffs, strikes, arms that left a port. Shares show as dollars paid to each class
this period, wage and hours as the period's totals, never as percents or rates.

**X25. Every act lands at home through doors the engine has** (lead's call; DELEGATED): import
prices; exporters' orders; profit brought home (X4); the hours ledger, where the bribe grows or
shrinks (ADR322 H4; ADR331 R3); and, with the agencies, Washington's budget and arms orders.

**X26. The player first reaches abroad by a stoppage at a plant that makes what is being sent.** The
lead's call. With step 1 the player reads the cards and the rail and pays import prices that follow
the cards' wages; no state acts. Steps 2 to 4 come after the pay fight's first part, which gives the
stoppage at a workplace (section 11), so no act abroad is shown without an answer. A blockade of a
route or a port is a later piece (the transport design), not promised here; the border valve is shut
until migration (X15). When dearer goods hit, the player splits protectionists from importers. A
wage demand that does not name the periphery enlarges the rent, and the screen shows who paid
(research 06 section 6; ADR323 F9).

**X27. An organization has a plain name in the rules, and the narrator may give it a face.** RULED:
"By place and kind (Recommended)", and the Director's words of the same hour: "the LLM can invent
names and what not for the various organizations on an ad-hoc basis". The lead's reading under the
law: the rules, the engine's state and the sheet the decision model reads know a movement by its
place and kind ("the movement in the forest belt"), in the game's own words (ADR329, forbidden
item 6). The first time an organization is shown, the narrator may invent a name for it, and the
like (a slogan, a banner, a leader's name). That is display only, kept with the campaign so the
Ticker and the dossiers agree, and never in the hash. With the narrator off the plain name shows.
An invented name is never a real organization's; the plan gives the check.

## 5. What the player sees and does: three stories

Sketches of the form, once steps 2 to 4 are built. No name or figure here is a measurement.

**An output cut.** The rail shows a vote in Riyadh: next period Saudi Arabia sells a step less of
resources. It lands: fewer tankers reach the ports, the price of resources rises in the short
market, and refiners and every shop that sells fuel pay more. In a plant that buys resources, sales
no longer cover costs, and by the firms' own rules it lays off a shift. The Ticker shows the
shipments, the price and the layoffs, never why Riyadh chose. Importers and the plant's union now
want different things, and the player can split them. With the model off this happens only if the
what-if ranks the cut first (X22).

**A comprador government asks for arms.** El Salvador's movement organizes and strikes in its ports.
The government cracks down, paying its forces and wearing its arms, and asks its patron for more.
Washington orders equipment for it from a plant in Wayne. The player's organization calls a stoppage
at the plant. The movement rises; the count is made in force, each side's hours as far as its arms
equip them, and the equipment never left Wayne. The movement holds the government; its aim becomes
the hours its working people get back, and it may delink. It could have been crushed. This needs
step 3, the agencies and the pay fight's first part. A blockade of a rail line or a port is not in
it: that waits for the transport design.

**A rival answers a tariff.** A tariff on goods from China is won through offices (ADR165; until the
electoral design the road shows closed, and a scenario may open with one). China answers with a
tariff on the country's goods, moving money from its buyers' purses to its government's, and an
order of machines from Japan's makers in place of the country's. Machine makers in Michigan lose
their export orders and lay off by their own rules. China's hours a unit fall, its goods stay cheap,
and it still gives more hours than it gets back. Protectionists and importers at home fall out, and
the screen shows who paid.

## 6. Approaches considered

Keeping the regions abroad simulated was the other option; the Director ruled it out (W1). Three
shapes of the border were weighed:
1. **Shape A: a site with no labor and no inputs, with declared capacity.** But every process needs
   labor (`validate_processes`), labor pairs with output by `zip`, zero cost may upset the step down
   to cost price, and goods bought have no way out: they pile up at the site.
2. **Shape B: a border account with border rows (chosen).** One new inflow and outflow, each with a
   receipt, the purses inside the book. It touches inventory, valuation, the material balance and
   the wire's version, but answers both directions and leaves the workplace rules be.
3. **Shape C: the finite sink for exports.** Its orders exist only at the opening, the seller must
   be a shop at the same location, and the trade audit would not see exports.

**Rejected: a table of fixed figures, moved by events.** Cheap and legible, but play could not move
the rent, and Article II forbids it: "Designers must not use theory as a license to hard-code an
answer for play to discover."

## 7. Calls made here, to check

**The lead's calls (with the delegation and ADR333's readings).** 1. W1 read with W2: the traders
that roll are named states and the EU; a region's rest does not. 2. Under W2 a named state's orders
are acts on its own menu, under Amendment AN as signed. 3. DELEGATED: nothing fetched now; a cast
with faces, no map, no exchange rates, no books abroad beyond four purses; real names, dollar totals
and directions; all else Designed (X3). 4. A card of a dozen figures held as exact stocks; no
workplace or household abroad (X3). 5. The figures move with play; the rent is counted from the
books (X5). 6. A patron's grants and arms are rows between two books; Israel reads as the franchise
(X9). 7. The actor is the government node; the book is its country's border book (X1). 8. Amounts
are acts; prices are the engine's (X12). 9. The rest of each region trades by a fixed rule, without
dice (X2). 10. Movements grow and lose by their own acts and the state's, with costs (X19).
11. A rising is settled by what each side fields, counting arms that arrived (X20). 12. The border
is shape B; the twelve places stay as gateways (X10). 13. What crosses stays what crosses today
(X11). 14. The opening from real trade in dollars, read from the repository's own reference; books
balanced; the deficit waiting for credit (X13). 15. Capital abroad is a share in a state's sales;
"work moved abroad" is read from it (X14). 16. A book counts people; no rule moves them (X15). 17.
The dependencies stay simulated, and the shipped world keeps every byte (X16, X17). 18. The menus of
X18 are first lists. 19. War and blockade are acts; storms stay nature's (X21). 20. News a period
ahead; the Wiki and the rail; doors at home (X23 to X25). 21. The machines' orders design follows
this one (ADR333, lead's reading 6). 22. The porch record and ADR165's tariffs by legislation stand
(ADR333, lead's reading 4).

**Made by the drafter.** 23. The EU's menu holds trade acts only, from "for its trade" (X1). 24.
Working people's hours back: the engine's hours in their purchases plus the card's hours in what
they keep at home; profit and the rulers' cut are shares of the surplus (X7). 25. Real dollars set
shares of the country's balanced trade; the card shows the real figures (X13). 26. Japan's claim on
the Wayne plant stays, paid into Japan's book (X14). 27. The twelve places keep the count of twelve;
states are carved by ADR165 Q4 (X10). 28. "Buy machines" names a seller; between two traders only
money moves (X18). 29. A movement's members never exceed the card's people; hours and dues are
declared (X19). 30. A trader is not a firm under forbidden item 17, so its amounts may roll
(section 8, the lead's calls). 31. ADR331 R2 and W2 share one test, one authority over a
territory (section 9).

**Made by the lead on review of the draft.** 32. Australia and New Zealand are two states, from the
Director's words of 21 November; ADR314's call that made them one region is superseded (X1). 33.
Every card opens with the country's own hours a unit and its own wage (section 8, point 3). 34. A
carved state's opening wage is a new Designed figure in twelfths of the United States wage, as
today's regions have (section 8, point 1). 35. A movement is named by place and kind, never by a
real organization's name (section 8, point 4).

**Made by the lead after the builder check.**
36. Who holds a state is a fact, changed only by a rising that wins; the aim follows it (X6, X7).
37. Core and periphery are a reading of sums and drive no rule; core shows by profit home (X8).
38. Arms are equipment held for force, a stock on the card that wears; no new product (X18).
39. The ranking values a market act by the engine's what-if, probed first, with a fallback (X22).
40. Four purses; every purse spends what it received; a tariff moves money between them (X2, X4).
41. A rising is counted in force, hours under arms; level means the government holds (X20).
42. Washington's row to Israel is a declared program row from the first period (X9).
43. Trade among traders is declared money rows, so an embargoed state has a purse (X13).
44. Step 1 first; steps 2 to 4 after the pay fight's first part; no blockade promised (X26).
45. The builder's minor answers are taken (X3, X10, X13, X18, X23, X24; section 10).

## 8. Ruled by the Director on 28 November

The draft brought seven points. All are ruled (ADR334), each by the option recommended. The
Director also added states and a direction in their own words.

**1. Who holds each state at the opening, and its wage.** RULED: "As proposed (Recommended)", for
the first sixteen cards (fifteen states and the European Union) and then for the eight states
added. The wage is a share of the United States wage.

| State | Held by | Wage | Note |
|---|---|---|---|
| Canada | its own owners | 10/12 | |
| Japan | its own owners | 11/12 | its owners hold a claim on a Wayne plant |
| European Union | its own owners | 11/12 | trade acts only |
| Australia | its own owners | 11/12 | |
| New Zealand | its own owners | 10/12 | |
| China | its own owners | 5/12 | |
| Russia | its own owners | 5.5/12 | |
| Iran | its own owners | 3/12 | under embargo |
| Taiwan | its own owners | 7/12 | armed by Washington |
| Republic of Korea | its own owners | 8/12 | makes machines; armed by Washington |
| Venezuela | its own owners | 3/12 | under embargo |
| Yemen (the government in Sanaa) | its own owners | 2/12 | blockades the route; under embargo |
| Saudi Arabia | rulers on a cut | 4/12 | |
| Bahrain | rulers on a cut | 4/12 | a movement opens |
| El Salvador | rulers on a cut | 2.5/12 | a movement opens |
| Mexico | rulers on a cut | 3.5/12 | |
| India | rulers on a cut | 2.5/12 | a movement opens, in the forest belt |
| Ukraine | rulers on a cut | 3/12 | paid by patrons |
| The Philippines | rulers on a cut | 3/12 | a movement opens |
| Egypt | rulers on a cut | 3/12 | a patron's arms |
| The Congo | rulers on a cut | 2/12 | a movement opens |
| Israel | its settler owners | 10/12 | the franchise; a movement opens in Palestine |
| Cuba | its working people | 3/12 | under embargo |
| DPRK | its working people | 3/12 | under embargo |

With the pick the Director approved this reading: "A state held by its own owners pursues its
owners' profit, at home and from abroad, so your core and rival share one aim and differ in what
their books show." At the opening the books are expected to show Canada, Japan, the EU, Australia
and New Zealand as core, by the profit their owners bring home; China and Russia as rivals; Israel
as the United States' franchise; Cuba and the DPRK as people's states; the others as drained. The
rest of each region keeps its region's wage of today: the rest of Europe 7/12, the rest of Latin
America 3.5/12, the rest of West Asia and North Africa 4/12, Sub-Saharan Africa 2/12, the rest of
Asia and the Pacific 4.5/12.

**2. Israel.** RULED: "A fifth name: the franchise (Recommended)": "Its dossier says franchise of
the United States, the porch record's own word. Its aim is what its settler owners take, grants
included. Any other state paid mostly by a patron shows the same way." (X9.)

**3. What makes an import cheap.** RULED: "Same hours, lower wage (Recommended)": "No new figures.
Every hour abroad counts as an hour at home on the ledger, and the bribe is the gap in pay." Every
card opens with the country's own hours a unit, product by product (its sum of hours over its sum
of units, never a mean of workplaces' rates), and its own wage. Hours a unit fall only when a state
buys machines. The database's two series of unequal exchange are comparison cases, never inputs.

**4. Movements.** RULED: "By place and kind (Recommended)": "The game then never speaks in the name
of a real organization, and you may add, cut or rename any." One opens wherever the cast holds a
fight: against the occupation in Palestine, in El Salvador, in Bahrain, in India's forest belt, in
the Philippines and in the Congo. The Director then wrote: "the LLM can invent names and what not
for the various organizations on an ad-hoc basis" (X27).

**5. Further states.** RULED: all four groups offered (Cuba and Venezuela; the Philippines; Yemen
and Egypt; the Congo), and in the Director's own words: "Korea, DPRK, KSA, India,". Read by the lead
and left uncorrected by the Director in the follow-up: Korea is the Republic of Korea and the DPRK
the north, both new; Saudi Arabia and India were already in the cast. Who holds each is in the table
of point 1.

**6. The readings.** RULED: "Read from the books (Recommended)": "Core and periphery are read each
period from the books and drive no rule; who holds a government is a fact that play changes. I
record that Article II is met without an amendment, that the fixed labels are superseded, and that
heights abroad are drawn from the cards' declared hours, shown hollow as unmeasured."

**7. The design.** RULED: "Approve as written (Recommended)". The question said, and the pick
approved: "The border, the cards and the rebuilt opening are built first. States begin to act after
the pay fight's first part, when you have the stoppage at a plant to answer with."

**Still the lead's calls, for the Director to check at any time:** every call of section 7 that no
point above rules. Two were raised as conflicts in drafting and stand as calls: the dollars of 2024
set each trader's share while every book opens balanced (X13); and a trader is read as no firm
under forbidden item 17, so its amounts may roll while the engine sets its price (X12). A state its
own owners hold that makes no machines (Iran, Venezuela, Yemen) takes its owners' profit as its
aim and shows as held by its own owners.

## 9. The earlier records, sentence by sentence

| Record | Verdict | How |
|---|---|---|
| ADR313 authority (foreign corporations as demand) | read again | traders' orders |
| ADR313 O1 (claims on Wayne's and Canada's plants) | half superseded | X14; Japan's stays |
| ADR313 O2 (a region pays a fraction of the wage) | superseded | the card's wage (X3) |
| ADR313 O6, O11 (trade balanced in money; by product; job mix) | read again; jobs gone | X13 |
| ADR313 calls (tiers abroad); opening design (households, bands abroad) | superseded | X3, X4 |
| Opening design (pushed runs: routes, import shares) | stands | |
| Short-market design, "Abroad" | superseded | cheapness from the card's wage (X12) |
| ADR314 authority; A20; one rule everywhere; workplaces abroad; A19 | superseded; A19 read | X14 |
| ADR314 one money, no exchange rates; A22; tariffs still open | stand | X18, X21 |
| ADR314 machines (anyone may buy; core and rivals make) | stands, read again | X18 |
| ADR314 finer map of states; comprador states | read again | W2 is that map (X1) |
| ADR314 call (Australia with New Zealand one region) | superseded | two named states (X1) |
| ADR326 S2, S6; ADR322 H4, the note on the bribe; ADR323 F4 | read again; S6 hours gone | X11 |
| ADR322 open question (hours by origin abroad) | superseded | closed by W1 |
| ADR322 "show the payer"; ADR323 F9; pay-fight reserve army | read again | X4, X14, X15, X26 |
| ADR323 authority (ledger cannot tell a rise paid from abroad); ADR331 R3 | stand | |
| ADR317 R21; the height; sum to zero; field design hours abroad | superseded in hours | point 6 |
| ADR317 rail; field design "never measured", "colour is money" | stand; read again | X11, X24 |
| Porch record section 9 (blocs and four actors) | read again | W2 widens the four (X1) |
| Porch record (never Canada; Israel's arrow; move 3) | stands | X9, X26 |
| Porch record moves 1 and 2; delinking; fork 1 | read again | states, movements (X18) |
| Research 15 section 5 (Phi no input); section 11 (the wage ratio) | read again | X5 |
| Research 15 section 2 (trade dollars create no capacity) | superseded | a card's capacity |
| Research 15 Part VI; section 13; research 07 rulings 2, 8 | stand | X5, X8, section 2 |
| ADR055; ADR165 Q1 (attributing the rent) | read again | counted per book (X5) |
| ADR165 Q3 (Mexico belongs to Latin America) | superseded | Mexico rolls (W2) |
| ADR165 Q4 (disjoint taxonomy); directive (tariffs by law) | stand | X10; story 3 |
| ADR165 item 1 (static label set) | superseded | X6, X8; point 6 |
| ADR162 (periphery worker abroad); GDS W-D | superseded | a movement strikes (X19) |
| ADR184 R5 (tribute income) | read again | the franchise's grants (X9) |
| Events design E18, E19, section 7 | stand | X21 |

Fifteen contradictions between the rulings and the earlier records, found by a reader on 28
November, and what answers each:

| Contradiction | Answered by |
|---|---|
| 1. Mexico, the count of twelve, the carving | X1, X10 (call 27); ADR165 Q3 superseded |
| 2. A people's state cannot count its aim | X7 (call 24) |
| 3. Two criteria for who rolls (ADR331 R2) | call 31: a district is one board, a region is many |
| 4. Article II and the kinds | X6, X8; section 8, point 6 |
| 5. Workplaces abroad still in the records | X14 |
| 6. The height has no world | section 8, point 6 |
| 7. The rent stops moving | X5 |
| 8. The periphery wage is gone | X3, X5 |
| 9. The reserve army abroad has no people | X15; open until migration is designed |
| 10. Israel has no kind | X9; ruled: the franchise (section 8, point 2) |
| 11. The state is not its economy | X1, X6 |
| 12. Prices by roll | X12 |
| 13. Taking power | X20 |
| 14. Static blocs | X6, X8; section 8, point 6 |
| 15. The periphery strike | X19 |

**The law.** The design rests on these sentences:
- Amendment AN: "for each single non-player actor, one draw a period among the acts the game's rules
  open to it and that it can afford"; "An actor whose node stands for many members ... takes no
  dice"; "Every actor's menu has 'wait', always open and free"; "A rolled choice is classed
  Designed" (X1, X2, X7, X18, X19).
- Amendment AJ: "Its branches are the declared acts of the actor's kind"; no kernel over "terminal
  routes, historical outcomes" (X20). ADR329's forbidden items 1, 2, 7, 8, 11 to 13 and 16 to 18.
- Article III: "Actions must have an eligible actor, a target, and a cost or constraint"; nothing
  "can guarantee a victory" (X18, X20, X22). Article IV: declared Designed values are legitimate.
- Article VI: "Every money change needs a declared source or sink"; "Exact stocks belong in one
  authoritative register" (X4, X10, X13).
- Article II: partitions "must emerge from composed material relations at a declared scale";
  "Designers must not use theory as a license to hard-code an answer" (X5, X6, X8).

The lead reads that no amendment is needed. A government is one actor; its menu holds amounts and
deeds, never prices (X12); a rising is settled by a count in force (X20). Who holds a government is
a mutable overlay, as Article II's last paragraph has control, set at the opening and moved only by
a rising (X6). The partition into core, rival and drained is a reading from sums and ratios of sums,
which pooling does not change (X8). No rule reads a label: menus and aims follow the holder (X7,
X18). The option's text said Amendment AN forbids it; that was written for a pooled region that
rolls (ADR333, lead's reading 2). No part of the reserved line changes (Article VIII); its figures
were ruled by the Director (section 8, points 1 and 3). **The one place the Director might have read
otherwise** was Article II's partition sentence. The Director ruled the reading on 28 November:
"Read from the books (Recommended)" (section 8, point 6).

## 10. Holes, data, and what is left to the plan

**Holes.** The engine has no border inflow or outflow. The material balance's `finish_row` needs two
columns, the valuation a carrying value for border stock, and the wire's version (22) and pinned
digests a step. The trade audit counts orders between sites and requires foreign production; it is
rewritten for border receipts. A service offered at the border needs its own form, since services
expire in the period. The engine admits one maker of machines a process, so a trader's machines and
arms wait for the machines' orders design. Default waits for credit; Washington's answers for the
agencies; a tariff at home for the electoral design; people for migration. The player's stoppage at
a plant comes with the pay fight's first part, and a blockade of a route with the transport design.
The overextension signal is unruled (research 40, section 11). The "not a county" test must be
split between regions and dependencies.

**Data.** Nothing is fetched (DELEGATED; wire-before-buy). The database holds goods trade by month,
2010 to 2024, for every named state; the repository's own 2024 reference holds 252 identities, 233
of them published. The compiler embeds it but reads only population; the builder reads its trade
(X13). Only Canada and Mexico have a split by product. Israel is stored twice and one entry has
trade; the EU is stored whole and by member, never to be added. No wages, hours, services,
investment, arms, tariffs or exchange rates abroad: such a figure on a card is Designed. The eight
states added on 28 November were not checked against the trade reference; the plan checks them,
and those under embargo take their purses from rows (X13).

**Left to the plan.** Menu rows, steps and costs; the card's form and records; the rest-trader's
rule; border rows and receipts; Tasks 14e and 14f planned again against traders; the builder's
region solve replaced and its dependency parts kept; the tests and pins that move; each state's
sheet; the dice panel's situations abroad (dice design A9); event words. First of all, the probe of
the what-if (X22) on one market: its cost in time, and whether the stored record holds the orders.
The proof that money is exact with four purses, trader-to-trader rows, Washington's row and profit
home, and that border stock at the card's cost keeps the net-assets identity. The declared rate of
arms to hours (X20). Records for the trader rows, the opening claims and Washington's row. Offices'
work offered as a batch each period, the unsold expiring.

## 11. Order of building

After the shared custom plan's last tasks are built, abroad included, nothing more is built on the
regions abroad (W5). Then:
1. The border, the cards' books and purses, the opening rebuilt against traders that spend by the
   purses' rule and take no acts, and its long proofs (34 and 400 periods), once. On screen: the
   cards as dossiers, the rail, import prices from the cards' wages.
2. After the machines' orders design and the pay fight's first part, which gives the stoppage at a
   workplace (ADR333), and with the agencies: fixed rankings (X22), acts landing at home.
3. Movements, and the settlement of a rising.
4. The dice and the decision model, after the City PD's first roll.

A player's blockade of a route or a port is a later piece (the transport design), not promised here.
