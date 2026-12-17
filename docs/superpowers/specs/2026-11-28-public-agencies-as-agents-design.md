# Public agencies as agents: design

**Date:** 28 November 2026. **Status:** APPROVED by the Director on 28 November 2026 ("Approve as
written (Recommended)"; ADR331), with that day's four answers folded in (section 8; rules G18 to
G20). Its frame was ruled before (ADR327 S3 and S4; ADR328 D7 to D10; ADR329; ADR330 T2 to T7).
Nothing is built from it before the pay fight's first part (ADR330 T7). Drafted at commit
`fbf6abf53` and checked once by an independent builder; section 7 lists the lead's calls inside
it, which the Director may correct at any time.

**In one paragraph.** Every school district, city, county office, public hospital, state and
federal body becomes an actor with its own account, taxes or grants, providers, funding rule and
duties in law.
Each period it may shut or reopen a school, hire or lay off, cut a program, move a rate it
controls, cut a grant to the bodies below it, sell a building it shut, or wait. It chooses by the
approved dice design: the rules open its menu, a model may give the odds, the seed rolls, and
without the model it takes what its own ranking puts first. Its aim is never the service: it is
the money its funding rule would bring it next year. The player sees every body's rule, voted
budget and acts from the first period, can foresee what a body will do, and can fight it.

**The Director's words.** 27 November: "We'll have to build out schools, public services, state and
local and federal government agencies out and get them acting as agents according to their own
cellular automata style logic trying to maximize for some function or minimize etc". 28 November,
on what a body knows of others: "The state/governm,ent keeps that information but just do whtaever
makes the best gameplay mechanics". On what reopens a shut provider: "Funding rules again or
private corporations can buy it out like privatization".

## 1. Why now, and what the player gets

The opening keeps every public job the data gives and pays it from a budget (ADR327 S4): a still
life. The state holds 22.5 million of 150.4 million jobs (ADR328) and decides nothing but the City
PD's visit and the County Review's list. Here it becomes many hands that pull against each other
and against the people. A closure, a cut or a sale becomes the commonest thing that happens to a
neighbourhood, and the commonest fight a young organization can join. Porch 02 asked for it:
"There is no single omniscient 'State AI' brain"; "the Caesar is the agency the depression did not
defund". Both now follow from budgets and rules.

## 2. It would be a failure if

- a body acted for "the public good", or any rule said what it is for beyond its funding rule;
- a player could not tell from the public page which way a body leans before it acts;
- a body did something the rules had not opened or that it could not pay for;
- a body's aim overrode a duty the law gives it (G18);
- what households do in answer (stay, move, go without, pay a fee, join) were rolled or set by a
  formula on a place's average (Amendment AM; ADR328 D2);
- a rule read a household's nation, or a place's make-up outside a named row (ADR315 H2);
- a closure or a cut were scored as failure, or a shut school vanished from the map (ADR314 A17);
- a body knew of others from anywhere but the state's own records;
- the game said why a body chose as it did (events design E16).

## 3. What exists today

- **Bodies and taxes.** One public account for each of the 316 parts
  (`national_economy/grain/build.rs:113`) and a national fund (`opening/fund.rs:40`); no state, no
  district, no city. Each payer has a wage tax row and an operating income row, split between its
  part's body and the fund (`financial/model.rs:54`; `opening/financial.rs`, `push_tax`).
- **What a body pays.** Standing rows (`PublicAllocation`): a provider's grant at priority 0, county
  support at 1, the fund's 110 place grants at 256, the City PD's appropriation; and the fund's
  ranked programs `laid_off`, `no_earner`, `residence` (`PublicProgram`). A row goes only to a
  household, a site or an organization: no body can pay another (`financial/validation.rs:172`).
- **When short.** The fund cuts in proportion inside the first rank it cannot cover (`cut.rs`); the
  part bodies pay in order up to a cap (`CappedInOrder`). Every unpaid sum has a receipt.
- **Providers.** 977 public-provision sites, which are public administration, live on their grant,
  outside price rules and the owner's restart (`adjustment/restart.rs:462-495, 713, 1217`; ADR325
  N3). Public schools, colleges and hospitals are the public-owned sites of the household-services
  trade, ONE site a part and level of ownership (`grain/build.rs:82-88`), and still sell inside
  that trade (opening design, call 7). Nothing reopens one.
- **Two public actors.** The City PD (`city_pd.rs`; ADR291) and the County Review
  (`county_review.rs`; ADR301), the one body with its own client page (`organizer/county.rs`).

## 4. The rules

### Part one: the bodies and their rules

**G1. Three levels, many kinds, one actor each.** Each body is one actor with one account (ADR328
D8). Local: a school district; a city (its offices and its police); a county (its relief office,
which is the County Review where there is one, and its treasurer); a public hospital. State: the
government, its colleges, its relief office. Federal: the national fund, the federal offices, the
rescue (ADR314 A13, unchanged). In a pooled place each kind is one declared body, Designed, as the
City PD is; it serves both parts of its place, and "opens even" is then read body by body.

**G2. A funding rule is a row of law with a public record.** The row names who pays (the body's own
taxes, or a body above), what is counted (pupils served, treatments given, cases on the roll, money
collected), the amount for each, the year counted, its evidence class, the period it took effect
and who changed it last. Starting rows, from ADR328 D7: a district by pupils on the roll; a
hospital by treatments its public payer pays for; a college by students; a relief office by a
federal block, keeping what it does not pay out; a treasurer by what it collects. Every row is
public (ADR330 T6). A law that changes one changes every body of that kind the next year (D7).

**G3. Free at use.** Public schools, colleges and hospitals leave the trade households pay for (D9).
A household's persons take the service from the public providers they can reach, shared as shared
custom shares a purse (ADR328 D5), at no price. The provider records what it served, and its body
pays it by its rule. Private schools and clinics stay a trade. The tax rises to carry the change
and the opening is run again until each part's body opens even (ADR326 S4).

**G4. A body's aim** is what its funding rule would bring it next year, less what it is bound to pay
next year: its free money. "Nobody's aim is the service itself" (D7). It works that out from its
own filed figures with everything else held as it is: a shut school's pupils move to its other
schools up to their spare places, and the rest are lost to it. It never guesses how households
answer (Amendment AM). The order of the County Review's list is its ruled rule (ADR301 R2), not an
aim, and stays.

### Part two: how a body acts

**G5. The menu.** Each kind declares its acts, each open only when the rules allow it, no duty
would be broken (G18) and the body can pay, each with a cost in staff hours and money:
- shut a provider: its staff become seekers, its building stays (A17);
- reopen a shut provider, open only when its funding rule would pay that provider's payroll (T4);
- raise or lower a provider's grant, so that it hires or lays off within it (N3);
- cut or restore one of its own programs of a rank;
- move a tax rate it controls, inside a band the law sets as a row;
- a higher body: add, cut or restore a grant row to a body below; a lower body: apply for one, which
  puts the request on the higher body's sheet;
- the level that holds a duty row: repeal or restore it, at a cost (G18; call 18);
- sell a shut provider to the highest standing bid (ADR330, lead's reading 3);
- contract a company that bought one of its buildings, paying it by its own rule (T5);
- wait, always open and free (ADR329 S2, 6a).

**G6. How it chooses,** as the dice design says. The sheet is read as period N closed, the roll
falls inside N+1 from the campaign's seed, and the act is carried out in N+2 (ADR329 S2, 5a).
Without a recorded answer the body takes the open act that brings most free money for what it
costs (dice design A7). Dice choose among a body's acts only; what households do is never rolled
(ADR329, forbidden items 1 and 2). The County Review's list and the City PD's bounds stand
(forbidden item 17; S9). A pooled body rolls as any single actor does (G19).

**G7. The sheet: the state's records are the file.** The body's own books: account, rows, its
providers' receipts (pupils served, payroll, what went unpaid). The records as last filed by the
bodies it reads: each reports to the level above; a state reads its cities and districts, the
federal level the states, and bodies of one state read each other. A filing holds a voted budget,
rolls, staff and what was shut, a period old; no body sees another's plans (lead's reading 1).
Last, who came to it: organizations' public acts aimed at it, counted. Nothing hidden (ADR291).

**G8. Budgets are voted once a year,** in each body's budget period: what each row and program gets,
by rank, from what its rules and taxes will bring. Within the year it may still act. Budget season
is an event, in the same period every year, that the player can see coming.

### Part three: money across the levels

**G9. Grants are rows the higher body can cut** (D8). Each payer's tax is split by level in
proportion to each level's public payroll in the data, and ADR326 S4 applies level by level: what a
body collects beyond its needs goes up, and grants from above cover what it lacks. A grant has a
rank and is paid every period.
A cut lands on the lower body at the next period, and on its own rows by their ranks. "A public
body may pay another" (D8): the fund's direct payments to short places' providers (ADR326 S4)
become grants to those places' bodies, still "a row of the fund that politics can later cut".

**G10. When a body is short** it drains its reserve, then cuts the first rank it cannot cover in
proportion (ADR313 O13). "A public body that cannot borrow cuts" (ADR314 A11). Borrowing, security
and default wait for credit and banks (ADR330, open questions). The cut is forced; a body's own
acts are its choices on top.

**G11. A public body buys at the posted price and no more.** In a short market private buyers take
what there is, and schools, hospitals and offices go short first (ADR330 T3; ADR312 P5). Priority
for a public service is a row of law somebody has to win. It opens empty.

### Part four: providers

**G12. A provider holds countable units; what shuts one, and three roads back.** The employment data
counts establishments by kind, level of government and county (in Wayne, local government's
elementary and secondary schools: 284 establishments, 23,382 jobs). A public provider's site opens
with that count of units, all alike, of a kind read from the same data: schools, community colleges,
universities, hospitals. A body shuts or reopens units, one or several. A shut unit is a building on
the map that can be bid for, sold or occupied. A unit shuts by its body's act, by a grant cut until
its staff are laid off (A17), or, after a sale, by its company's own rules. It comes back when the
funding rule pays again, because pupils return within reach or a law raises the rule (T4); when a
company buys it, at most what it would earn (A17), and chooses fees, so that those who cannot pay go
without, or a contract on the body's money by the same rule, keeping the difference over its staff's
pay (T5); or when its workers occupy and run it, "A place for the player's organization to act"
(A17; lead's reading 2).

**G13. An occupied building cannot be sold or handed over.** No bid takes possession while it is
held. What the state does about an occupation belongs to the design of the state's answer (ADR323;
ADR330, open questions). This design leaves its seat: a body may ask for its building back, and
the request goes to whoever that design names.

### Part five: what the player sees and does

**G14. Public from the first period:** every body's funding rule, its duties (G18), voted budget
and acts as news
(T6), on the body's own page, built like the County Review's, and in the Ticker. Shut buildings
stay on the map with their roads back. **Earned** by organizing in or around a body (an agreement
with its staff's union, an inquiry, a contact): its sheet, what it weighed, its odds. Every page
names what is unknown and how to learn it (E4).

**G15. Each act reaches the agenda as an event.** A body's choice is recorded when rolled, at the
close of N+1, as a vote: "The board voted to close Lincoln Elementary at the end of next period."
It is news for all and goes on the player's agenda when its people are within reach (E5). It lands
in N+2. New kinds: a provider shut, reopened, offered, sold (fees or contract), occupied; a grant
cut; a rate moved; budget season.

**G16. What the organization can do,** each a practice of the registry with its cost and no written
outcome (E9, E10): *Agitate* at the body, which enters its sheet as who came; *Organize* the
provider's workers and *Strike* with them; *Occupation* of a shut building (G13); *Mutual aid*, a
program run inside it, serving households that can be counted; *Investigate* the body, which earns
its file. A law that changes a funding rule, grants priority or moves a band is won through
offices, by the electoral design. Until that is built the road shows as closed, with its reason.

**G17. Nation, as ruled.** No rule here reads a household's nation (H2); a rule that reads a place's
make-up is a named row with a public record. National oppression shows as a result: places with low
pay collect little, live on grants from above, and are cut first when those rows are cut (ADR326
S4). The player sees it by laying the national overlay (ADR171) over the map of closures.

**G18. Duties are rows of law with a public record** (ruled 28 November; ADR331 R1). In the
Director's pick: "Each kind of body carries duties as law with a public record: every resident
child has a school place, an emergency is treated, relief owed is paid while the money lasts. An
act that would break a duty is not open to the body. Bodies cut down to the law and no further,
and the law itself becomes what a fight is about: you can defend a duty, and their side can
repeal one." A duty is a row beside the funding rule, of the level that wrote it, public from
the first period. It closes acts on the menu (G5); it never sets the aim (G4). A duty changes
only as law does: by an act of the level that holds it, which reaches the agenda as a vote
before it lands (G15), so the organization can defend a duty and the other side can repeal one.
Which duties each kind opens with is Designed content, each with its record; the three named
are the first. A body that cannot meet a duty for want of money is short, not free of it: it
goes by G10, and the unmet duty is news.

**G19. A pooled public body is one authority, and it may roll** (ruled 28 November; ADR331 R2).
Amendment AN says: "An actor whose node stands for many members, such as a household group, a
class, or a particle, takes no dice." The Director's reading, in the pick: "A public body is
one authority over its territory by law, and pooling places pools territories. Landlords are
many owners; a district is one board. Pooled bodies roll like any single actor, so the dice are
in play everywhere on the map." So the one declared body a kind of a pooled place (G1) is a
single actor for the dice. Households, classes and the landlords of a place still take none.

**G20. What a household takes free from public services counts as hours back, as support**
(ruled 28 November; ADR331 R3). In the Director's pick: "Counted beside benefits, with no special
rule. Your rule for judging a win then reads a fight over a school as it reads a fight over pay:
where the winners get back fewer hours than they give, the win took back part of what they give;
where they already get back more, the bribe grew, whoever paid. Saving a school in a place that
gives more than it gets then looks different on screen from saving one in a rich suburb." The
hours ledger (ADR322 H1) gains them in its kind "support", when free at use is built (G3). The
word "bribe" stays as ruled on 23 November, with hours that come through wages: the option that
would have named free services as bribe was offered and not picked.

## 5. What the player sees and does: three stories

Sketches of the form. No name or figure here is a measurement.

**The half-empty school.** Eastside's district page shows its rule: paid by the pupil, by the
state. Two plants shut and families leave over a year. By period 52 Lincoln Elementary serves half
its places, and the district's other schools are within its pupils' reach. The player reads the
rule and the roll and knows what is coming. In 53 the board votes to close it; the vote is news.
Before it lands the organization agitates at the board and organizes the school's workers. It shuts
in 54. Workers and organization occupy it. A charter company had bid; with the building held, its
bid takes nothing. The organization runs a food program from the gym. The page shows who did what
after what, never why.

**A state cuts a grant row.** A slump cuts Michigan's wage tax. At budget season the state votes its
rows by rank and cuts its aid to the cities of three places in proportion. Each city's page shows
the row cut. Next period Wayne's city is short by that sum: it drains its reserve, then cuts its
own first uncovered rank. A poorer place that lives mostly on the row lays off its library staff at
once. A richer one, living on its own taxes, barely moves. Nobody wrote that rule.

**A relief office paid for cutting the rolls.** A county relief office lives on a fixed federal
block and keeps what it does not pay out. Its ranking finds every unpaid unit is money kept, so at
budget season it sets aside less for relief, and its list, ranked by wage tax paid as ruled, runs
out sooner. The organization's members at the session see fewer places. They can bring more
households to ask, run their own food program, or investigate the office: its odds may show it
nearly waited, which tells them where to press.

## 6. Approaches considered

1. **One actor a body, menu and dice (chosen).** Kinds pull against each other and across levels,
   and cuts pass down by real rows. It costs more bodies, and a sheet form for each kind.
2. **Budget rules only.** Every act a fixed rule on the books ("shut when the rule no longer pays
   the payroll"). Cheap and legible: it is the fallback with no model. But it holds no surprise,
   and each "when" risks a constant placed to set where a response turns (ADR300 R4).
3. **One government a place,** as the engine's one account is today. Smallest change. It loses the
   three levels the Director ruled, and dice for a node that stands for many bodies is forbidden
   (ADR329, forbidden item 2).

## 7. Calls made here, to check

Every call here is the lead's, for the Director to check. Three come from ADR330's readings: the
state's records are the file (G7); workers occupy as a third road (G12); a sale is an act of the
owning body, fought as a closure is (G5, G16). Made in this design:
1. The kinds and levels of G1, and one declared body a kind in each pooled place. (That such a
   body may roll is now ruled: G19.)
2. A body's aim is its free money, not the rule's gross sum (G4): else no body ever shuts anything.
3. "Treatments somebody pays for" is read with "free at use" as the public payer paying per
   treatment (G2, G3).
4. A relief office's lever is the money it sets aside; the County Review's ranking stays unrolled.
5. Budgets are voted once a year, and a rule counts the year before (G8).
6. "Funding rules again" (T4) is read as: the rule opens the act of reopening, and the body takes
   it by its ranking or its roll. It may still wait (G5, G12).
7. A sale goes to standing bids only; an occupied building cannot be sold (G13).
8. A body may contract a company that bought its building, at its rule's rate (G5, T5). Whether
   the state ever pays occupiers belongs to the design of the state's answer.
9. A body's choice is news as a vote at the close of N+1, a period before it lands (G15).
10. A body moves rates only inside a band the law sets, and never rewrites its own funding rule.
11. Filings are true and a period old; lying in a filing is not designed.
12. In a strike a public employer loses what its rule stops bringing: a district paid by attendance
    loses, one paid by enrolment saves the payroll. Each state's row says which.
13. Grants between bodies need one new kind of row in the engine (section 3).
14. The fund's payments to the providers of a place short of taxes (ADR326 S4, "pays that place's
    public providers directly") become grants to that place's bodies (G9), which then decide. The
    row stays one "that politics can later cut".
15. The events design's E12 says "Public bodies answer by their programs, as they already do",
    deciding "for the next period". Under this design a body answers by its acts, and a rolled act
    lands two periods after what it read (ADR329). Its programs still pay every period.
16. A provider's site holds countable units from the data's count of establishments, and a body
    is one a place, serving both parts (G1, G12). Otherwise one vote would shut every public
    school of a place at once.
17. Taxes split by level in proportion to public payroll (G9): which places live on grants
    follows from it.

Made in folding the answers of 28 November into the rules (G18 to G20):
18. Repealing or restoring a duty is an act on the menu of the level that holds the row, with a
    cost, chosen and shown like any other act (G5, G18). A new duty, or priority for a public
    service, is won only as a law, and nothing wins a law before the electoral design
    (section 9).
19. A body that cannot pay for a duty stays bound by it: it is short (G10), and the unmet duty
    is news (G18).
20. A unit taken free carries the hours the ledger gives a bought unit of the same service, and
    is entered under support (G20). The tax that pays for it comes out of the household's
    money, so its hours back for work fall as its hours back as support rise. What that does
    to the bribe as ruled, which comes through wages, is counted when free at use is planned,
    and brought to the Director if it changes what the screen says.

## 8. Ruled by the Director on 28 November

The draft brought three open points and one reading. All four are ruled (ADR331), each by the
option recommended:
1. **Duties:** "Duties written as law (Recommended)". Rule G18. Not picked: "No duties, only the
   aim".
2. **Pooled bodies and dice:** "Yes, it is one authority (Recommended)". Rule G19. Not picked:
   "No, only bodies that are one".
3. **Free public services on the hours ledger:** "Yes, as support (Recommended)". Rule G20. Not
   picked: "Yes, and name it bribe"; "No, off the ledger".
4. **The City PD's pace when it rolls:** "Yes, a period later (Recommended)": "When the City PD
   rolls, there is one period in which it has not yet answered, and you can use it. Without the
   decision model it visits by its own ranking at today's pace." This belongs to the dice design
   and the first state opponent (ADR329; ADR291) and is recorded there by ADR331 R4.

Three places where earlier rulings pull apart are reconciled by the lead's calls, told and not
asked: "treatments somebody pays for" with "free at use" (call 3); the pay fight's "ONE EMPLOYER
HAS ONE LOSS" for an employer that pays no owners (call 12); and ADR184's positive cost with a
cut that saves money (call 2).

## 9. Holes, data, and what is left to the plan

**Holes.** A treasurer's fines and tax foreclosures: the engine holds neither (they come with homes,
ADR315 H3, and with police and courts). Laws, priority and rate bands: nothing wins a law before the
electoral design. Borrowing and default: no banks (ADR314 A9 to A11). The buy-out: the rule for
any shut workplace has the buyer bid "at most what it would earn, valued at the going rate of
interest" (A17), and the engine has neither a buyer of workplaces nor a rate of interest, so sales,
fees and contracts are built with credit and banks. The national overlay: nations are drawn over
household groups later (ADR325); until then G17 has no screen. Unions and stoppages come with the
pay fight, which is built first.

**Data.** No purchase. `fact_qcew_annual` with `dim_ownership` (federal 1, state 2, local 3) and
`dim_industry` (six-digit NAICS: 611110, 611210, 611310, 622110, 92) gives each kind's staff AND
its count of establishments at each level by county. The
opening's ages (under 16, 16 to 17, from ACS) size a district's roll; `fact_census_poverty` can
size who may ask for relief. Nothing in the reference database sizes budgets, grants between
levels, college enrolment, hospital use, relief caseloads, fines or tax sales: those rows open
Designed, and each body's opening is derived so that it opens even.

**Left to the plan.** Each kind's menu rows, costs and bands; each kind's sheet form; the budget
period; the order inside a period when an occupation and a closure land together; the new row and
its receipts; the event kinds' words; the body's page; the dice panel's first public situations;
each kind's duties at the opening with their records (G18) and what repealing or restoring one
costs (call 18); the ledger's entry for hours taken free and the count of call 20 (G20).

## 10. Order of building

1. Bodies by kind and level, with accounts, taxes and grants between them; the opening runs even
   again. On screen: each body's page with its rule and voted budget.
2. Free at use: schools, colleges and hospitals leave the trade, and the tax rises (D9).
3. Funding rules and duties as rows; providers paid by them; free money read.
4. Menus and rankings with the two periods of delay; votes as news; the agenda's new kinds.
5. Shut buildings on the map; occupation and mutual aid inside. Bids, sales, fees and contracts
   follow when the economy has its buyer of shut workplaces and its rate of interest (banks).
6. Sheets from the state's records, then dice, after the City PD's first roll (ADR329 S9).
7. With their own designs: the treasurer (homes), borrowing (banks), laws (electoral), the state's
   answer to an occupation.
