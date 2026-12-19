# Elections and government: design

**Date:** 16 December 2026. **Status:** Accepted by the Director on 19 December 2026 ("Yes, winnable": a county race is winnable through county relief, D.2). Decision record:
[ADR364](../../../ai/decisions/ADR364_seats_laws_and_the_county_election.yaml). Drafted against
`origin/dev` at `096b43dda` and against PR #1231 (`claude/project-thread-wuhu46`, not merged) at
`b2ef072e3`. Amended the same day, after the Director ruled on the four questions of Section H:
parties and the August primary are in the 8 January build (Section B.9), and Section L records what
the design takes from Victoria 3 and what it rejects. Section H now holds the four rulings and one
new question. Everything else is decided here, with reasons. Section I lists the judgment calls the
Director may want to check.

**The ask.** The Director, relayed by the coordinator: "once the state and federal governments are
built, here's where we can actually make a gameplay surface people can interact with. Is we can
design the electoral and government system, which effectively opens up the DSA play route." Then:
"nope i say we build it in for january 8 and try to squeeze it in". The first slice is to be built
and playable in the 8 January 2027 Wayne build. On the third card of Section H the Director ruled
that parties and primaries go in too, and that nothing else is cut to make room.

**Rulings this design works inside.** A legislature pursues what the class holding its seats takes
(ADR334). United States governments open held by owners, and elections change who holds seats.
Labour law comes first: the wage floor, hours, and the legality of organizing and striking.
Legality is a tag that changes what an act is, never a number. A law is a typed row. A vote is news
at N+1 and in force at N+2. Courts wait, behind a status of in force, enjoined or struck. Tiers are
escalating forces (ADR347, PR #1231). A short county chooses its creditors or City PD (ADR362). No
response curve is imposed (Constitution Article III, Amendment AM). A Designed number states the
three-part play test (Amendment AO). Non-player actors use the same act schema (ADR340). On 16
December the Director ruled the four questions of Section H: the households the county pays, and
that no challenger reached, keep the holder; 15 equal districts; parties and primaries are in; the
game opens in 2025 with the real four-year terms.

**In one paragraph.** A seat is held by an organization, on a party's line or on none. The Wayne
County Commission has 15 seats, and the owners hold all of them when the game opens, 14 on the
larger party's line and one on the smaller party's. At each count the game counts households, one
at a time: each party's primary in August, and the general election in November. A household
compares what its own books would hold from the county in the coming year under each slate it knows
about, and it votes when the difference is worth more than the hour a vote takes. A household the
county already pays, and that no challenger has reached, votes to keep what it has. So the county's
own payroll is the standing vote of whoever holds the county, and a challenger wins by reaching
those households with a programme that pays them more. A party's line carries no votes of its own,
so a seat is decided where the holder of the county stands: in a county the larger party holds,
at the larger party's primary. The organization's acts are: declare a campaign with a programme of
bills, file for a seat in a party's primary or without party affiliation, canvass, and move a bill
once it holds a seat. A bill that passes becomes a row of law two periods later. The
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
seated, the period its term ends, the event that seated it, and the party line it was won on, or
none (B.9.1). The holder is an organization. The
game has no person nodes, and only concrete organizations act (PER-269). The organization names one
of its members as the candidate, because the law requires a named person, and that name is a public
record (C.3).

The owners' seats are held by one organization named by place and kind, "Wayne County incumbents".
The game never speaks in a real organization's name (ADR334 V5), so no real party appears: the two
parties of B.9 are "the larger party" and "the smaller party".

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
  price. Every household knows this, because it is in its own books. Its pay from a crew is its
  people's shares of the crew's wages at the rate the period paid: the crew's whole hours divided
  exactly among its people, and the hours left over, then the millionths of a dollar left over,
  given one each to its people in the roster's order (rows in order; in a row, district by district
  in seat order, those nobody reached first), as B.1 gives a row's remainder to the districts.
  People at work away from their home crew are paid as the host's people are, and that pay is
  placed with their home crew's rows as the County Review places away wages: the crew's hours, then
  its millionths left over, go to its own people present and to each home crew's people away there in
  proportion, by largest remainder, so a crew whose people are all away has no row of its own and a
  household paid at home and away holds both (2026-12-17). The crew's own part is shared among its
  people as above. A home crew's part is shared the same way among as many of the home crew's
  people as were away there, and no others, because a person away is one household's earner: a home
  crew's people away are its first people at work in the roster's order, host by host in order of
  crew, so each person away adds at most one household to the county's payroll (2026-12-17).
- Under a slate whose programme h knows: the same amount, changed by the programme's rows as each
  row's own arithmetic changes it (D.2).
- Under a slate whose programme h does not know: nothing. It cannot count on anything from it.

The holder here is the organization that holds the county: the body's holder (A.3), where it stands
on h's ballot. When the game opens it holds every seat, so it is also each seat's holder. Section
B.9.5 reads the rule once a seat has changed hands, and Section H, question 5 asks the Director to
confirm that reading.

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
- **Money** enters three ways. The filing fee in a party's primary is $100 (Observed, MCL 46.411),
  paid by the organization to the county's account as bail already is (`OrganizationPaymentOrder`).
  The road without party affiliation pays no fee and needs a petition instead (B.9.2). After the
  slice the organization may pay households for door hours at the going wage (`FundPaymentOrder`,
  an existing path), so money buys hours at the price of hours and nothing else. The owners' money
  is the third way, and it waits (C.2).

### B.7 The calendar

The engine keeps no calendar date. A period is 28 days and a year is 13 periods. This design fixes
the opening date at 1 January 2025 (Section H, question 4) and puts each event in the period that
holds its legal date.

| Event | Law | 2028 | 2032 | 2036 | 2040 | 2044 |
|---|---|---|---|---|---|---|
| Filing closes, in a party's primary | 4 p.m. on the fifteenth Tuesday before the August primary (MCL 168.163, by MCL 46.411) | 44 | 96 | 148 | 200 | 252 |
| Qualifying petitions close, without party affiliation | 4 p.m. on the 110th day before the general election (MCL 168.590c) | 47 | 99 | 151 | 203 | 256 |
| The primary count | the Tuesday after the first Monday of August (MCL 168.534) | 47 | 99 | 152 | 204 | 256 |
| Nominees are news | N+1 | 48 | 100 | 153 | 205 | 257 |
| The count (general election) | first Tuesday after the first Monday of November | 51 | 103 | 155 | 207 | 259 |
| Result is news | N+1 | 52 | 104 | 156 | 208 | 260 |
| Seated | 1 January; also N+2 | 53 | 105 | 157 | 209 | after the game |

The legal date of seating and the ruling "in force at N+2" give the same period in every cycle
above. A campaign of 260 periods holds five county elections. In 2028, 2032 and 2044 the qualifying
date and the primary fall in one period. The qualifying date is the earlier, so the engine checks
petitions before it counts the primary. The state elections of 2026 (primary at period 21, general
at 24) are not played.

A campaign may be declared in any period. Real committees form long before a filing deadline. So the
electoral surface is live from period 1: the organization declares, canvasses, and reads the count
as it stands. A campaign is declared for one cycle and ends at that cycle's general count (B.9.6).

### B.8 What the rule does not model

- **Habit and party loyalty.** No household votes because it voted before, or for a party's name.
  The Director's ruling on question 1 of Section H keeps it so.
- **The line's own pull.** A ballot line carries no votes of its own (B.9.5). The straight ticket,
  by which a line carries votes in life, is not counted.
- **The owners' own votes.** No lever of the slice touches an owner household's books, so owners do
  not vote in the slice. The county's payroll votes for them (I.2).
- **Persons.** A household votes as one. The roster counts households.

### B.9 Parties and the primary

The Director ruled on 16 December that parties and primaries are in the 8 January build. This
section is that design. It answers the question Section H asked, whether a ballot line carries
votes, and the questions the ruling opens: what a party is, who stands where, who votes in a
primary, what a seat won on a party's line does, and what the owners do about it. Section L gives
what it borrows from Victoria 3.

#### B.9.1 A party is a line

A party in the engine is a row: its number, its name, its standing in Michigan law, and the seats
held on its line. It has no fund, no members, no hours and no acts. It is not an organization. The
reasons:

- Only concrete organizations act (PER-269). What is done in a party's name in a county race is
  done by organizations: a candidate's committee, the county party's committee. The engine models
  each of those as an organization when it acts.
- A party that acted would need a will, and a will needs a class. Once the organization wins a
  primary, the larger party's line carries seats held by two classes. A rule for what "the party"
  wants would have to weigh them, and Amendment AM forbids a score that does that.
- The party's power in Wayne that the engine can count is already counted: the payroll of the body
  its majority holds (B.3, B.9.5).

Michigan law gives a party its line. A party whose principal candidate took 5 per cent or more of
the vote for Secretary of State nominates at the August primary, and a smaller one nominates by
caucus or convention (MCL 168.532, Observed). The slice has two parties, and both nominate at the
primary. The game names them by place and kind and never by their real names (ADR334 V5): the
larger party and the smaller party, by their seats on the Commission at the opening. The names do
not follow later counts.

At the opening the incumbents hold district 9 on the smaller party's line and the other 14 on the
larger party's (Observed: Wikipedia's table of the Commission). The neighbourhood hex where a
canvass lands is on Detroit's east side (`[organizer.agitation]`), and the seven districts that
include Detroit all sit on the larger party's line, so the home district does too. One organization
holds both lines, because the owners' seats vote alike on every lever of the slice whatever their
line (A.3). Splitting the incumbents into one organization for each party changes no roll call and
no count in the slice. It waits for a lever that divides owners.

A seat row gains its line: the party it was won on, or none.

#### B.9.2 Who stands, and on which line

A slate stands for a seat in one of three ways.

1. **The holder stands again.** The incumbents stand again for every seat they hold, in the primary
   of the line they hold it on, at every cycle, without an act. Their filing is certain, and they
   keep no books in the engine, so their $100 is named and not moved (B.9.7). This is how the count
   already treats a holder (B.4). An organization that holds a seat stands again only by filing, by
   one of the two roads below, and pays what any slate pays.
2. **In a party's primary.** An organization files for the seat in one party's primary by the
   filing period, at 2 hours and $100. Michigan nominates and elects commissioners "by partisan
   elections", and the fee stands in place of the nominating petition (MCL 46.411). Michigan keeps
   no roll of party members (its primary is open, Ballotpedia), so the slice lets an organization
   file in either party's primary. Section B.9.6 compares the roads this gives.
3. **Without party affiliation.** An organization files a qualifying petition by 4 p.m. on the
   110th day before the general election (MCL 168.590c), which falls in the period of the primary
   or the one before it (B.7). The law allows no fee in its place (MCL 168.590). It needs about 900
   signatures: MCL 168.544f gives 900 to 1,500 for a district of 100,000 to 199,999 people, and MCL
   168.590b reads 2 per cent of the district's votes for governor. Which governs a county
   commissioner was not settled this session. Step 10 captures the statute's minimum. In the engine
   a signature is a household of the district that the organization has reached since its campaign
   was declared: the canvasser who reached it carried the petition. So the petition costs hours and
   no money, and only an organization that has canvassed the district can meet it.

A fourth road shows as closed, with its reason. A new party qualifies only statewide, by a petition
of 1 per cent of the last vote for governor with at least 100 signers in each of half Michigan's
congressional districts (MCL 168.685). An organization of one county cannot meet it.

The campaign is declared as before, and the road is chosen seat by seat when the organization
files. An organization stands once for a seat in a cycle: in one party's primary, or without
affiliation. Michigan bars a person on one party's primary ballot from being another party's
candidate at that election (MCL 168.695). The slice applies the rule to the organization that names
the person, and it matches the count's own rule that an organization has one slate. The
organization may take one road in one district and another road in another.

#### B.9.3 The primary

A primary is counted for each seat and each party whose primary for that seat has two slates or
more. A primary with one slate is not counted, and that slate is the party's nominee.

Michigan's primary is open. A voter may vote on one party's ticket only, and a ballot voted on two
is void (MCL 168.576). So every household of the district may vote in a primary, and in one at
most. A household takes the ballot of the party whose contest for its seat moves it most: in each
contested primary its lead is the largest V of B.3 among that primary's slates, less the next. It
votes there when that lead exceeds a vote's cost and it has the hour, by the one rule. Nothing else
decides which ballot it takes: no registration, no habit and no label. In the slice only one
primary of a seat can be contested (B.9.7), so the choice of ballot is held by a test and decides
no count.

The slate with the most votes is the nominee (MCL 168.581, as Ballotpedia gives it; the section was
not read). A tie keeps the holder. Where the holder does not stand, a tie goes to the slate that
filed first, then to the lower organization number. That is a Designed rule: no source for
Michigan's rule on a tied primary was read, and the count has no lot (B.4). A primary's votes cost
their hours in the primary's period. The result is news at N+1, and from then the nominee stands on
the line.

#### B.9.4 The general election

The general election for a seat has on its ballot each party's nominee and each slate that
qualified without party affiliation. A line has a nominee in the engine only where an organization
stands on it. In life a party may name a candidate in a district it does not hold. The slice leaves
such a candidate out, because no organization of the engine stands behind it: it reaches nobody and
the payroll does not vote for it (B.9.5), so leaving it out changes no count. A seat with one slate
on its ballot is not counted, and that slate takes the seat. Otherwise the count is B.3 and B.4.

#### B.9.5 A line carries no votes

This answers Section H, question 3. A ballot line carries no votes of its own. A household's rule
compares what its own books would hold, and a label changes nothing in a household's books.

The one vote a line could seem to carry is the payroll's. The households the county pays, and that
no slate on their ballot has reached, vote to keep what they have (the Director's ruling on question
1). What they have is paid by the county under the appropriation the body's majority passes, not by
their district's seat. So this design reads "the holder" of B.3 as the organization that holds the
body (A.3), on whatever line it stands. Where it stands on a household's ballot, its slate is worth
what the county paid. Where it does not stand, no slate on the ballot is one the household can
count on, and the household does not vote. The standing vote never passes to a line. Section H,
question 5 asks the Director to confirm this reading, because it decides what happens to a seat the
organization wins (B.9.6).

So a seat is decided where the holder of the county stands. In a county the larger party holds, the
incumbents stand in the larger party's primary in every seat they hold on its line. An organization
that files there meets the payroll in August, and in the slice the general election in November then
has no other slate. An organization that files without affiliation, or in the smaller party's
primary, meets the same payroll in November, on the larger party's line.

Michigan's general ballot has a straight-party option (Mich. Const. art. II, section 4, as 2018
Proposal 3 amended it): a voter who comes for the top of the ticket can mark the whole line with one
choice. That is how a line carries votes in life. The engine cannot count it, because it counts no
stake in the races at the top of the ticket (no roster for Michigan or the nation, A.1), and the
ruling on question 1 declined a turnout score. So the slice understates the line's pull in
November, and the understatement favours the road without affiliation. It is a stated departure.

#### B.9.6 The roads, and a seat in office

For a seat the incumbents hold on the larger party's line, as they hold the home district:

| | In the larger party's primary | In the smaller party's primary | Without party affiliation |
|---|---|---|---|
| Files by | the filing period: 44, 96, 148, 200, 252 | the same | the qualifying period: 47, 99, 151, 203, 256 |
| Costs | 2 hours and $100 | the same | 2 hours and a qualifying petition: about 900 reached households of the district |
| Decisive count | the primary: 47, 99, 152, 204, 256 | the general: 51, 103, 155, 207, 259 | the general |
| Against | the incumbents, with the payroll's standing vote | the incumbents as the larger party's nominee, with the same standing vote | the same |
| If it wins | the line's nominee; in the slice the general has no other slate | the seat | the seat |
| In office | votes as its holder decides (A.3) | the same | the same |
| Next cycle | it files again; the incumbents file against it in the larger party's primary | it files again; the incumbents are the larger party's nominee against it | it files a new petition; the same |

The roads meet the same households. The road through the larger party is decided in August, four
periods sooner. The other two are decided in November and give the canvass four more periods. The
engine gives a line no pull (B.9.5), so the smaller party's primary is the road without affiliation
at the fee's price, filed three periods sooner. In life the larger party's straight-ticket voters
weigh against the smaller party's nominee in a district the larger party holds. The slice counts no
straight ticket, so it overstates this road as it overstates the road without affiliation (B.9.5,
I.12). No road goes round the payroll.

A line binds no vote in office. No law makes a caucus bind its members, and a Designed binding would
fail the realism test of Amendment AO. So a seat won in the larger party's primary votes as its
holder decides, like any other (A.3), and the roll call on the organization's bill is 14 to 1 on
any road (E.2). The Commission's own rules, which may give its chair the agenda, were not read. A
caucus's hold on the agenda is the first place a line would bind, and it waits until they are read.

A seat is won again at every cycle. A campaign is declared for one cycle and ends at its general
count. A programme is the cycle's: the next campaign declares its programme again, and a household
knows the slate on the ballot it is given. So the next cycle's reach starts again from the
organization's members, and to keep its seat the organization files again by one of the roads. At
the next filing period the incumbents file against the seat (B.9.7), and while they hold the body
the payroll votes for them (B.9.5). So the organization keeps a seat only where its members and its
canvass still move enough of the households the county pays (E.9). With 8 seats it holds the body,
and the payroll's standing vote becomes its own wherever it stands (E.10).

#### B.9.7 What the owners' side does

Each reply is an act in the one act schema (ADR340), or a rule already built.

- **It stands again** in every seat it holds, on that seat's line, without an act (B.9.2).
- **It files against every seat another organization holds**, at each filing period, in the primary
  of the line it held that seat on at the opening: against the holder in that primary where the seat
  is still held on that line, and as that line's nominee in the general where it is held otherwise.
  It names one of its members. The act is filed as `EventActor::Organization`. Its $100 and 2 hours
  are named and not moved, because the incumbents keep no books in the engine, as ADR347 names the
  forces' payrolls. Under Amendment AN the filing is the top act of its ranking: it costs the owners
  almost nothing and can only win seats.
- **It holds the payroll's standing vote** while it holds the body (B.9.5).
- **In office** its seats vote by class and its Executive vetoes (A.3), unchanged.
- **It does not canvass and pays for nothing** in the slice. The owners' money waits for the
  fourteenth cash purpose (C.2). In life a primary is where that money is spent, so the slice
  understates the owners' reply in August. This is the first hole the slice leaves in the party
  road.

The incumbents file only against a seat another organization holds. So in a game where the
organization never wins a seat they take no act, and that game keeps every byte (F.4). In a seat
they hold they meet the organization in one primary at most, because they stand there and an
organization stands once. So only one primary of a seat can be contested in the slice.

#### B.9.8 Amendment AM statement

- **The rule for one member:** the one rule of B.3, applied in the primary that moves the household
  most, and again in the general election.
- **The amounts compared:** as B.5, in the period of each count.
- **The population:** the roster's households, row by row, at each count.
- **The shape follows from spread:** as B.5. A primary adds no constant and no curve.
- **The line test (a required test of step 11):** give every slate of a count another party's line,
  or none. The count must not change. The test fails if any household's vote follows a label.

Parties and primaries add no Designed number. That a reached household signs a petition (B.9.2) and
the tie rule of B.9.3 are Designed rules, not numbers.

#### B.9.9 What this leaves out

- **The straight ticket** (B.9.5).
- **The caucus's hold on the agenda** (B.9.6).
- **The county party's committee.** What it holds, its endorsement and its money, moves no vote the
  engine counts until the owners' money exists.
- **Minor parties**, which nominate by caucus or convention (MCL 168.532), and **write-in
  candidacies**.
- **The owners' money in a primary** (B.9.7).
- **Michigan's and the nation's primaries**, for want of a roster (A.1).

## C. Acts

### C.1 The organization's acts

Each act is an `OrganizerChoice` and files into the 3x3 grid through `organizer_choice_practice`.
Each costs the organizer's hours as every act does. Each has an eligible actor, a target, a cost, a
preview and a receipt (Article III).

| Act | Grid cell | Where | Target | Cost | Requires | Public record |
|---|---|---|---|---|---|---|
| Declare a campaign, with a programme of bills | Build organization, Organization | the organization's hex | the organization | 2 hours | no campaign standing | none until filing |
| File in a party's primary | Build organization, Other actors | the county | a seat of the body, on one party's line | 2 hours and $100 | a campaign; a member to name; the period is at or before the filing period; the fund holds the fee; no other candidacy of the organization for the seat this cycle | the candidacy, naming the member and the line |
| File without party affiliation | Build organization, Other actors | the county | a seat of the body | 2 hours | a campaign; a member to name; the period is at or before the qualifying period; the households of the district it has reached in this campaign are at least the petition's signatures; no other candidacy for the seat this cycle | the candidacy and its petition, naming the member |
| Canvass | Project power, Population | the neighbourhood hex | households of the home district | 2 hours | a campaign | the canvass, as a contact is public |
| Send members to doors, or back to workplaces | Manage resources, Organization | none | the organization's members | none: a standing order | a campaign; members | none of its own; the members' contacts are already public |
| Move a bill | Project power, Other actors | the county | the body | 2 hours | a seat | the motion and the roll call |

A canvass files as `Organize`, a base practice, so every doctrine line may run a campaign. The two
filings and moving a bill file in their cells with no practice id. The practice list is closed and
its source is pinned (`PRACTICE_INTENT_SOURCE_SHA256`). This design does not add a tenth practice,
because that moves a pin. The event's kind and writes carry the meaning until the list is next
revised.

Previews are exact, because the count has no dice. The preview of a canvass shows the households it
would reach by row, as far as the organization knows the rows. The preview of a programme shows the
count as it would stand. The preview of a filing shows the counts it would meet, the primary's and
the general's, as they stand, and for a petition the signatures it holds against those it needs.
The preview of a bill shows the roll call.

### C.2 The opponents' replies, in the same schema

| Actor | Reply | Mechanism | Built today |
|---|---|---|---|
| The incumbents' seats | Vote against a bill that pays their class nothing; the Executive vetoes it | The roll-call rule of A.3, filed as an act of `EventActor::StateApparatus` with its rule in the body | New, in the slice |
| The incumbents, at each cycle | Stand again for every seat they hold, in the primary of its line | B.9.2, without an act: the count already treats a holder so | Yes, as the holder of step 2. The line is new |
| The incumbents, against a seat another organization holds | File against it at each filing period, in the primary of the line they held it on at the opening; while they hold the body, the payroll votes for them | An act of `EventActor::Organization` (B.9.7), its fee named and not moved; the standing slate (B.9.5) | New, in the slice |
| The county's creditors | Each payment the county skips adds 200 basis points to its rate, to the legal highest of 1,800 | ADR362 R4 | Yes |
| Employers, against a wage floor | Cut pay one step when they lose money and seekers would take the work; hire only what their money pays; stop when they cannot pay | PF4 (`adjustment/pay.rs`, filed as `PracticeId::CapitalStrike`), `HiringWithinMeans`, `StopWithoutPay` | Yes. Reached only when a floor binds private employers, which the slice cannot do (D.4) |
| City PD | Documents the campaign's public acts and opens cases | Its paid visit reads the venue's records (ADR344) | Yes; the two new record kinds are new |
| The state and federal forces | Weigh the best-documented member; the federal force watches while any member shows in public records and detains after three quiet periods | ADR347 C.4, C.5 (PR #1231) | On the PR branch |
| Michigan | A row forbids a local wage, hours, leave or strike rule for private employers | An Observed row of law with a preemption (D.4) | New, as a row. It takes no act |
| Michigan, against a county that skips its creditors | A financial review, then a consent agreement or an emergency manager | 2012 PA 436. Wayne County itself entered a consent agreement in August 2015 and left it in October 2016 | No. Deferred (ADR362 R10). Section E names the hole this leaves |
| Owners' organizations | Pay for a canvass against the programme; in life a primary is where this money is spent (B.9.7) | A payment from a business to an organization | No. It needs a fourteenth cash purpose, which is a schema ceremony. After the slice |

The incumbents' one act of their own initiative in the slice is to file against a seat another
organization holds. They move no bill and run no canvass. So a game in which the organization
declares no campaign keeps every byte it has today, and the incumbents act only once the
organization has won a seat.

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
| County relief (19 December) | Place | the county's relief roll | the units each household holds | the relief session of each period the row is in force pays each unit at the row's price where that is above the unit price; the county's money bounds it as it bounds every line | a household holding units: the rise, times its units, times 13 |
| Minimum wage (Observed) | State 26 | employers in Michigan | not read by the economy yet | nothing yet | none |
| Local labour preemption (Observed) | State 26 | local governmental bodies | the levers a lower row uses | the status `preempted` on a covered lower row | none |
| Public strike ban (Observed) | State 26 | public employees | not read yet (C.3) | nothing yet | none |
| Minimum wage (Observed) | Nation | employers | not read yet | nothing yet | none |

The Michigan minimum wage row is a schedule: $12.48 from 21 February 2025 (period 2), $13.73 from 1
January 2026 (period 14), $15.00 from 1 January 2027 (period 27), then indexed (2025 PA 1). The
economy does not read it yet. The surface says so in those words (UI-07). Making every employer obey
it changes the measured economy, so it sits behind a switch with a baseline ceremony (F.4).

County relief was added by the Director's ruling of 19 December 2026 ("Yes, winnable", answering
whether a county race can be won, through county relief, as a trade-union strike can). It is the
lever that moves the relief roll, which is about three in four of the households the county pays at
the opening, so a campaign that pledges it and reaches more of its district's county-paid
households than it leaves unreached takes the seat (ADR364 R24). On Wayne's opening the least reach
that wins district 1 with relief at twice the unit price is 26,800 of its 46,768 households, 2,730
votes to 2,726 (`national_standing_electorate`). No row of Michigan preempts it: it is the county's
own spending.

**Its legal status in Michigan is Designed.** Michigan's cash assistance is the state's, not the
county's. The Social Welfare Act puts the full cost of general relief on the state from fiscal
1979-80 (MCL 400.18), and the county department the Act charges with granting general assistance
(MCL 400.55(a)) acts as the state department's agent (MCL 400.55(n)). Michigan ended general
assistance for adults without children in October 1991 ("nearly 83,000 childless adults lost
monthly payments", The Christian Science Monitor, 24 March 1992), and what remains of cash aid, the
Family Independence Program and State Disability Assistance, is administered by the Michigan
Department of Health and Human Services. A county board may still appropriate, "within its
discretion", the funds "necessary to maintain the various welfare services within the county" (MCL
400.70), and 2015 PA 105 closes wages, hours and organizing, not relief (MCL 123.1385 to 123.1389).
So the design reads county relief as the Commission's appropriation for the county's own relief
roll, on top of whatever the state pays, which no row the design read preempts. This is a creative
reading, under the owner's word that the game is not a real-life simulator ("we can be a little
creative with the interpretation here"): the County Review's relief roll is itself the game's own
construct (ADR301), and no court has been asked.

The county pay floor is not preempted. 2015 PA 105 defines "employer" to exclude a local
governmental body (MCL 123.1383), so the county's wages for its own workers are outside the act.
This is the design's reading of the definition, not a court's.

Step 10 adds four Observed rows of Michigan election law. They are not levers: no body of the slice
can write them, and the count and the filings read them as rules. Commissioners are nominated and
elected by partisan elections (MCL 46.411). A voter votes on one party's ticket in a primary (MCL
168.576). A person on one party's primary ballot is not another party's candidate at that election
(MCL 168.695). A new party qualifies only statewide (MCL 168.685). Each shows in the Government
reading with its source, and the last shows the road of a new party as closed (B.9.2). The road to
change any of them is the Legislature, closed as in D.4.

### D.3 From bill to law

A seat-holder moves a bill in period N. The body's vote is recorded at the close of N+1 and is news
for all: one act of the body, naming each seat's holder and vote, and the veto if there is one. A
bill that passed is a row with status `pending`, and it is in force in N+2. This is ADR331 G15
applied to a law: a body's choice is a vote at the close of N+1 and lands in N+2.

A bill whose mover holds no seat when its roll call comes lapses, as a legislature lets such a bill
die: the mover lost its last seat at the seating of N+1, or at the seating of the period it moved
the bill in. The body takes no roll call and nothing is enacted, and the county administration's act
`county_motion_lapsed/<lever>/mover_holds_no_seat` says so, citing the motion.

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

**E.2 A seat without the body (slice).** A canvass in the home district wins one seat: in the larger
party's primary at period 47, or in November at period 51 on the other roads (B.9.6). The
organization is seated at 53 and moves its bill. The roll call is 14 to 1, on the record, whatever
line the seat was won on. The seat opens the county's ledger to the organization (Section G).
Mechanism: the roll-call rule. New.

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

**E.9 The incumbents take the seat back (built in the slice, played after period 52).** The
organization wins its home seat in the larger party's primary at period 47 and is seated at 53. Its
campaign ends at the general count of period 51. At period 96 the incumbents file against the seat
in the larger party's primary (B.9.7). While they hold the body, each household the county pays that
the organization has not reached in its new campaign votes for them at period 99 (B.9.5). So the
organization keeps the seat only if it declares again, files again, and its members and its canvass
reach enough of the payroll again. A seat is held for one term and won again at the next count.
Mechanisms: the incumbents' filing and the standing slate. New.

**E.10 The organization holds the county (with 8 seats).** With 8 seats the organization holds the
body (A.3). Under B.9.5 the payroll's standing vote is then its own wherever it stands, and at the
next cycle it can file for the other seats with that vote behind it. The incumbents then face what
the organization faced: a seat is won by reaching the households the county pays. In the slice they
cannot, because they do not canvass and the owners' money waits (C.2). So once the organization
holds the body, nothing in the count of the slice takes it back. The county's shortfall (E.5) lowers
what the payroll is paid, but not whom it votes for, because no other slate has reached it. What
answers a county held against the owners is the state taking it and the owners' money (items 1 and
3 below), and neither is built. Under the alternative of Section H, question 5, neither E.9 nor E.10
happens: a seat once won is kept, and a seat the incumbents hold stays theirs. Mechanism: the
standing slate. New.

**Chains that need a mechanism that does not exist yet.** Each is named so that nobody reads it as
built.

1. **The state takes the county** (2012 PA 436). Without it, a county the organization holds can
   skip its creditors for ever at 18 per cent. This hole opens only with 10 seats. It is the first
   thing to build after the slice, and it needs Michigan as an actor with an account.
2. **Capital strike against a private wage floor.** The reply is built (C.2), but no private floor
   can take force until the economy reads the state row, behind its switch.
3. **Owners' money in a campaign.** One schema ceremony. Until it exists the owners contest a seat
   only with the payroll's standing vote (B.9.7), a primary is fought by doors alone, and a body the
   organization holds is not contested at all (E.10, I.10).
4. **Drift in office.** Needs the seat's salary and the `meeting-binds-members` tag (C.4).
5. **Courts.** A status only.
6. **Capital leaving the county.** The engine has no rule that moves a workplace. Not designed here.

**What the player can take from this.** The count shows that the state's own payroll is its
electorate. The preemption row and the tiers show that a county is not where the rule over labour
sits. The debt shows who is paid first. A seat belongs to an organization and never to a person. A
party's line is lent at each primary and binds nobody. The payroll votes for whoever holds the
county, so to win the party is to become the county's payroll, and then to have to pay it. None of
this is told to the player. Each is a receipt. The road is not rigged to fail: E.8 can
happen, and every failure above is a rule that also binds the other side.

## F. The 8 January slice

### F.1 What the slice is

Campaign; filing on a party's line or without one; the August primary and the November count;
seats on two party lines, and the incumbents' filing against a seat they lost; roll calls; three
county levers and the Observed rows above them. One body, with two readings and one notice in the
client.

### F.2 Honest fit

The Director ruled on 16 December that parties and primaries go in, and that nothing else is cut to
make room. With them the engine work below is 17.5 thread-days and the client work is 3. Steps 0, 1
and 2 are built on the branch (4 days), so 13.5 engine days remain, against about 12 thread-days to
8 January with other threads running. One engine lane does not fit.

It fits in two engine lanes, and only if nothing slips. Steps 10 and 11 add files to the engine's
government module and touch neither the organizer nor the tick, so a second engine thread takes them
now: 2.5 days. The first lane takes steps 3, 12, 4, 13, 5, 6, 14, 8 and 9 in that order: 11 days
against about 12. Step 12 needs step 10's lines and step 13 needs step 11's primary, so the second
lane must land each before the first lane reaches it, by day 2 and by day 5. The client lane is 3
days, after step 6's types exist. If a lane runs late the cuts of F.5 apply, and each now needs the
Director's word.

One more thing must be said plainly. With the opening date at 1 January 2025 the first primary is at
period 47 and the first general count at period 51. ADR363 measured an organization of about 1,800
workers at period 52. A first campaign is most likely lost, to the payroll (E.1): at the primary in
period 47 on the larger party's road, in November on the others. A seat is most likely first held
from period 105, and the incumbents file against it at period 148 (E.9). A tester who plays 52
periods campaigns, reads both counts as they stand every period, and sees the night of the count
that decides its road. To let a tester see seats, roll calls and law in force on 8 January, step 8
adds a development fixture. It is a fixture, not play, and the surface that shows it is marked
`admin_debug_exempt`.

### F.3 The build, in order

Every step is test-first: the named tests are written and seen to fail before the code. Steps 0, 1
and 2 are built on the branch. Steps 10 to 14 are the parties and the primary of B.9, and F.2 gives
the order the two engine lanes take them in.

| Step | Work | Days | Crates and files | Tests, red first | Switch, pin, ceremony |
|---|---|---|---|---|---|
| 0 | Capture the body's Observed terms and the calendar. Built on the branch (`a1c6bf7` to `f8bd19c`) | 0.5 | `content/scenarios/national-rebuilt/game.toml` (`[county_government]`); `babylon-persistence` `national_economy/policy/game.rs`, `policy/admission.rs` | `tests/national_game_policy.rs`: the table is read, and absent it is off; calendar: filing 44, count 51, seated 53, and the four later cycles | One pin moved: the national game's captured defines digest, re-pinned in `343672f`. Wayne's opening pins did not move |
| 1 | Law rows and bodies. Built on the branch (`77416f2` to `c319d41`) | 1.5 | `babylon-practice-contract` new `government.rs` and `government/{law,body,calendar}.rs`; `lib.rs` | `tests/government/law.rs`: a county private pay floor is `preempted` by the Michigan row and names it; the minimum wage row's value at periods 1, 2, 14 and 27; two floors compose by the higher; canonical bytes; a lever off the list is refused. `tests/government/body.rs`: 8 passes, a veto needs 10 | None |
| 2 | The count. Built on the branch (`00c285e` to `5a1c342`) | 2 | `babylon-practice-contract` `government/election.rs` | `tests/government/election.rs`: each row of the table in B.3; a seat nobody challenges is not counted; the fifteenth split is exact and its remainders follow seat order; hours are charged and votes stop when a group's hours run out; the mutation test of B.5; one state gives one count. Output: the standing electorate by row on Wayne's opening | None |
| 3 | The organization's acts | 2 | `babylon-practice-contract` `organizer/types.rs`, `organizer/organization.rs`, `organizer/organization_period.rs`, `event/adapters.rs`, `public_venue.rs` | `tests/organizer/campaign.rs`: each act admitted and each refusal (no campaign, past the filing period, fee not covered, no member to name, no seat); the grid cells; members' hours go to doors or to workplaces and never both; a campaign nobody declares leaves every byte | None. `ORGANIZER_SCHEMA_VERSION` stays where optional fields allow it, as ADR360 and ADR363 did |
| 4 | The county's period holds the government | 1.5 | `babylon-tick` `material_world/county_review_execution.rs`, new `material_world/county_government.rs`, `register.rs` (`set_county_review`), `causal_events.rs`; `babylon-practice-contract` `county_review/codec.rs` (`CountyReviewState.government`, absent when none) | `material_world/county_government_tests.rs`: a fixture counts at 51 and seats at 53; the events carry their causes; the fee moves as an organization payment; replay gives the same bytes; with no campaign the county's frame is byte-identical to today's | None. No new cash purpose. No register version |
| 5 | Moving a bill; the order when short; the county pay floor | 1.5 | `babylon-practice-contract` `government/body.rs`; `babylon-tick` `county_government.rs`, `material_world/pay_fight.rs` (orders) | A bill moved at N is news at N+1 and in force at N+2; an in-force order row sets `protects` and `choose` is not called; the floor lifts only rows under it; a PF4 cut is restored at the next opening; the grant rises by the exact sum; the county is short sooner than without the row. First test: `validate_orders` admits a rate order written for a county-funded workplace | None. No rule of `babylon-material-circuit` is edited |
| 6 | Readers | 1 | `babylon-persistence` new `national_economy/government.rs`, new `observer_reader/government.rs`, the organizer view | The known-only view holds only what the organization knows; the full view holds the whole count; a seat opens the county's ledger; a value not held is refused by name | None. `laws.rs` is not edited |
| 7 | The client (another thread) | 2 | `babylon-client` `navigation/`, `organizer/`, `decision_surface` | Section G.3 | `interface_gate.toml` allowance rows if a hand-built node is added |
| 8 | Development fixture: the organization opens with seats | 0.5 | a test game policy beside `game.toml`; `babylon-tick` tests | E.3 to E.6 play through on the fixture | None |
| 9 | Measured 52-period plays with a campaign, one on each road, and the record | 1.5 | `reports/`, ADR364 `implementation_status` | Each play's reach; the primary's and the general's counts as they stood each period, side by side; the election records; byte-identity of a play with no campaign | None |
| 10 | Parties, lines and candidacies | 1 | `babylon-practice-contract` new `government/party.rs` (the two parties, a line, a candidacy); `government/body.rs` (a `Seat` gains its line, and the opening takes lines); `government/law.rs` (the Observed election-law rows of D.2, which no body can write); `government/calendar.rs` (the qualifying period, the nominees' news); `game.toml` `[county_government]` (the parties, the opening's lines, the petition's signatures); `babylon-persistence` `national_economy/policy/game.rs` | `tests/government/party.rs`: at the opening district 9 is on the smaller party's line and the other 14 on the larger's, all held by the incumbents; a seat's line is in its canonical bytes; an unknown line is refused by name; the calendar gives 44, 47, 47, 48, 51 and 53 in 2028, and the four later cycles of B.7; each election-law row carries its source and no body can write it. `tests/national_game_policy.rs`: the parties and lines are read, and absent them no seat has a line and no primary is held | It re-pins the national game's captured defines digest, as step 0 did. No other pin |
| 11 | The primary count and the standing slate | 1.5 | `babylon-practice-contract` new `government/ballot.rs` (who stands where, the nominees), new `government/primary.rs`; `government/election.rs` (the count reads a standing slate, the body's holder where it stands, beside the slates that reached a household) | `tests/government/primary.rs`: the incumbents stand again without an act; an organization stands once for a seat in a cycle; a primary with one slate is not counted and names its nominee; a household votes in one primary at most, the one whose contest moves it most; the payroll's standing vote goes to the body's holder where it stands, and to nobody where it does not; a general with one slate takes the seat without a count; the tie rule of B.9.3; the line test of B.9.8; a primary's hours are charged in its period; one state gives one count. The tests of step 2 pass unchanged at the opening | None |
| 12 | Filing on a line or without; the petition; the incumbents' filing as an act | 1.5 | `babylon-practice-contract` `organizer/types.rs`, `organizer/organization_period.rs`, `event/adapters.rs`, `public_venue.rs` | `tests/organizer/primary.rs`: a filing in a party's primary is admitted up to the filing period at 2 hours and $100, and refused after; a filing without affiliation is admitted up to the qualifying period with no fee, and refused while the district's reached households are fewer than the signatures; a second candidacy for a seat in a cycle is refused; the incumbents' filing is an act of `EventActor::Organization` in the one schema, its fee named and not moved; a play with no campaign keeps every byte | None. No new cash purpose |
| 13 | The county's period holds the primary | 1 | `babylon-tick` `material_world/county_government.rs` (the primary at its period; the incumbents file at the filing period), `causal_events.rs`; `babylon-practice-contract` `county_review/codec.rs` (`CountyReviewState.government` gains candidacies and nominees, absent when none) | `material_world/county_government_tests.rs`: a fixture holds the primary at 47, its nominees are news at 48, the general at 51 counts the nominees, and the winner is seated at 53; the incumbents file against a seat the organization holds at the next filing period, in the primary of its opening line, and file nothing while it holds none; a campaign ends at the general count and the next cycle's reach starts from members; replay gives the same bytes; with no campaign the county's frame is byte-identical to today's | None. No register version |
| 14 | Readers of lines, candidacies and both counts; the client's part | 0.5, and 1 in the client lane | `babylon-persistence` `national_economy/government.rs`, `observer_reader/government.rs`; `babylon-client` the Campaign reading and the Election notice (another thread) | The known-only view shows the primary's count as far as the organization knows it; the full view holds both counts; a seat's line shows; a value not held is refused by name. Client: Section G.3 | `interface_gate.toml` allowance rows if a hand-built node is added |

Engine: 17.5 days, of which steps 0, 1 and 2 (4 days) are built, in two lanes (F.2). Client lane: 3
days, in parallel after step 6's types exist.

### F.4 Switches, pins and ceremonies

The slice needs **no switch**. Every new rule is unread until the organization declares a campaign
or a row is in force, and a play with neither keeps its bytes. Parties keep that: the incumbents
file only against a seat another organization holds (B.9.7). That is the flag policy's case for an
additive feature. It needs **no Postgres CHECK ceremony**: the fee uses `organization_payment`, an
existing purpose, and the incumbents' fee is not moved. It adds no practice. It moves **one pin**:
the national game's captured defines digest, which step 0 moved by adding `[county_government]` to
`game.toml` (re-pinned in `343672f`) and step 10 moves again. Wayne's opening pins (its
configuration and roster, the shipped graph digest, the first world hash) read
`national/defines.toml` and did not move. Step 5 starts with a test that confirms the one assumption
it rests on.

What sits behind a switch later, and what it costs:

| Rule | Why a switch | Cost |
|---|---|---|
| Every employer obeys the Michigan and federal minimum wage rows | It lifts rows in the baseline economy | The ADR343 re-measure, 52 periods by 3, on the Director's machine |
| The incumbents move bills of their own | It changes the county's rows in a play with no campaign | The same re-measure |
| The owners pay for a canvass | A fourteenth cash purpose | The money-journal CHECK ceremony, as on 15 December |

### F.5 Cut and deferred

The Director ruled on 16 December that nothing is cut to make room for parties and primaries. The
order below is what would go first if a lane runs late, and each cut now needs the Director's word:
step 8; the road without party affiliation of step 12 (the petition; both party roads stay, and the
smaller party's primary reaches the same November count, B.9.6); the county pay floor of step 5 (the
slice keeps bills, roll calls, the veto, the void ordinance and the order when short); the members'
door order of step 3 (the organizer's own canvass stays).

Deferred, with the reason for each:

- Backing another organization's candidate (NORTH_STAR: endorsements come after a working electoral
  system).
- The straight ticket; a caucus's hold on the agenda; the county party's committee; minor parties'
  conventions and write-in candidacies (B.9.9).
- The County Executive's election; Michigan's Legislature and Congress as contests (no roster).
- Districts with their own make-up (no residence data).
- The owners' campaign and its money, in a primary and in November (ceremony).
- The emergency manager (needs the state as an actor). The Director's vision (2026-12-17), for after
  the 8 January slice: the takeover is the federal government's move, a FEMA-style body that says the
  state and local government had their shot and takes the county over. The game may read the law
  creatively here, since it is a game and not a simulator of Michigan's 2012 PA 436. A takeover should
  ripple: it costs the government's standing with households and raises agitation where it lands. Two
  shapes stay open: federal takeover direct, or a ladder where the state's manager comes first and the
  federal body after it. Neither is ruled.
- The unlawful-strike tag's effect, City PD's rows as budget levers (collision with PR #1231).
- The seat's salary and drift in office.
- Paid door hours; the ballot initiative of Charter 7.112 (its threshold was not read). The relief
  roll became a lever on 19 December 2026 (county relief, D.2).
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
| New defines tables move the opening's pins | The slice adds no defines table; its terms are in `game.toml`, which moved only the national game's captured defines digest (step 0, re-pinned; step 10 again) | None: Wayne's opening pins did not move at step 0 |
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

- **Decision question:** Which road do we take for each seat, whom must we reach before its count,
  and what does it cost us?
- **Signals:** for each seat, its holder and line, our road, and the primary's and the general's
  counts as they stand; our reach by row; a petition's signatures against those it needs; the
  hours and the fund; the periods left to the filing period, the qualifying period, the primary
  and the general count.
- **Uncertainty:** none from dice. What is not known is stated as not known: the rows of a workplace
  we have not investigated, and so the holder's standing vote there.
- **Knowledge:** the known-only view holds our own reach and the rows we have investigated or have
  members in. The full view, in god mode, holds the whole count and the rule's text.
- **Actions:** declare a campaign; file for a seat in a party's primary or without party
  affiliation; canvass; send members to doors or to workplaces. Each drafts the act, as "Where to
  organize" does. The road of a new party shows as closed, with its reason (B.9.2).
- **Receipts:** the organizer's receipt; the candidacy record; the petition; the fee's payment
  receipt.
- **Archive subjects:** the organization; the body; the seat; each workplace.
- **`admin_debug_exempt`:** no.

**Reading `Government`.**

- **Decision question:** Who holds the county, what law is in force over us, and what can our seats
  do this period?
- **Signals:** each seat, its holder and its line; each row of law by jurisdiction with its status
  and, for a preempted row, the row that preempts it; the election-law rows with their sources; a
  row the economy does not read yet says so; the roll calls. With a seat: the county's ledger
  (cash, rows asked and paid, debt, rate, skips, which claim it protects).
- **Uncertainty:** none. A roll call's preview is exact.
- **Knowledge:** without a seat, only public records. Michigan and the nation show their bodies as
  held and their roads as closed, each with its reason.
- **Actions:** move a bill, with a seat.
- **Receipts:** the motion; the roll call; the row with its enacting act.
- **Archive subjects:** each jurisdiction; the body; each row of law.
- **`admin_debug_exempt`:** no. The development fixture of step 8 is.

**Notice `Election`.** It opens once when a count is news, a primary's or a general's (periods 48
and 52 in 2028), and pauses play as a detention notice does. Decision question: What did the count
say, and why? It shows each seat's count by row: who voted to keep, who switched, who stayed home,
whom we never reached. After a primary it names each line's nominee. It has no action.

## H. Questions for the Director

The Director ruled the first four on 16 December. The fifth is new with Section B.9, and the
document is designed on its recommended option.

1. **Who votes when no slate has offered them anything?**
   - Recommended: the households the body pays vote to keep it (B.3). Reason: it is a comparison on
     each household's own books, and it gives the holder a standing vote without a curve.
   - Alternative: nobody. Only a household a known programme moves votes. The first slate to file
     then wins on a handful of votes.
   - Alternative: an Observed standing vote, seeded from past returns and from turnout by income.
     The counts are then of real size. It adds a habit rule that compares nothing, and about 1.5
     days of data work.
   - **Ruled by the Director, 16 December 2026: as recommended.** The households the county pays,
     and that no challenger reached, keep the holder. Question 5 reads the ruling once a seat has
     changed hands.
2. **How are 15 seats decided when no household has an address?**
   - Recommended: 15 district seats, each an equal fifteenth of every row; only a door canvass lands
     in one district (B.1, B.2). Reason: it keeps Michigan's law, and it stays right when residence
     data arrives.
   - Alternative: one county-wide count, seats shared in proportion. Simpler, and a small
     organization wins seats sooner. It is not Wayne's law.
   - Alternative: one county-wide count, the winner takes all 15. Simplest. No stage between none
     and all.
   - **Ruled by the Director, 16 December 2026: as recommended.** 15 equal districts.
3. **Does a ballot line carry votes?** This decides whether the road runs through the larger party's
   primary.
   - Recommended for 8 January: no. One count, at the general election, on the organization's own
     line. Reason: a line's loyalty is not a material tie the engine holds, and the slice is small
     enough to build.
   - Alternative, after 8 January: parties are organizations with their own standing voters, the
     August primary is a count, and a slate may contest a party's line from inside. This is the
     next design if the Director wants that fight in the game.
   - Alternative: both from the start. The slice does not fit before 8 January.
   - **Ruled by the Director, 16 December 2026: parties and primaries are in the 8 January build,
     and nothing else is cut to make room.** That is the third option, over the recommendation.
     Section B.9 is the design, and F.2 gives the fit: in two engine lanes, and only if nothing
     slips. The design does not take the form the second option sketched. A party is a line, not an
     organization, and it has no standing voters of its own (B.9.1). The answer to the question
     itself stays no: a line carries no votes (B.9.5). The road runs through the larger party's
     primary because the holder of the county stands there.
4. **In which year does period 1 open?**
   - Recommended: 2025. Reason: the opening's data are 2024's, and the first county count then falls
     at period 51, where the measured organization can contest it.
   - Alternative: 2027. The first count is at period 25, against an organization of about 240
     workers, and the next is at period 77.
   - Alternative: a Designed two-year county term, the law before the 2024 election. A count every
     26 periods. It departs from the law in force, so it must be labelled Designed.
   - **Ruled by the Director, 16 December 2026: as recommended.** 2025, with the real four-year
     terms.
5. **Whose is the payroll's standing vote once a seat has changed hands?** New with Section B.9. It
   reads the ruling on question 1 for a case the slice can now reach: a seat the organization holds
   while the incumbents hold the body, or the reverse.
   - Recommended: the body's holder, where it stands on the household's ballot (B.3, B.9.5).
     Reason: the ruled option's words are "the households the body pays vote to keep it", and what
     a household is paid is set by the appropriation the body's majority passes, not by its
     district's seat. It gives the incumbents' filing material force, so a seat is kept by
     organizing at every cycle (E.9), and an organization that takes the body takes the payroll
     with it (E.10).
   - Alternative: the seat's holder, as step 2 built it. A seat once won keeps the payroll's vote,
     so the incumbents' filing cannot win it back until the owners' money exists, and a seat won on
     any road is safe after its first count. E.9 and E.10 do not happen.
   - Either answer is one function of the count (the standing slate of step 11), so the ruling can
     come after step 11 starts. At the opening the two readings give the same count.
   - **Ruled by the owner, 17 December 2026: as recommended.** The payroll's standing vote goes to
     the body's majority holder wherever it stands on the ballot, in one function of the count
     (`payroll_standing_vote`, `government/election.rs`, step 11).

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
8. The incumbents' one initiative in the slice is to file against a seat another organization holds
   (B.9.7). Otherwise they only vote.
9. Voting spends a real hour of the household group's time.
10. The incumbents file against every seat the organization holds, at every cycle. Under the
    recommended answer to question 5 the payroll votes for them while they hold the body, so a seat
    is kept only by reaching the payroll again (E.9). Under the alternative the payroll votes for
    the organization in its own seat, and the seat is kept. The owners' campaign that would reach
    the payroll is deferred either way.
11. One organization holds the owners' seats on both lines (B.9.1), because the owners' seats vote
    alike on every lever of the slice.
12. The organization may file in either party's primary (B.9.2). The engine gives a line no pull, so
    the smaller party's primary is a cheap road to the November count (B.9.6). In life the larger
    party's straight-ticket voters would weigh against it in a district the larger party holds.
13. A household the organization has reached in its campaign signs its petition (B.9.2). A
    signature costs the canvass that reached the household and nothing more.
14. A household takes the ballot of the primary that moves it most (B.9.3). In the slice only one
    primary of a seat can be contested, so the choice decides no count yet.
15. A campaign ends at its general count, and the next cycle's reach starts again from the members
    (B.9.6).
16. The straight ticket is not counted (B.9.5). The slice understates the line's pull in November,
    and the understatement favours the roads that meet the payroll there.
17. The incumbents' $100 and 2 hours are named and not moved, as ADR347 names the forces' payrolls
    (B.9.7).

## J. Numbers and their classes

| Number | Value | Class | Source or reason |
|---|---|---|---|
| Seats of the Commission | 15 | Observed | Wayne County Charter 3.111 |
| Term | 4 years from the 2024 election | Observed | 2021 PA 121; the Charter's own text still says 2 |
| Votes to pass | 8 | Derived | a majority of 15; the Charter's vote rule was not read |
| Votes to override a veto | 10 | Derived from Observed | two thirds of the commissioners serving, Charter 3.115(5) |
| Filing fee, in a party's primary | $100, not refunded, in place of a nominating petition | Observed | MCL 46.411 |
| Filing deadline | 4 p.m., fifteenth Tuesday before the August primary | Observed | MCL 168.163, by MCL 46.411 |
| Election day | first Tuesday after the first Monday of November | Observed | MCL 168.641(1)(c), captured at step 0 (`calendar.rs`) |
| August primary | the Tuesday after the first Monday of August | Observed | MCL 168.534 |
| Qualifying deadline, without party affiliation | 4 p.m., the 110th day before the general election | Observed | MCL 168.590c |
| Qualifying petition's signatures | 900 to 1,500 for a district of 100,000 to 199,999 people; or 2 per cent of the district's vote for governor, at least 15 | Observed; which governs a commissioner was not settled | MCL 168.544f; MCL 168.590b. Step 10 captures the statute's minimum |
| No fee in place of a qualifying petition | none allowed | Observed | MCL 168.590 |
| Partisan office | commissioners are nominated and elected by partisan elections | Observed | MCL 46.411 |
| One party's ticket in a primary | a ballot voted on two is void | Observed | MCL 168.576 |
| One party's line at one election | a person on one party's primary ballot is not another party's candidate | Observed | MCL 168.695 |
| A primary or a convention | a party below 5 per cent of the vote for Secretary of State nominates by caucus or convention | Observed | MCL 168.532 |
| A new party | statewide only: 1 per cent of the last vote for governor, 100 signers in each of half the congressional districts | Observed | MCL 168.685 |
| Nominated by the most votes | plurality | Observed; the section was not read | MCL 168.581, as Ballotpedia gives it |
| Seats by line at the opening | 14 on the larger party's line; district 9 on the smaller party's | Observed | Wikipedia's table of the Commission |
| A signature | one household of the district reached in the campaign | Designed rule | B.9.2 |
| A tied primary the holder does not stand in | the slate that filed first, then the lower organization number | Designed rule | B.9.3 |
| Opening date | 1 January 2025 | Designed, ruled | question 4, ruled 16 December |
| Election periods | in 2028: filing 44, qualifying 47, primary 47, nominees 48, count 51, result 52, seated 53; the later cycles of B.7 | Derived | the opening date and the law |
| District share | one fifteenth of each row | Derived | Charter 2.111; no residence data |
| Horizon of a comparison | 13 periods | existing | the Director's year (ADR344 Q3), as PF8 uses it |
| Hours for one household reached | 2 | existing Designed | `contact_hours`, `member_contact_cost_hours` |
| A member household's contact hours | 1 a period | existing Designed | `member_contact_hours` (ADR363) |
| `vote_hours` | 1 hour | Designed, Amendment AO | below |
| Michigan minimum wage | $12.48, $13.73, $15.00 | Observed | 2025 PA 1 (Senate Bill 8) |
| Federal minimum wage | $7.25 | Observed | 29 U.S.C. 206(a)(1)(C), captured at step 0 (`law.rs`) |
| Debt rates, bound, opening debt | as ADR362 | as ADR362 | unchanged |

**`vote_hours` under Amendment AO.** Value: 1 hour of a household group's free hours for each
household that votes. (1) Gameplay: a household with a small stake stays home, so a pledge must be
worth more than an hour to move anyone, and a programme's reach shows in the count. (2) Realism: a
vote costs time and not money, and an hour is the smallest cost the time book holds; no source for
the time a vote takes was read this session, so this is the designer's claim. (3) Effort: a
principled figure needs each household's distance to its polling place and its way of voting, which
the roster does not hold.

**Parties and primaries add no Designed number.** A primary's vote costs the same `vote_hours`. The
two Designed rules above are rules, not numbers, and B.9.2 and B.9.3 give the reason for each.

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

**Read on this branch, for the amendment:** `government/body.rs` (a seat is held by an
organization, a body by its majority); `government/election.rs` (one challenger a seat, the holder's
slate as the seat's holder's, an unknown slate worth nothing, a district's fifteenth);
`government/calendar.rs` (the Michigan dates, the general by MCL 168.641(1)(c)); `government/law.rs`
(the federal row); the standing electorate test of `5a1c342`; the re-pin of `343672f`.

**Differences from what was briefed:** the class hypergraph is on in the shipped game (`game.toml`,
`[class_hypergraph] enabled = true`), not off. "Capital strike" as built is an employer's pay cut
(PF4); no rule moves investment or a workplace out of a place.

**Assumed, each with the step that checks it:**

1. A table in `game.toml` moves no pinned digest (step 0). **Checked, and false in part:** it moved
   the national game's captured defines digest, re-pinned in `343672f`. Wayne's opening pins did
   not move.
2. `validate_orders` admits a rate order for a county-funded workplace (step 5).
3. The workplaces that receive the county's three grants are crews of the roster (step 2).
   **Checked at step 2 (`5a1c342`):** every workplace the county's account funds is a workplace of
   the roster's crews.
4. City PD opens a case from any venue record that carries an organizer receipt (step 3).
5. The members' contact hours can be given to doors by a standing order without moving the bytes of
   a play that never sets it (step 3).
6. An organization's class can be read from its member households each period (after the slice; the
   slice uses `has_ownership_income` for the incumbents and needs nothing more).
7. The size of the standing electorate. **Measured at step 2 (`5a1c342`):** on Wayne's opening,
   95,444 of 700,591 households, of which 24,451 are on the county's payroll only, 70,301 on relief
   only and 692 on both; 6,340 to 6,391 a seat. The test gave every group an hour for each
   household, because the opening has no close and so no free hours to read. The test pins no
   figure.
8. Parties and lines in `game.toml` move no pin but the national game's captured defines digest
   (step 10).
9. The count can take a standing slate and the slates that reached a household as its two roles
   without changing the tests of step 2 at the opening (step 11).
10. The incumbents' filing files as an act of `EventActor::Organization` and needs no cash purpose
    (step 12).
11. A campaign's reach can be kept for one cycle and dropped at its general count without moving
    the bytes of a play with no campaign (step 13).

## L. Victoria 3: what we borrow, what we reject

The Director asked what Victoria 3 does with elections, parties, the vote, legitimacy and laws, and
what of it plays well. This section describes its mechanics in this design's own words, from the
public sources listed under Sources. It brings no Paradox code, data, text or number into the
repository. Some wiki pages mark themselves as possibly out of date, so a detail may have changed
in a later patch.

### L.1 How Victoria 3 does it

- **Interest groups** are the base. Each is a part of the population with a stance on each law.
  Its political strength comes from its members' wealth and, under a law that gives the vote, from
  their votes. Its share of all strength is its clout, and its approval of the government moves with
  how the government treats its wishes.
- **Parties** exist only where there are elections. A party is a coalition of interest groups that
  the game forms from each group's leaning. Parties form and dissolve around elections, and a
  party's groups go into government or out of it together.
- **Elections** come at a fixed term after a campaign season. During the season each party's
  momentum moves by chance, by events, and by its leader's popularity. After the vote the player
  forms a government from the parties and groups.
- **Who votes** is a family of laws, from no elections to a vote for all.
- **Legitimacy** measures how well the government's groups match the country's clout. Low
  legitimacy slows the laws a government can pass, or blocks them.
- **A law** is enacted in phases. At each checkpoint it may pass, advance, be debated or stall. The
  groups that support it raise the chance of success, those that oppose it raise the chance of a
  stall, and setbacks can end the attempt. Once an attempt has failed it cannot be tried again at
  once. The phases replaced a single roll in a later patch, because the roll felt random and invited
  players to cancel and retry.
- **Institutions** carry a law into force: a law opens an institution, and the government pays for
  it to grow.
- **Movements** form outside government around a law. An angry movement can rise in revolt.

### L.2 What makes it play

- **Pacing.** An election and a law are each seen coming. A season or a phase is long enough to act
  in and short enough to finish.
- **Visible progress.** Momentum and a law's progress are drawn as they move.
- **A stall with a named cause.** Each checkpoint names who held a law back.
- **Nested explanations.** Every value opens on what made it.
- **What goes wrong**, by the players' account in the threads read: a leader's popularity swamps the
  groups; an election can feel settled before it starts, by one value; politics feels like an
  obstacle between the player and its plan, more than a fight over who gets what.

### L.3 What we borrow

| Victoria 3 | This design | Where |
|---|---|---|
| A fixed cycle with a season before the vote | Michigan's calendar in periods: filing, qualifying, primary, general, seating | B.7 |
| Momentum shown as it moves | The count as it stands, every period, exact | C.1, G.3 |
| A law in phases, each one news | A bill moved at N, voted at N+1, in force at N+2; three counts' news in each cycle | D.3, B.7 |
| A stall with its cause named | A named fact as the cause: the 14 to 1, the veto, the row above, the county's money | A.3, D.4, E |
| Nested explanations | Every count and roll call opens on its rows and on its Archive page | G.3, ADR352 |
| Who votes is a law | Michigan's election rows, shown with their sources | D.2, B.9 |
| A party holds more than one interest | A line two classes can stand on | B.9.1 |
| Momentum starts over at each election | A campaign ends with its cycle | B.9.6 |
| Movements outside government | The organization acts through counts, strikes and doors, with no bonus | C, E |

### L.4 What we reject

| Victoria 3 | Why not | What stands in its place |
|---|---|---|
| Momentum: a party's popularity, moved by chance | An invented score with dice (Amendment AM; the count has no dice, B.4) | The one rule, on each household's own books (B.3) |
| Political strength and clout, weighted by wealth | One household casts one vote; the owners' weight is material | The payroll's standing vote, the county's bonds (ADR362), PF4's pay cuts |
| Parties formed by groups' attraction | Invented weights | A primary's electorate, read from households' own books (B.9.3) |
| A party's groups in government as a bloc | A line binds no seat | The body is held by its counted seats (A.3, B.9.6) |
| Legitimacy | No such value exists in the engine | A government's force is what it enforces and pays for (D.5) |
| A law's chances to pass, advance or stall, and its setbacks | Dice | The roll call, exact and previewed (C.1) |
| Events that offer menus of modifiers | Every actor's choice is an act | One act schema for every actor (ADR340) |
| A wait after a failed law | An invented delay | Moving the bill again costs 2 hours, as any act does (C.1) |
| Leaders and their popularity | No person nodes | The organization that holds the seat (A.2) |
| Interest groups' approval | A score | Each household's own books |
| A government formed apart from the count | The player picks partners | The body is held by the seats counted (A.3) |

The one complaint this design is built against is the players' own: an election that feels settled
before it starts, by one value. Here a count is settled by who has been reached and what the county
pays, and the player can read every row of it.

## Sources

Read on 16 December 2026 unless marked.

- Wayne County Commission: 15 members, districts, four-year terms from 2024, 14 to 1 by party;
  district 9 (Plymouth Township, Northville, Livonia) held on the smaller party's line; districts 1
  to 7 include Detroit. <https://en.wikipedia.org/wiki/Wayne_County_Commission>
- Wayne County Charter, through 6 August 2024: sections 2.111, 3.111, 3.112, 3.115, 4.112. Article
  V (budget, deficits, debt limit) and section 7.112 (initiative and referendum) were not in the
  text retrieved.
  <https://www.waynecountymi.gov/files/assets/mainsite/v/2/commission/documents/county-history/charter-through-aug-6-2024-issued-9-27-24_1.pdf>
- MCL 46.411, county commissioner candidates: nominated and elected by partisan elections; a
  nominating petition or a nonrefundable fee of $100 to appear on the primary ballot; the deadline
  of a candidate for state representative.
  <https://legislature.mi.gov/documents/mcl/pdf/MCL-46-411.pdf>
- MCL 168.163: 4 p.m. of the fifteenth Tuesday before the August primary.
  <https://legislature.mi.gov/documents/mcl/pdf/MCL-168-163.pdf>
- MCL 168.534: the August primary, the Tuesday after the first Monday in August.
  <https://ombudsman.legislature.mi.gov/documents/mcl/pdf/MCL-168-534.pdf>
- MCL 168.576: one party's ticket in a primary; a ballot voted on two is void.
  <https://ombudsman.legislature.mi.gov/documents/mcl/pdf/MCL-168-576.pdf>
- MCL 168.532: a party below 5 per cent of the vote for Secretary of State nominates by caucus or
  convention. <https://ombudsman.legislature.mi.gov/documents/mcl/pdf/MCL-168-532.pdf>
- MCL 168.590, 168.590b and 168.590c: a candidate without party affiliation files a qualifying
  petition, with no fee in its place, by 4 p.m. on the 110th day before the general election; its
  signatures. <https://ombudsman.legislature.mi.gov/documents/mcl/pdf/MCL-168-590.pdf>,
  <https://ombudsman.legislature.mi.gov/documents/mcl/pdf/MCL-168-590B.pdf> and
  <https://legislature.mi.gov/documents/mcl/pdf/mcl-168-590c.pdf>
- MCL 168.544f: the table of signatures by the district's population.
  <https://ombudsman.legislature.mi.gov/documents/mcl/pdf/MCL-168-544F.pdf>
- MCL 168.685: a new party, by a statewide petition.
  <https://zeus-milenia.legislature.mi.gov/documents/mcl/pdf/MCL-168-685.pdf>
- MCL 168.695: a person on one party's primary ballot is not another party's candidate at that
  election. <https://ombudsman.legislature.mi.gov/documents/mcl/pdf/MCL-168-695.pdf>
- Ballotpedia: Michigan's open primary and MCL 168.581 (plurality); party ballot access; 2018
  Proposal 3 and the straight-party option (Mich. Const. art. II, section 4).
  <https://ballotpedia.org/Primary_elections_in_Michigan>,
  <https://ballotpedia.org/Ballot_access_requirements_for_political_parties_in_Michigan> and
  <https://ballotpedia.org/Michigan_Voting_Rights_Policies_Initiative_(2018)>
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

Victoria 3, read for Section L only. Its mechanics are described there in this design's own words,
and none of its code, data, text or numbers is in the repository.

- Developer diaries: 6, interest groups; 7, laws; 45, elections; 46, political parties; 80, law
  enactment in update 1.3.
  <https://admin-forum.paradoxplaza.com/forum/developer-diary/victoria-3-dev-diary-6-interest-groups.1481423>,
  <https://forum.paradoxplaza.com/forum/developer-diary/victoria-3-dev-diary-7-laws.1483581/>,
  <https://www.paradoxinteractive.com/games/victoria-3/news/dev-diary-45-elections>,
  <https://www.paradoxinteractive.com/games/victoria-3/news/dev-diary-46-political-parties> and
  <https://admin-forum.paradoxplaza.com/forum/developer-diary/victoria-3-dev-diary-80-law-enactment-and-revolution-clock-in-1-3.1577105/>
- The community wiki, some of whose pages mark themselves as possibly out of date:
  <https://vic3.paradoxwikis.com/Elections>, <https://vic3.paradoxwikis.com/Political_party>,
  <https://vic3.paradoxwikis.com/Laws>, <https://vic3.paradoxwikis.com/Government>,
  <https://vic3.paradoxwikis.com/Law_enactment_events>,
  <https://vic3.paradoxwikis.com/Power_structure_laws>, <https://vic3.paradoxwikis.com/Institutions>,
  <https://vic3.paradoxwikis.com/Political_movement>, <https://vic3.paradoxwikis.com/Interest_group>
  and <https://vic3.paradoxwikis.com/Amendments>
- Players' and a critic's accounts of how its politics plays:
  <https://steamcommunity.com/app/529340/discussions/0/3721692478291960284>,
  <https://forum.paradoxplaza.com/forum/threads/far-too-many-words-on-victoria-3s-gameplay-loop.1577362/>
  and <https://scanlines.substack.com/p/the-grand-strategy-game-that-rationalises>
