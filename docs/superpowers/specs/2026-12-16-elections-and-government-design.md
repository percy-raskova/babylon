# Elections and government: design

**Date:** 16 December 2026. **Status:** Proposed. Draft decision record:
[ADR364](../../../ai/decisions/ADR364_seats_laws_and_the_county_election.yaml). Drafted against
`origin/dev` at `096b43dda` and against PR #1231 (`claude/project-thread-wuhu46`, not merged) at
`b2ef072e3`. Section H holds four questions for the Director. Everything else is decided here, with
reasons. Section I lists the judgment calls the Director may want to check.

**The ask.** The Director, relayed by the coordinator: "once the state and federal governments are
built, here's where we can actually make a gameplay surface people can interact with. Is we can
design the electoral and government system, which effectively opens up the DSA play route." Then:
"nope i say we build it in for january 8 and try to squeeze it in". The first slice is to be built
and playable in the 8 January 2027 Wayne build.

**Rulings this design works inside.** A legislature pursues what the class holding its seats takes
(ADR334). United States governments open held by owners, and elections change who holds seats.
Labour law comes first: the wage floor, hours, and the legality of organizing and striking.
Legality is a tag that changes what an act is, never a number. A law is a typed row. A vote is news
at N+1 and in force at N+2. Courts wait, behind a status of in force, enjoined or struck. Tiers are
escalating forces (ADR347, PR #1231). A short county chooses its creditors or City PD (ADR362). No
response curve is imposed (Constitution Article III, Amendment AM). A Designed number states the
three-part play test (Amendment AO). Non-player actors use the same act schema (ADR340).

**In one paragraph.** A seat is held by an organization. The Wayne County Commission has 15 seats,
and the owners hold all of them when the game opens. At each election the game counts households,
one at a time. A household compares what its own books would hold from the county in the coming year
under each slate it knows about, and it votes when the difference is worth more than the hour a vote
takes. A household the county already pays, and that no challenger has reached, votes to keep what
it has. So the county's own payroll is the standing vote of whoever holds the county, and a
challenger wins by reaching those households with a programme that pays them more. The
organization's acts are: declare a campaign with a programme of bills, file for a seat, canvass, and
move a bill once it holds a seat. A bill that passes becomes a row of law two periods later. The
first row with force is a pay floor for the county's own workers. It raises the county's grants, and
the county debt of ADR362 then does the rest. A county wage ordinance for private employers passes
and is void at once, because a row of Michigan law forbids it. Nothing here is a vote-share curve, a
popularity score or a scripted defeat.

## A. Bodies, seats and holders

### A.1 The bodies

Each jurisdiction of the law register's tree (`laws.rs`, `Jurisdiction`: nation, state, place) has
one legislature. Some have an executive office. The table gives the bodies this design names.

| Jurisdiction | Body | Seats | Class | In the 8 January slice |
|---|---|---|---|---|
| Place 26163 (Wayne) | County Commission | 15, single-member districts, partisan, four-year terms from the 2024 election | Observed (Charter 3.111, 3.112; 2021 PA 121) | Played |
| Place 26163 (Wayne) | County Executive | 1, elected county-wide | Not read this session | Held by the owners; its veto is a fixed fact of the slice (A.3) |
| State 26 (Michigan) | Legislature | 110 representatives, 38 senators | Not read this session (Mich. Const. art. IV, sections 2 and 3) | Shown, held by the owners, with its Observed rows of law. Not contested |
| Nation | Congress | 435 and 100 | Not read this session | Shown, held by the owners, with its Observed rows. Not contested |

The slice plays one body because one place has an electorate the engine can count. The County
Review roster (`county_review/types.rs`, `Roster`) is the only table of households by position in
the game, and only Wayne has one. Michigan and the nation have cohorts but no roster, so a count
there would need a rule that reads a group's average, which Amendment AM forbids. Their roads show
as closed, with that reason, as ADR331 G16 does for laws.

The game's one local public account is labelled "Wayne County administration" and funds City PD
(ADR291, ADR301). In fact Detroit funds its own police. This design inherits that merged account. So
the Commission of this design governs every row of that account (I.6).

### A.2 A seat and its holder

A seat is a row: the body, the seat's number, the organization that holds it, the period it was
seated, the period its term ends, and the event that seated it. The holder is an organization. The
game has no person nodes, and only concrete organizations act (PER-269). The organization names one
of its members as the candidate, because the law requires a named person, and that name is a public
record (C.3).

The owners' seats are held by one organization named by place and kind, "Wayne County incumbents".
The game never speaks in a real organization's name (ADR334 V5), so no real party appears.

### A.3 Who holds a body

A body is held by the organization that can pass a bill alone. The numbers are the body's own rules:

- A bill passes with 8 of 15 votes (Derived: a majority of the seats; the Charter's exact vote rule
  was not read).
- The County Executive may veto an ordinance, a resolution or a line of the appropriation ordinance
  (Charter 4.112(a)(7), Observed). The Commission overrides with two thirds of the commissioners
  serving (Charter 3.115(5), Observed), which is 10 of 15 (Derived).

Each seat votes as its holder decides. The holder of a seat pursues what its class takes (ADR334).
The class of an organization is the class of its member households, read fresh each period from the
class hypergraph (ADR342). The incumbents' members are the households that receive ownership income
(`CountyReviewGroup.has_ownership_income`). So the rule for an owners' seat is exact and has no
dice: it votes for a bill when the bill's own rows pay those households, and against it otherwise.
The body is one authority (ADR331 G1), and under Amendment AN an actor with no recorded model answer
takes the top act of its own ranking.

In the slice the Executive is held by the owners and vetoes any bill that pays its class nothing. A
bill of the organization therefore needs 10 seats. With 8 or 9 seats the organization passes a bill
and sees it vetoed. That is true to the Charter, and it costs one comparison to build.

### A.4 How this meets "the class holding seats"

The ruling says a legislature pursues what the class holding its seats takes. This design makes
"holding" a count of seats and makes "takes" a comparison on a bill's own rows. Who holds a seat is
a fact that play changes (ADR334), and the only thing that changes it is a count of households.

## B. How an election is decided

### B.1 The electorate

The electorate of the county is the roster: households by position, where a position is a group, a
band, a crew, the persons at work, the persons seeking, and the relief units held (`PositionKey`).
The roster rolls forward at every close (`county_review_execution.rs`, `hold_period`).

The Commission's districts are equal in population by law (Charter 2.111: "based exclusively upon
population"). The economy places no household in a district. So each seat's electorate is one
fifteenth of each roster row, by exact division, with the remainder given out in seat order. This is
Derived, and it is a stated assumption: every district has the county's make-up until residence data
exists.

### B.2 What a household knows

A household knows a slate's programme only if that slate's organization has reached it since the
campaign was declared. Three things reach a household:

1. It is a member household of the organization.
2. A contact of the organization reached it: the organizer's own contact, or the members' contacts
   with fellow workers at their own workplace (ADR363 R2). These land at a workplace. The people of a
   workplace live anywhere in the county, so they fall one fifteenth in each district.
3. A canvass reached it at its door. A canvass happens at a hex. The slice has one neighbourhood hex
   (`[organizer.agitation] neighbourhood_cell`), so a canvass lands in one district, the home
   district. It reaches the district's rows in proportion, as the County Review's declared placement
   does, because a canvasser cannot choose who is home.

The canvasser tells the truth. A reached household knows the whole programme, including a row that
costs it. The game has no deception rule and this design adds none.

### B.3 The one rule

For a household h and each slate s on the ballot for its seat, let V(s, h) be what h's own books
would hold from the county over the next 13 periods under s, as far as h knows:

- Under the holder's slate: what the county's rows paid h in the period that closed, times 13. That
  is its pay from a crew at a workplace the county's account funds, and its relief units at the unit
  price. Every household knows this, because it is in its own books.
- Under a slate whose programme h knows: the same amount, changed by the programme's rows as each
  row's own arithmetic changes it (D.2).
- Under a slate whose programme h does not know: nothing. It cannot count on anything from it.

h votes for the slate with the largest V when the largest V exceeds the next by more than a vote
costs, and it has the hour. Otherwise it does not vote. A vote costs `vote_hours` (1 hour, Designed,
Section J) of the household group's free hours, valued at the county's going wage
(`CountyReviewConfig.going_wage_micros`), which is how the County Review already values an hour of
a household's time. The hour is charged to the group's time book as a session hour is
(`county_review::hour_uses`), and votes are admitted in the order of the count while hours remain.
So no rule reads a group's average.

What the rule gives, case by case:

| Household | Result |
|---|---|
| Not paid by the county, not reached | Does not vote |
| Paid by the county, not reached | Votes for the holder: it has something, and the unknown slate offers it nothing it can count |
| Paid by the county, reached, the programme pays it more | Votes for the challenger when the gain is worth more than the hour |
| Paid by the county, reached, the programme changes nothing for it | Does not vote: nothing is at stake |
| Reached, and a row of the programme costs it | Votes for the holder when the loss is worth more than the hour |

### B.4 The count and the seats

The count for a seat is the sum of the votes of its fifteenth of each row. The slate with the most
votes takes the seat. A tie keeps the holder. A seat nobody challenges is not counted, and its
holder keeps it. The count has no dice: it is a function of the roster, the reach tables, the
programmes and the period's facts. The same state gives the same count (Article V).

Because every district has the county's make-up, the fifteen counts differ only by what landed in
the home district. A canvass can win the home seat alone. Reach that comes from workplaces moves all
fifteen counts together.

### B.5 Amendment AM statement

- **The rule for one member:** B.3.
- **The amounts compared:** the household's own county income of the last period (pay from a
  county-funded crew at that crew's rate, relief units at the unit price), the same under each known
  programme, and the worth of one hour at the county's going wage.
- **The population:** the roster's households, row by row. The response of the county is the count
  of households the rule admits.
- **The shape follows from spread:** rows differ in crew rate, persons at work and units held, so a
  higher pay floor admits more rows one at a time.
- **Mutation test (a required test of step 2):** give every county-funded crew the same rate. Then a
  floor under that rate admits nobody and a floor above it admits every reached household at once.
  With the real rates the count rises row by row. The test fails if the two counts are equal across
  a ladder of floors.

No constant sets where an answer turns. `vote_hours` is the cost of an act, which Amendment AM
allows as a Designed quantity.

### B.6 Where organizing, agitation, membership and money enter

- **Organizing** is reach. Each contact that already invites a household to join also carries the
  programme. No number is added: the contact costs what it costs today (`contact_hours` 2;
  `member_contact_hours` 1 given, `member_contact_cost_hours` 2 taken for one household).
- **Agitation** is the organizer's reach at a hex. The organizer already reaches one household for
  each unit of readiness at the hex (ADR363, context). A canvass at the neighbourhood hex uses the
  same rule.
- **Membership** is reach that needs no contact, and member hours. Membership is not a vote. A
  member household votes by the one rule, like any other (I.1).
- **Member hours** are spent once. The organization sets a standing order: its members' contact
  hours go to their workplaces, where they grow the organization, or to doors in the home district,
  where they carry the programme. The organizer has one act a period (2 hours where every act costs
  2), so a period spent filing or canvassing is a period not spent organizing a workplace. This is
  the cost of the electoral road, and it needs no new number.
- **Money** enters three ways. The filing fee is $100 (Observed, MCL 46.411), paid by the
  organization to the county's account as bail already is (`OrganizationPaymentOrder`). After the
  slice the organization may pay households for door hours at the going wage (`FundPaymentOrder`,
  an existing path), so money buys hours at the price of hours and nothing else. The owners' money
  is the third way, and it waits (C.2).

### B.7 The calendar

The engine keeps no calendar date. A period is 28 days and a year is 13 periods. This design fixes
the opening date at 1 January 2025 (Section H, question 4) and puts each event in the period that
holds its legal date.

| Event | Law | 2028 | 2032 | 2036 | 2040 | 2044 |
|---|---|---|---|---|---|---|
| Filing closes | 4 p.m. on the fifteenth Tuesday before the August primary (MCL 168.163, by MCL 46.411) | 44 | 96 | 148 | 200 | 252 |
| The count (general election) | first Tuesday after the first Monday of November | 51 | 103 | 155 | 207 | 259 |
| Result is news | N+1 | 52 | 104 | 156 | 208 | 260 |
| Seated | 1 January; also N+2 | 53 | 105 | 157 | 209 | after the game |

The legal date of seating and the ruling "in force at N+2" give the same period in every cycle
above. A campaign of 260 periods holds five county elections. The state elections of 2026 fall at
period 24 and are not played.

A campaign may be declared in any period. Real committees form long before a filing deadline. So the
electoral surface is live from period 1: the organization declares, canvasses, and reads the count
as it stands.

### B.8 What the rule does not model

- **Habit and party loyalty.** No household votes because it voted before. Question 1 of Section H
  offers the alternative.
- **The party line and the primary.** A ballot line carries no votes of its own here, so only the
  general election is counted. Question 3 offers the alternative.
- **The owners' own votes.** No lever of the slice touches an owner household's books, so owners do
  not vote in the slice. The county's payroll votes for them (I.2).
- **Persons.** A household votes as one. The roster counts households.

## C. Acts

### C.1 The organization's acts

Each act is an `OrganizerChoice` and files into the 3x3 grid through `organizer_choice_practice`.
Each costs the organizer's hours as every act does. Each has an eligible actor, a target, a cost, a
preview and a receipt (Article III).

| Act | Grid cell | Where | Target | Cost | Requires | Public record |
|---|---|---|---|---|---|---|
| Declare a campaign, with a programme of bills | Build organization, Organization | the organization's hex | the organization | 2 hours | no campaign standing | none until filing |
| File for a seat | Build organization, Other actors | the county | the body | 2 hours and $100 | a campaign; a member to name; the period is at or before the filing period; the fund holds the fee | the candidacy, naming the member |
| Canvass | Project power, Population | the neighbourhood hex | households of the home district | 2 hours | a campaign | the canvass, as a contact is public |
| Send members to doors, or back to workplaces | Manage resources, Organization | none | the organization's members | none: a standing order | a campaign; members | none of its own; the members' contacts are already public |
| Move a bill | Project power, Other actors | the county | the body | 2 hours | a seat | the motion and the roll call |

A canvass files as `Organize`, a base practice, so every doctrine line may run a campaign. Filing
and moving a bill file in their cells with no practice id. The practice list is closed and its
source is pinned (`PRACTICE_INTENT_SOURCE_SHA256`). This design does not add a tenth practice,
because that moves a pin. The event's kind and writes carry the meaning until the list is next
revised.

Previews are exact, because the count has no dice. The preview of a canvass shows the households it
would reach by row, as far as the organization knows the rows. The preview of a programme shows the
count as it would stand. The preview of a bill shows the roll call.

### C.2 The opponents' replies, in the same schema

| Actor | Reply | Mechanism | Built today |
|---|---|---|---|
| The incumbents' seats | Vote against a bill that pays their class nothing; the Executive vetoes it | The roll-call rule of A.3, filed as an act of `EventActor::StateApparatus` with its rule in the body | New, in the slice |
| The county's creditors | Each payment the county skips adds 200 basis points to its rate, to the legal highest of 1,800 | ADR362 R4 | Yes |
| Employers, against a wage floor | Cut pay one step when they lose money and seekers would take the work; hire only what their money pays; stop when they cannot pay | PF4 (`adjustment/pay.rs`, filed as `PracticeId::CapitalStrike`), `HiringWithinMeans`, `StopWithoutPay` | Yes. Reached only when a floor binds private employers, which the slice cannot do (D.4) |
| City PD | Documents the campaign's public acts and opens cases | Its paid visit reads the venue's records (ADR344) | Yes; the two new record kinds are new |
| The state and federal forces | Weigh the best-documented member; the federal force watches while any member shows in public records and detains after three quiet periods | ADR347 C.4, C.5 (PR #1231) | On the PR branch |
| Michigan | A row forbids a local wage, hours, leave or strike rule for private employers | An Observed row of law with a preemption (D.4) | New, as a row. It takes no act |
| Michigan, against a county that skips its creditors | A financial review, then a consent agreement or an emergency manager | 2012 PA 436. Wayne County itself entered a consent agreement in August 2015 and left it in October 2016 | No. Deferred (ADR362 R10). Section E names the hole this leaves |
| Owners' organizations | Pay for a canvass against the programme | A payment from a business to an organization | No. It needs a fourteenth cash purpose, which is a schema ceremony. After the slice |

The incumbents take no act of their own initiative in the slice. They move no bill and run no
canvass. So a game in which the organization declares no campaign keeps every byte it has today.

### C.3 Legal and illegal

A campaign is lawful, and the law makes it public. A candidacy names a person. So the legal road
hands the State a named member at the price of a filing, and every canvass is one more documented
public act in City PD's count of the last 13 periods (`public_acts_documented`). Lawful acts get no
immunity: ADR344 already lets City PD detain for documented public organizing, all of it lawful.
What the legal road changes is how visible the organization is. Under PR #1231 the federal force
watches while any member still shows in public records and detains when the organization has been
quiet for three periods. An organization that campaigns in the open and then goes quiet has invited
that. No new rule produces this. It follows from the new record kinds and the rules of ADR344 and
ADR347.

Legality is a tag. The first tag is Observed: "A public employee shall not strike" (MCL 423.202).
The row is in the register from the slice. Its effect on the act is the first change after the
slice: a stoppage at a workplace owned by a local or state government carries the tag `unlawful`,
and an unlawful stoppage's public record names the households that stopped, where a lawful call
names only the call. Those households enter City PD's file as known members. The tag changes what
the act writes. It changes no odds and no count. It waits because it edits files that PR #1231
rewrites (`detention_record.rs`, `city_pd_period_events.rs`).

### C.4 The doctrine trunks

The electoral road is open to every trunk, because a canvass is a base practice. No node gives a
vote, a discount or a bonus. A node changes which acts and targets a campaign can use:

- **Mass line.** `from-the-masses-to-the-masses` opens Agitate. Agitation raises readiness at a hex,
  and the organizer's reach at a hex is its readiness. So a mass-line organization reaches more
  doors per canvass by the rule that already exists. `social-investigation` is what lets a preview
  show a workplace's rows.
- **Democratic centralism.** `binding-meetings` sets the tag `meeting-binds-members`. After the
  slice that tag decides whether the organization's seats vote as its meeting orders. Without it
  each seat is the named member's own, the seat's salary enters that household's books, and its
  class is read fresh each period like any other. Drift in office then needs no script (Section G,
  deferred).
- **Trade-union economism.** Its nodes open the strike. The county's own workplaces are where the
  standing vote works, so this trunk's ground is the campaign's ground, and the public strike ban
  of C.3 falls on it first.
- **Anti-imperialist line.** `oppressed-nations` opens Organize at an Organization. After the slice
  that is the act of backing another organization's candidate. The line's thesis is visible in the
  count itself: the households that decide a county election are the ones the state already pays.

Economism and the anti-imperialist line stay mutually exclusive. Neither is favoured by a number.

## D. Law

### D.1 A law is a row

```text
LawRow
  jurisdiction   Nation | State | Place                (laws.rs, Jurisdiction)
  lever          one of a closed list; a lever not on the list cannot be written
  scope          whom or what the row covers
  value          the lever's own type: a rate, an order, a list of levers
  band           the range a body may move the value in, set by a row above it (ADR331 G5)
  effective      from period, and until period if it ends
  enacting act   the event that enacted it, or the source of an Observed row
  status         pending | in force | preempted (by which row) | enjoined | struck
```

`enjoined` and `struck` are the stub for courts. Nothing sets them yet.

### D.2 The levers of the slice

| Lever | Jurisdiction | Scope | What it reads | What it writes | Votes it moves |
|---|---|---|---|---|---|
| County pay floor | Place | (site, unit) rows at workplaces the county's account funds | each row's rate; its scheduled hours | a `RateOrder` at each opening for every covered row under the floor; the county's grant to that workplace, raised by exactly the lifted rows' hours times the rise | a household with persons at work on a lifted row: the rise, times its hours, times 13 |
| Order when short | Place | the county's debt book | nothing | `DebtBook.protects`, in place of the owners' rule `DebtBook::choose` | none: it changes no household's row directly |
| Private pay floor | Place | employers in the county | nothing | nothing: preempted (D.4) | none |
| Minimum wage (Observed) | State 26 | employers in Michigan | not read by the economy yet | nothing yet | none |
| Local labour preemption (Observed) | State 26 | local governmental bodies | the levers a lower row uses | the status `preempted` on a covered lower row | none |
| Public strike ban (Observed) | State 26 | public employees | not read yet (C.3) | nothing yet | none |
| Minimum wage (Observed) | Nation | employers | not read yet | nothing yet | none |

The Michigan minimum wage row is a schedule: $12.48 from 21 February 2025 (period 2), $13.73 from 1
January 2026 (period 14), $15.00 from 1 January 2027 (period 27), then indexed (2025 PA 1). The
economy does not read it yet. The surface says so in those words (UI-07). Making every employer obey
it changes the measured economy, so it sits behind a switch with a baseline ceremony (F.4).

The county pay floor is not preempted. 2015 PA 105 defines "employer" to exclude a local
governmental body (MCL 123.1383), so the county's wages for its own workers are outside the act.
This is the design's reading of the definition, not a court's.

### D.3 From bill to law

A seat-holder moves a bill in period N. The body's vote is recorded at the close of N+1 and is news
for all: one act of the body, naming each seat's holder and vote, and the veto if there is one. A
bill that passed is a row with status `pending`, and it is in force in N+2. This is ADR331 G15
applied to a law: a body's choice is a vote at the close of N+1 and lands in N+2.

### D.4 Preemption and composition

Levels compose by written rule, and a preemption is itself a row of the higher level. When a row is
enacted, and at each period after, its status is `preempted` if a row of a jurisdiction above it
preempts its lever for its scope. The Michigan row is Observed: a local governmental body may not
require an employer to pay more than the state minimum wage (MCL 123.1385), may not regulate "work
stoppage or strike activity" or the means by which employees organize (123.1387), and may not
regulate hours and scheduling (123.1389). So all three labour-law levers the Director named are
closed to a Michigan county for private employers, by a row the game can show.

Two floors on the same scope compose by the higher value. The federal and Michigan minimum wage rows
are the first case, once the economy reads them.

The road to change the Michigan row is the Legislature. It shows as closed, with its reason: no
electorate the engine can count outside Wayne.

### D.5 Enforcement

A row is enforced by the body that has the means, and the row names it. The county enforces its own
pay floor because it is the employer: it writes the rate order and pays the grant. The floor holds
exactly as far as the grant is paid. When the county is short and the grant is cut, the workplace
keeps only the people it can pay (`StopWithoutPay`). An employer's cut under PF4 does not undo the
floor, because the rate order of the next opening restores it. So the slice edits no rule of the
circuit.

A row on private employers needs an agency with paid hours (ADR331 G18: a duty is a row of law). It
is enforced only where that agency has hours and a complaint reaches it. That is designed after the
slice, with the state tier. A law nobody is paid to enforce then becomes a real outcome.

### D.6 Budget votes

The county's rows are already written each period by the county's own step
(`register.rs`, `set_county_review`: `write_support_lines`, `hold_cap_to_lines`,
`choose_debt_order`). A budget vote is a bill whose row that step reads:

- **The order when short.** While a row of this lever is in force the step sets `DebtBook.protects`
  from it and does not call `DebtBook::choose`. The menu is ADR362's: creditors first, or City PD's
  force first.
- **The pay floor's grant.** Written by the same step, with the cap held to the rows.
- **After the slice:** the relief roll, and City PD's appropriation and payroll rows. The second
  touches PR #1231's forces and waits for its merge.

## E. How reform plays, then fails or holds

Each chain names the mechanism that carries each link. "Built" means on `dev` today.

**E.1 The count is lost to the payroll (slice).** The organization declares, files and canvasses. At
the count the households the county pays, and that it never reached, vote to keep what they have
(B.3). The receipt shows the count by row: who voted to keep, who switched, who stayed home, and
whom the organization never reached. Mechanism: the one rule. New.

**E.2 A seat without the body (slice).** A canvass in the home district wins one seat. The
organization moves its bill. The roll call is 14 to 1, on the record. The seat opens the county's
ledger to the organization (Section G). Mechanism: the roll-call rule. New.

**E.3 The body without the veto (slice).** With 8 or 9 seats the bill passes and the Executive
vetoes it. With 10 it is law. Mechanism: Charter 4.112 and 3.115, as two numbers. New.

**E.4 The ordinance that is void (slice).** The body passes a wage floor for private employers. Its
status is `preempted` from the day it passes, and the row that preempts it is shown. No household
gains, so the pledge moved no vote either. Mechanism: D.4, on an Observed row. New.

**E.5 The raise that meets the bind (slice, with 10 seats).** The pay floor is in force. The rate
orders lift the county's lowest-paid workers, and the grants rise by the same amount. The county
asks more each period. Its receipts already fall (ADR362, context: $784.2M in period 1, $645M to
$713M by periods 17 to 25), so it is short sooner. It sells bonds to Wayne's businesses, reaches its
bound, and must pay in ADR362's order (R5). The cut falls first on relief. Then it falls on the
claim the county does not protect: City PD's force under creditors first, or the interest under
force first, where each skipped payment raises the rate. Then it falls on the grants themselves,
and the county's workplaces keep only the people they can pay. So the raise is paid for by the
relief roll first, and in the end by jobs at the workplaces it raised. Mechanisms: `RateOrder`
(PF1), public allocations, ADR362 R1 to R7, `StopWithoutPay`. All built. Only the row is new.

**E.6 The county can stop paying City PD, and not the tiers above (slice, with 10 seats).** Under
creditors first, a short county leaves City PD's force unpaid before it touches its grants. An
unpaid force drops every node of the State's tree and detains no one (ADR362 R7, built). The state
and federal forces are not paid by the county (ADR347: their payrolls are "named, not moved"), so
they act as before. Mechanism: built, and on the PR branch.

**E.7 The campaign that made the file (slice).** C.3. Built rules, two new record kinds.

**E.8 Where reform holds.** A pay floor small enough that the county's receipts cover the grants
stays in force for the whole campaign: no rule removes it. Households paid more buy more, and the
economy decides what that does to Wayne's sellers. The seat's view of the county's ledger lets the
organization time a stoppage to the county's bind. Neither result is scripted, and the design does
not promise either.

**Chains that need a mechanism that does not exist yet.** Each is named so that nobody reads it as
built.

1. **The state takes the county** (2012 PA 436). Without it, a county the organization holds can
   skip its creditors for ever at 18 per cent. This hole opens only with 10 seats. It is the first
   thing to build after the slice, and it needs Michigan as an actor with an account.
2. **Capital strike against a private wage floor.** The reply is built (C.2), but no private floor
   can take force until the economy reads the state row, behind its switch.
3. **Owners' money in a campaign.** One schema ceremony. Until it exists nobody contests a seat the
   organization holds, so a seat once won is kept (I.10).
4. **Drift in office.** Needs the seat's salary and the `meeting-binds-members` tag (C.4).
5. **Courts.** A status only.
6. **Capital leaving the county.** The engine has no rule that moves a workplace. Not designed here.

**What the player can take from this.** The count shows that the state's own payroll is its
electorate. The preemption row and the tiers show that a county is not where the rule over labour
sits. The debt shows who is paid first. A seat belongs to an organization and never to a person.
None of this is told to the player. Each is a receipt. The road is not rigged to fail: E.8 can
happen, and every failure above is a rule that also binds the other side.

## F. The 8 January slice

### F.1 What the slice is

Campaign, count, seats, roll calls, three county levers and the Observed rows above them, for one
body, with two readings and one notice in the client.

### F.2 Honest fit

The engine lane below is 11.5 thread-days and the client lane is 2, against about 12 thread-days to
8 January with other threads running. It fits only if nothing slips. The cuts, in order, are in F.5.
The first cut leaves a slice that is still playable.

One more thing must be said plainly. With the opening date at 1 January 2025 the first count is at
period 51. ADR363 measured an organization of about 1,800 workers at period 52. A first campaign is
most likely lost, to the payroll (E.1), and a seat is most likely first held from period 105. A
tester who plays 52 periods campaigns, reads the count as it stands every period, and sees an
election night. To let a tester see seats, roll calls and law in force on 8 January, step 8 adds a
development fixture. It is a fixture, not play, and the surface that shows it is marked
`admin_debug_exempt`.

### F.3 The build, in order

Every step is test-first: the named tests are written and seen to fail before the code.

| Step | Work | Days | Crates and files | Tests, red first | Switch, pin, ceremony |
|---|---|---|---|---|---|
| 0 | Capture the body's Observed terms and the calendar | 0.5 | `content/scenarios/national-rebuilt/game.toml` (`[county_government]`); `babylon-persistence` `national_economy/policy/game.rs`, `policy/admission.rs` | `tests/national_game_policy.rs`: the table is read, and absent it is off; calendar: filing 44, count 51, seated 53, and the four later cycles | None expected. Confirm that a table in `game.toml` moves no pinned digest, as ADR360 found for the game campaign |
| 1 | Law rows and bodies | 1.5 | `babylon-practice-contract` new `government.rs` and `government/{law,body,calendar}.rs`; `lib.rs` | `tests/government/law.rs`: a county private pay floor is `preempted` by the Michigan row and names it; the minimum wage row's value at periods 1, 2, 14 and 27; two floors compose by the higher; canonical bytes; a lever off the list is refused. `tests/government/body.rs`: 8 passes, a veto needs 10 | None |
| 2 | The count | 2 | `babylon-practice-contract` `government/election.rs` | `tests/government/election.rs`: each row of the table in B.3; a seat nobody challenges is not counted; the fifteenth split is exact and its remainders follow seat order; hours are charged and votes stop when a group's hours run out; the mutation test of B.5; one state gives one count. Output: the standing electorate by row on Wayne's opening | None |
| 3 | The organization's acts | 2 | `babylon-practice-contract` `organizer/types.rs`, `organizer/organization.rs`, `organizer/organization_period.rs`, `event/adapters.rs`, `public_venue.rs` | `tests/organizer/campaign.rs`: each act admitted and each refusal (no campaign, past the filing period, fee not covered, no member to name, no seat); the grid cells; members' hours go to doors or to workplaces and never both; a campaign nobody declares leaves every byte | None. `ORGANIZER_SCHEMA_VERSION` stays where optional fields allow it, as ADR360 and ADR363 did |
| 4 | The county's period holds the government | 1.5 | `babylon-tick` `material_world/county_review_execution.rs`, new `material_world/county_government.rs`, `register.rs` (`set_county_review`), `causal_events.rs`; `babylon-practice-contract` `county_review/codec.rs` (`CountyReviewState.government`, absent when none) | `material_world/county_government_tests.rs`: a fixture counts at 51 and seats at 53; the events carry their causes; the fee moves as an organization payment; replay gives the same bytes; with no campaign the county's frame is byte-identical to today's | None. No new cash purpose. No register version |
| 5 | Moving a bill; the order when short; the county pay floor | 1.5 | `babylon-practice-contract` `government/body.rs`; `babylon-tick` `county_government.rs`, `material_world/pay_fight.rs` (orders) | A bill moved at N is news at N+1 and in force at N+2; an in-force order row sets `protects` and `choose` is not called; the floor lifts only rows under it; a PF4 cut is restored at the next opening; the grant rises by the exact sum; the county is short sooner than without the row. First test: `validate_orders` admits a rate order written for a county-funded workplace | None. No rule of `babylon-material-circuit` is edited |
| 6 | Readers | 1 | `babylon-persistence` new `national_economy/government.rs`, new `observer_reader/government.rs`, the organizer view | The known-only view holds only what the organization knows; the full view holds the whole count; a seat opens the county's ledger; a value not held is refused by name | None. `laws.rs` is not edited |
| 7 | The client (another thread) | 2 | `babylon-client` `navigation/`, `organizer/`, `decision_surface` | Section G.3 | `interface_gate.toml` allowance rows if a hand-built node is added |
| 8 | Development fixture: the organization opens with seats | 0.5 | a test game policy beside `game.toml`; `babylon-tick` tests | E.3 to E.6 play through on the fixture | None |
| 9 | A measured 52-period play with a campaign, and the record | 1 | `reports/`, ADR364 `implementation_status` | The play's reach, the count as it stood each period, the election record, byte-identity of a play with no campaign | None |

Engine lane: 11.5 days. Client lane: 2 days, in parallel after step 6's types exist.

### F.4 Switches, pins and ceremonies

The slice needs **no switch**. Every new rule is unread until the organization declares a campaign
or a row is in force, and a play with neither keeps its bytes. That is the flag policy's case for an
additive feature. It needs **no Postgres CHECK ceremony**: the fee uses `organization_payment`, an
existing purpose. It needs **no pin change**: no practice is added and no defines table is added.
Steps 0 and 5 each start with a test that confirms the one assumption this rests on.

What sits behind a switch later, and what it costs:

| Rule | Why a switch | Cost |
|---|---|---|
| Every employer obeys the Michigan and federal minimum wage rows | It lifts rows in the baseline economy | The ADR343 re-measure, 52 periods by 3, on the Director's machine |
| The incumbents move bills of their own | It changes the county's rows in a play with no campaign | The same re-measure |
| The owners pay for a canvass | A fourteenth cash purpose | The money-journal CHECK ceremony, as on 15 December |

### F.5 Cut and deferred

Cut first if the lane runs late, in this order: step 8; the county pay floor of step 5 (the slice
keeps bills, roll calls, the veto, the void ordinance and the order when short); the members' door
order of step 3 (the organizer's own canvass stays).

Deferred, with the reason for each:

- The primary and party lines; backing another organization's candidate (NORTH_STAR: endorsements
  come after a working electoral system).
- The County Executive's election; Michigan's Legislature and Congress as contests (no roster).
- Districts with their own make-up (no residence data).
- The owners' campaign and its money (ceremony).
- The emergency manager (needs the state as an actor).
- The unlawful-strike tag's effect, City PD's rows as budget levers (collision with PR #1231).
- The seat's salary and drift in office.
- Paid door hours; the relief roll as a lever; the ballot initiative of Charter 7.112 (its
  threshold was not read).
- Courts; land use; licensing and environmental rules.
- Program 25 (ADR127 to ADR140) is not ported. Nothing here reads it.

## G. Seams

### G.1 PR #1231 (ADR347, another thread owns it)

This design builds on it and edits none of its files in the slice.

| PR #1231 | This design | Risk |
|---|---|---|
| `tiers.rs`: a page for each jurisdiction, nothing stored | The government reading lists the same three jurisdictions. After both merge, a `TierPage` gains a line for its body. Whoever merges second adds it | Low |
| `laws.rs`: adds `Jurisdiction::located` | Reads `Jurisdiction` and `parent` as on `dev`. Does not edit `laws.rs`; law rows live in a new file | None |
| `force.rs`, `detention*.rs`, `city_pd_period_events.rs`, `state_tree_turn.rs` | Not edited. The campaign's two new public record kinds are read by City PD's existing visit. Step 3 confirms that a case opens from any record that carries an organizer receipt | Medium: if City PD matches on record kinds, one arm is added in a file the PR rewrites. Land after its merge |
| New defines tables move the opening's pins | The slice adds no defines table; its terms are in `game.toml` | None if step 0's check holds |
| "When real state budgets come, these forces become ADR331 agencies with accounts" | The same event makes Michigan an actor that can hold seats, levy and take a county (E, item 1) | Sequenced after both |
| `scheduled payroll` in `tiers.rs` | The pay floor's grant uses the same reading of scheduled hours. Reuse it after the merge; until then step 5 computes it locally | Low |

### G.2 Other threads

- **ADR362 (merged).** The slice changes one call: `choose_debt_order` is skipped while an order row
  is in force. The debt book's bytes and its switch `public_debt` are untouched.
- **County Review.** The government step runs inside the county's period, after the session. The
  roster is read, never written.
- **The organization's growth (ADR363).** The members' door order moves the hours ADR363 R2 gives.
  A play that never sets it is ADR363's play.

### G.3 The campaign interface (another thread builds it)

Bound by `docs/agents/client-interface.md` (ADR350). Each reading is a value of
`OrganizerInspector`, registered in `crate::decision_surface` (UI-10), loaded by the one loader
pattern, and never shows an invented value, a default or a zero (UI-07).

**Reading `Campaign`.**

- **Decision question:** Whom must we reach before the count, and what does it cost us?
- **Signals:** the count as it stands for each seat we filed for; our reach by row; the hours and
  the fund; the periods left to the filing period and to the count.
- **Uncertainty:** none from dice. What is not known is stated as not known: the rows of a workplace
  we have not investigated, and so the holder's standing vote there.
- **Knowledge:** the known-only view holds our own reach and the rows we have investigated or have
  members in. The full view, in god mode, holds the whole count and the rule's text.
- **Actions:** declare a campaign; file for a seat; canvass; send members to doors or to workplaces.
  Each drafts the act, as "Where to organize" does.
- **Receipts:** the organizer's receipt; the candidacy record; the fee's payment receipt.
- **Archive subjects:** the organization; the body; the seat; each workplace.
- **`admin_debug_exempt`:** no.

**Reading `Government`.**

- **Decision question:** Who holds the county, what law is in force over us, and what can our seats
  do this period?
- **Signals:** each seat and its holder; each row of law by jurisdiction with its status and, for a
  preempted row, the row that preempts it; a row the economy does not read yet says so; the roll
  calls. With a seat: the county's ledger (cash, rows asked and paid, debt, rate, skips, which claim
  it protects).
- **Uncertainty:** none. A roll call's preview is exact.
- **Knowledge:** without a seat, only public records. Michigan and the nation show their bodies as
  held and their roads as closed, each with its reason.
- **Actions:** move a bill, with a seat.
- **Receipts:** the motion; the roll call; the row with its enacting act.
- **Archive subjects:** each jurisdiction; the body; each row of law.
- **`admin_debug_exempt`:** no. The development fixture of step 8 is.

**Notice `Election`.** It opens once when a count is news, and pauses play as a detention notice
does. Decision question: What did the count say, and why? It shows each seat's count by row: who
voted to keep, who switched, who stayed home, whom we never reached. It has no action.

## H. Questions for the Director

The document is designed on the recommended option of each.

1. **Who votes when no slate has offered them anything?**
   - Recommended: the households the body pays vote to keep it (B.3). Reason: it is a comparison on
     each household's own books, and it gives the holder a standing vote without a curve.
   - Alternative: nobody. Only a household a known programme moves votes. The first slate to file
     then wins on a handful of votes.
   - Alternative: an Observed standing vote, seeded from past returns and from turnout by income.
     The counts are then of real size. It adds a habit rule that compares nothing, and about 1.5
     days of data work.
2. **How are 15 seats decided when no household has an address?**
   - Recommended: 15 district seats, each an equal fifteenth of every row; only a door canvass lands
     in one district (B.1, B.2). Reason: it keeps Michigan's law, and it stays right when residence
     data arrives.
   - Alternative: one county-wide count, seats shared in proportion. Simpler, and a small
     organization wins seats sooner. It is not Wayne's law.
   - Alternative: one county-wide count, the winner takes all 15. Simplest. No stage between none
     and all.
3. **Does a ballot line carry votes?** This decides whether the road runs through the larger party's
   primary.
   - Recommended for 8 January: no. One count, at the general election, on the organization's own
     line. Reason: a line's loyalty is not a material tie the engine holds, and the slice is small
     enough to build.
   - Alternative, after 8 January: parties are organizations with their own standing voters, the
     August primary is a count, and a slate may contest a party's line from inside. This is the
     next design if the Director wants that fight in the game.
   - Alternative: both from the start. The slice does not fit before 8 January.
4. **In which year does period 1 open?**
   - Recommended: 2025. Reason: the opening's data are 2024's, and the first county count then falls
     at period 51, where the measured organization can contest it.
   - Alternative: 2027. The first count is at period 25, against an organization of about 240
     workers, and the next is at period 77.
   - Alternative: a Designed two-year county term, the law before the 2024 election. A count every
     26 periods. It departs from the law in force, so it must be labelled Designed.

## I. Judgment calls for the Director to check

1. A member household with nothing at stake at the county does not vote for its own organization's
   candidate. The one rule has no exception for members.
2. Owner households do not vote in the slice, because no lever of the slice touches their books.
3. The Executive stays in the owners' hands in the slice, so the organization needs 10 seats.
4. The fifteen counts come out alike except for the home district.
5. A canvass tells a household the truth of the whole programme, including what costs it.
6. The Commission of this design governs City PD's rows, because the game has one local account.
7. A campaign's acts are public records that City PD reads like any other. A lawful act gets no
   immunity.
8. The incumbents take no initiative in the slice. They only vote.
9. Voting spends a real hour of the household group's time.
10. In the slice nobody contests a seat the organization holds. The households the county pays then
    vote to keep the organization, as they voted to keep the incumbents, and the owners' campaign
    that would reach them is deferred.

## J. Numbers and their classes

| Number | Value | Class | Source or reason |
|---|---|---|---|
| Seats of the Commission | 15 | Observed | Wayne County Charter 3.111 |
| Term | 4 years from the 2024 election | Observed | 2021 PA 121; the Charter's own text still says 2 |
| Votes to pass | 8 | Derived | a majority of 15; the Charter's vote rule was not read |
| Votes to override a veto | 10 | Derived from Observed | two thirds of the commissioners serving, Charter 3.115(5) |
| Filing fee | $100, not refunded | Observed | MCL 46.411 |
| Filing deadline | 4 p.m., fifteenth Tuesday before the August primary | Observed | MCL 168.163, by MCL 46.411 |
| Election day | first Tuesday after the first Monday of November | Not read this session | MCL 168.641, to be captured at step 0 |
| Opening date | 1 January 2025 | Designed | question 4 |
| Election periods | 44, 51, 53 and the later cycles | Derived | the opening date and the law |
| District share | one fifteenth of each row | Derived | Charter 2.111; no residence data |
| Horizon of a comparison | 13 periods | existing | the Director's year (ADR344 Q3), as PF8 uses it |
| Hours for one household reached | 2 | existing Designed | `contact_hours`, `member_contact_cost_hours` |
| A member household's contact hours | 1 a period | existing Designed | `member_contact_hours` (ADR363) |
| `vote_hours` | 1 hour | Designed, Amendment AO | below |
| Michigan minimum wage | $12.48, $13.73, $15.00 | Observed | 2025 PA 1 (Senate Bill 8) |
| Federal minimum wage | $7.25 | Not read this session | 29 U.S.C. 206, to be captured at step 0 |
| Debt rates, bound, opening debt | as ADR362 | as ADR362 | unchanged |

**`vote_hours` under Amendment AO.** Value: 1 hour of a household group's free hours for each
household that votes. (1) Gameplay: a household with a small stake stays home, so a pledge must be
worth more than an hour to move anyone, and a programme's reach shows in the count. (2) Realism: a
vote costs time and not money, and an hour is the smallest cost the time book holds; no source for
the time a vote takes was read this session, so this is the designer's claim. (3) Effort: a
principled figure needs each household's distance to its polling place and its way of voting, which
the roster does not hold.

## K. Verified in code, and assumed

**Read in the code on `dev`:** the roster, its key and its roll-forward at every close; the county's
step and its three writes (`write_support_lines`, `hold_cap_to_lines`, `choose_debt_order`);
`DebtBook::choose` and `DebtOrder`; `PeriodOrders` and `RateOrder`, `OrganizationPaymentOrder`,
`FundPaymentOrder`; the thirteen cash purposes and the SQL check that names them; PF4's rule and
its filing as a capital strike; the adjustment rules `HiringWithinMeans`, `StopWithoutPay`,
`OwnerRestart`; `PublicVenueRecordKind`; `PerceivedThreat` and `public_acts_documented`; the grid
cells and `EventActor`; the closed practice and target lists and the pinned source hash; the
doctrine catalog; `CountyReviewState`'s canonical JSON and its optional fields; the register's
sections; `laws.rs`; `game.toml` and `[county_review]`, `[organizer.organization]`,
`[organizer.agitation]` in the defines. **Read on the PR #1231 branch:** `force.rs` (order of
weighing, the federal watch), the outline of `tiers.rs`, the diff of `laws.rs`, the file list.

**Differences from what was briefed:** the class hypergraph is on in the shipped game (`game.toml`,
`[class_hypergraph] enabled = true`), not off. "Capital strike" as built is an employer's pay cut
(PF4); no rule moves investment or a workplace out of a place.

**Assumed, each with the step that checks it:**

1. A table in `game.toml` moves no pinned digest (step 0).
2. `validate_orders` admits a rate order for a county-funded workplace (step 5).
3. The workplaces that receive the county's three grants are crews of the roster (step 2).
4. City PD opens a case from any venue record that carries an organizer receipt (step 3).
5. The members' contact hours can be given to doors by a standing order without moving the bytes of
   a play that never sets it (step 3).
6. An organization's class can be read from its member households each period (after the slice; the
   slice uses `has_ownership_income` for the incumbents and needs nothing more).
7. The size of the standing electorate. It is an output of step 2. No figure for it is claimed here.

## Sources

Read on 16 December 2026 unless marked.

- Wayne County Commission: 15 members, districts, four-year terms from 2024, 14 to 1 by party.
  <https://en.wikipedia.org/wiki/Wayne_County_Commission>
- Wayne County Charter, through 6 August 2024: sections 2.111, 3.111, 3.112, 3.115, 4.112. Article
  V (budget, deficits, debt limit) and section 7.112 (initiative and referendum) were not in the
  text retrieved.
  <https://www.waynecountymi.gov/files/assets/mainsite/v/2/commission/documents/county-history/charter-through-aug-6-2024-issued-9-27-24_1.pdf>
- MCL 46.411, county commissioner candidates: petition or a nonrefundable fee of $100; the deadline
  of a candidate for state representative. <https://legislature.mi.gov/documents/mcl/pdf/MCL-46-411.pdf>
- MCL 168.163: 4 p.m. of the fifteenth Tuesday before the August primary.
  <https://legislature.mi.gov/documents/mcl/pdf/MCL-168-163.pdf>
- 2015 PA 105, Local Government Labor Regulatory Limitation Act, MCL 123.1381 to 123.1396: sections
  3, 5, 7, 9 and 15.
  <https://www.legislature.mi.gov/documents/mcl/archive/2026/July/mcl-Act-105-of-2015.pdf>
- 2025 PA 1 (Senate Bill 8): the minimum wage schedule and indexing.
  <https://legislature.mi.gov/documents/2025-2026/billanalysis/LSB/htm/2025-LSB-0008-A.htm> and
  <https://www.michigan.gov/leo/bureaus-agencies/ber/wage-and-hour/min-wage>
- MCL 423.202, 1947 PA 336: "A public employee shall not strike".
  <https://www.legislature.mi.gov/documents/mcl/pdf/MCL-423-202.pdf>
- Wayne County's consent agreement: the Commission voted 12 to 2 on 6 August 2015; under it the
  county could impose terms on its bargaining units; released 20 October 2016.
  <https://route-fifty.com/management/2015/08/wayne-county-financial-emergency/118949> and
  <https://www.cbsnews.com/detroit/news/wayne-county-gets-ok-for-release-from-consent-agreement-on-finances/>
- Listed by a search and not read: Mothering Justice v Attorney General (Michigan Supreme Court, 31
  July 2024), on the Legislature adopting and then amending the 2018 wage initiative; Mich. Const.
  art. IX, section 31 (voter approval of a new local tax); MCL 421.29 (benefits and a labour
  dispute). None of them decides a point of this design.
- In the repository: ADR314, ADR323, ADR331, ADR334, ADR340, ADR341, ADR342, ADR344, ADR347 (on its
  branch), ADR348, ADR349, ADR360, ADR362, ADR363; the public agencies design of 28 November; the
  state and federal tiers design of 12 December (on its branch); `NORTH_STAR.md`;
  `CONSTITUTION.md` version 4.6.0.
