# State and federal tiers as escalating forces: design

**Date:** 12 December 2026. **Status:** Proposed. Draft decision record:
[ADR347](../../../ai/decisions/ADR347_state_and_federal_forces_escalate.yaml). Drafted against
`origin/dev` at `4273dde`. Section G holds four questions for the Director. Everything else is
decided here, with reasons.

**The ruling.** On 12 December 2026 at 14:58Z the Director chose "Tiers as escalating forces" for
the 8 January 2027 Wayne campaign:

1. Tier pages in god mode, from county to state to nation, derived from county Census codes. Each
   page sums its counties exactly: households, employment, public payroll by QCEW owner (federal,
   state, local) and public cash. Nothing new is stored. Totals that can be derived are recomputed.
2. A state force (Michigan State Police) and a federal force. Each is set up the way City PD is,
   with sourced positions, a payroll and a file of its own.
3. Escalation through State tree node 5 and node 6. At node 5 (fusion center) the state force
   pools City PD's file and adds its own paid time. At node 6 (federal charges) detentions are
   longer, and the federal force leans toward watching over detaining. Node 4 (informant) stays
   out of the catalog.

Real state budgets, with taxes split into state accounts, come after 8 January. This design moves
no money in the economy.

**In one paragraph.** Once the State holds the fusion center, the Michigan State Police weighs the
organization's best-documented member at each close and City PD weighs the next one. Two members
are now at risk in each period instead of one. Once the State holds federal charges, a federal
force takes the best-documented member first. It watches that member while anyone in the
organization still shows up in captured public records, and its watch keeps the other forces off
that member. When the whole organization has been quiet for three periods, the federal force
detains that member for 1 to 12 periods, and no bail can shorten it. In the same close the other
two forces take the next two members. God mode shows a page for each tier, from Wayne to Michigan
to the nation. Each page shows the force at that tier, the nodes it pays for, and which count must
still grow before the State takes its next step. The design adds no new Designed number. Each new
number is Observed, Derived or Calibrated, and each has a source.

## A. Tier pages

### A.1 What a page shows

| Line | Place | State | Nation |
|---|---|---|---|
| Households and persons | cohorts whose principal is located in the place | sum of its places | sum of the states |
| Employed persons: private, local, state, federal, unattributed | the place's sites, by QCEW owner | sum of its places | sum of the states |
| Public payroll a period: local, state, federal | over the place's sites of that owner: employed × hours per person × hourly wage | sum of its places | sum of the states |
| Public cash | the public accounts located in the place | sum of its places; no state account exists before real state budgets, and the page says so | sum of the states, then the national fund on its own line |
| Force | City PD (Wayne only) | the state force (Michigan only) | the federal force |

A place is a protected county (Wayne 26163, Cook 17031) or a catchment. A catchment is located at
its hub county. A place's state is the first two digits of its county code
(`CountyGeoid::state_fips()`, the parent rule of `laws.rs`). Catchments never cross a state line,
so each state's sum over its places is exact. The national fund is located at 11001, but by its
identity it belongs to the nation, so the page for the District of Columbia leaves it out. A
location abroad or in a dependency is outside the tree (`Jurisdiction::Outside`). It has no page,
and the nation's sums leave it out.

Some sites have a source that names no QCEW owner: household enterprises, resident-employer
fallbacks, the Designed counterparts and Michigan control sites. The opening claims no owner for
them. Their employed persons go on a fifth line, "unattributed", so that the five lines sum to
the employed persons. On the national game's opening that line holds 299,564 persons in the
nation, all of Michigan's 58,405 of them in Wayne. Those persons are on no payroll line. Some
resident-employer fallbacks are public employers, but the opening keeps their owner only in a
Designed key, and the index does not read an identifier.

The data is already in memory:

- households come from `RecurringEconomy.households`, located through
  `MaterialCircuitState.final_demand_principals`;
- employed persons come from the staffing stocks. A committed frame's register does not hold the
  graph's stocks, so the page reads each member's scheduled hours for the period
  (`MonetaryCircuit.member_labor`) and divides them by its pool's hours per person. The tick
  checks at every close that those hours equal the graph's employed stock times the hours per
  person, so the quotient is the stock. A remainder refuses the page;
- wages come from the settlement's `EmploymentTerms`, and a member's scheduled payroll is its
  scheduled hours × its hourly wage, which is employed × hours per person × wage;
- cash comes from the monetary book;
- hours per person is each staffing pool's own (`work_hours_per_person`, 160, in the national
  game).

### A.2 The owner index

At runtime a site's name is a digest and does not show the owner. The opening shows it:
`EconomicOpening.sites[].source` is `EconomicSiteSource::Qcew(key)` or
`Designed { source_ownership }`. `TierIndex::from_opening` maps each site to its location and its
owner, and each staffing pool to its hours per person. It is built at most once for each
admission, at the first page read (`EconomicContentAdmission::tier_index`, beside the lazily built
opening register), so the tick pays nothing for it. Admission already rebuilds the catalog from the
captured sources each time a game opens or reopens. The index is never stored.

### A.3 Exact sums

Counts are `u64` and money is `i128` micros. All arithmetic is checked, and an overflow refuses the
page (`TierError::Overflow`). Maps are `BTreeMap`.

Payroll is the scheduled payroll: the full period at the terms in force. The period's wage receipts
would show what was paid, but a reopened game does not hold past receipts in memory. A page built
from receipts would then differ between a played game and a reopened one. The scheduled figure is
the same in both, and the page labels it "scheduled".

### A.4 Where it lives

A pure function, `tier_page`, lives in `babylon-persistence/src/national_economy/tiers.rs`, beside
`laws.rs`. `TierLedger` places one frame's rows once, and gives any page and the list of pages
(`jurisdictions`). A new observer reader, `observer_reader/tiers.rs`, serves it in god mode at a
committed frame. It reads the frame's closed register already in memory, as
`household_period_for_frame` does (`ObserverMaterialCursor::tier_page_for_frame`, and
`ObserverEconomyReader::tier_page` for a cold read), and needs no query of its own. Pages are named
by the existing `Jurisdiction` type. A place or a state in which nothing stands has no page
(`TierError::UnknownJurisdiction`). No SQL changes. The screen belongs to the UI thread
(`docs/agents/client-interface.md`).

Steps 1 and 3 fill the force line (`tiers::tier_force`). A page shows City PD at Wayne, the
state force at Michigan and the federal force at the nation, each with the nodes it pays for, the
next node and its payer, the threat now and at the last adoption, and the counts that must still
grow (A.5). Any other place or state shows `TierForce::NoForce`. A campaign without City PD shows
`TierForce::NotCarried`. The reader takes the forces from the admission and the tree and threat
from City PD's register at the frame.

### A.5 What it changes in play

The force line answers a decision question: which force can act on the organization from this
tier, what it holds, and what would make it take its next step. The line shows:

- the next node and the force that would pay for it;
- the threat now and at the last adoption;
- which count must still grow.

The economic lines do not change play by themselves. They show the scale behind each force. They
answer the question "can we outlast the State's money?", and the answer at every tier is no (B.3).
They are kept because the Director ruled them, and they cost one pure function.

## B. Forces

### B.1 One schema

| Field | City PD | State force | Federal force |
|---|---|---|---|
| Display name | City PD | Michigan State Police | Federal force, modelled on the FBI's Detroit field office |
| Stable actor key | `wayne-city-pd` (as now) | `michigan-state-police` | `federal-force-michigan` |
| Jurisdiction | `Place(26163)` | `State(26)` | `Nation`, acting in Michigan |
| Positions | 3,529, Observed (as now) | 3,856, Observed | about 1,100, Derived |
| Payroll site owner | local (3) | state (2) | federal (1) |
| Paid hours a period | positions × 160 | positions × 160 | positions × 160 |
| Detention price | 8 force hours | 8 force hours | 8 force hours |
| Detention length | 1 to 3 periods | 1 to 3 periods | 1 to 12 periods |
| Support | bail to the county | bail to the county | none |
| Length draw domain | `city-pd/detention-length` | `state-force/detention-length` | `federal-force/detention-length` |
| Visits | one a period (as now) | none | none |

**Positions.**

- **State force:** 3,856. That is 3,849.0 classified and 7.0 unclassified FTE in the Michigan State
  Police appropriation for FY2024–25 (House Fiscal Agency line-item summary).
- **Federal force:** the FBI does not publish a field office's headcount. Its FY2025 request lists
  37,083 positions: 13,623 special agents, 3,337 intelligence analysts and 20,123 professional
  staff. The force takes floor(37,083 × Michigan persons ÷ national persons). The game computes
  this at founding from its own opening: about 3 % of the nation, or about 1,100 positions. The
  count includes headquarters staff, so it overstates a field office. B.3 shows that this changes
  no outcome.

**Payroll site and wage.** Each force uses City PD's rule, applied to its own owner:

- The payroll site is the public-administration (`PublicProvisioning`) site of the force's owner,
  located in the force's jurisdiction (in Michigan for the federal force), with the most employee
  persons.
- A tie refuses. A site with fewer employees than the force has positions also refuses.
- Under a single scenario wage, the wage is that wage. Under observed wages, it is the site's own
  wage.
- Payroll = positions × 160 × wage, exact in micros. Like City PD's payroll, it is named, not
  moved.

Step 1 checked both scenarios, and neither refuses. On the national game's opening the state
force is paid $40.263983 an hour and the federal force, 1,115 positions, $58.22742 an hour. On the
ten-trade scenario both are paid its one wage. Unlike City PD's rule, no provider grant is checked
against the payroll, because no grant pays these forces before state budgets exist.

**Shape in code.** A `ForcePayroll` value in `babylon-practice-contract` holds what all three forces
share: the kind, actor id, jurisdiction, positions, paid hours, wage, payroll, payroll site and
detention terms. The owner, the longest detention and the draw domain follow from the kind
(`ForceKind::owner`, `longest_detention_periods`, `length_domain`), so they are methods, not
fields that could disagree with it. City PD keeps `CityPdConfig`. Its visit, investigator and
agency fields apply to no other force, and its validation refuses zero ids. It gives its shared
part through `CityPdConfig::payroll(terms)`, and its stored bytes do not change. City PD's
detention terms are kept in its detention record, not its config, so `payroll` takes them as an
argument. The new forces' actor ids derive from their stable actor keys, which name no graph node.

**Defines.** `[city_pd]` stays as it is. Two new tables share one raw shape, `RawForce`:

- `[state_police]`: evidence_class `Observed`, positions, positions_source, detention_hours,
  detention_support_periods;
- `[federal_force]`: evidence_class `Derived`, national_positions, national_positions_source,
  detention_hours, and no support row.

Each table carries its evidence class, as `[city_pd]` does, and admission refuses another class.
State support is priced at the county review's going wage, as City PD's is.

Both tables take the path #1196 took for the detention terms: both national scenarios'
`defines.toml`, `tools/national_opening_v13_defines.toml.in`, and the regenerated
`defines.metadata.json`. The longest detentions, 3 and 12, are code constants beside
`DETENTION_LONGEST_PERIODS`, where the length is now.

### B.2 What paid time buys

A force's acts, and the nodes it pays for, are charged to its paid time for the period. The charge
is in hours, and in money at the force's wage:

- a node's cost when the force adopts it, then the node's upkeep each period;
- a detention's price, 8 force hours.

Paid time does not buy visits. Only City PD visits, because a visit moves real money: City PD's
agency account and its appropriation from the county. The new forces have no accounts until real
state budgets come.

### B.3 Whole force, not apportioned

Decided: each force spends from its whole paid time, as the Director ruled for City PD on 10
December 2026. No apportioning would change an outcome:

- The State's largest need in a period is an adoption: the cost plus 13 periods of upkeep,
  40 + 13 × 8 = 144 hours. A detention costs 8 hours.
- The smallest budget here is the federal force's: 178,400 hours on the national game (1,115
  positions × 160).
- Michigan State Police intelligence operations alone, 233 FTE or 37,280 hours, would cover an
  adoption more than 250 times. City PD's paid time covers it almost 4,000 times.

Apportioning would add a Designed key and change nothing in play. So the budgets never bind at
sourced scale. They are kept because Article III asks a cost of every act, and because a smaller
force would feel them.

## C. Nodes 5 and 6

### C.1 Catalog rows

| | `fusion-center` (5) | `federal-charges` (6) |
|---|---|---|
| Parent, requires | `watch-the-workplace` | `fusion-center` |
| Excludes | none | none |
| Cost | 40 hours, $960 | 40 hours, $960 |
| Upkeep a period | 8 hours, $192 | 8 hours, $192 |
| Payer | state force | federal force |
| Grant | `SetsTag(state-fusion-center)` | `SetsTag(state-federal-charges)` |
| What the tag opens | the state force's detention act, on the pooled file | the federal force's detention act |

The costs are node 3's (Designed, money at the catalog's $24 an hour), so the tree adds no number.
A node carries no number (`NodeGrant`). The terms of each act sit with its force.
`STATE_TREE_AWAITING_RULING` keeps only `informant`.

### C.2 Payers and upkeep

The State tree stays one catalog.

- `state_tree_payer(node)` names the force that pays for each node: City PD for nodes 1 to 3, the
  state force for node 5, the federal force for node 6.
- `settle_upkeep` gets a form that settles by payer. It walks the held nodes in depth order and
  charges each node to its payer's remaining paid time.
- A node whose payer cannot keep it lapses, together with every node that requires it. If node 5
  lapses, node 6 lapses too, whoever pays for node 6.
- The one-payer form is the same function with one payer, so the doctrine tree does not change.
- The adoption check reads the remaining time of the next node's payer. The adoption event names
  that payer as its actor, and the decision body names it too (C.8).
- A node whose force the campaign does not carry can be neither kept nor adopted. Its payer has
  no paid time, so the State holds for want of it (`CannotPay`).
- As built: `settle_upkeep_by_payer` is generic over the payer, `state_tree_next_in_line` is
  public, and `decide_state_adoption` keeps its signature: the tick turn passes it the next
  payer's remaining time. The decision digest appends one byte for a payer above City PD (2 for
  the state force, 3 for the federal force) and none for City PD, so City PD's digests do not
  change. `StateTreeDecisionBody.payer` is absent for City PD.

### C.3 Threat per tier

All three tiers share one threat, read from one pooled file. The threat is the three counts City
PD has now: open cases, known members, and strikes in the last 13 periods. Neither new force visits
(B.2), so pooling adds no source in the Wayne campaign. A separate count per tier would print the
same three numbers three times.

- The State adopts node 5 when two things are true. First, the threat has grown since node 3's
  adoption (product order, no weights). Second, the state force can pay node 5's cost plus 13
  periods of its upkeep.
- Node 6 works the same way after node 5, from the federal force's paid time.
- The State adopts at most one node per close, as it does now.

### C.4 The tick rule at the close of period t

1. City PD decides its visit, as now.
2. Upkeep is settled by payer (C.2).
3. The threat is read, and the State adopts at most one node (C.3).
4. The forces decide detentions. The forces whose tag is held act in this order: the federal force
   (`state-federal-charges`), the state force (`state-fusion-center`), City PD
   (`state-detain-known-organizer`). R is the ranking City PD uses now, read from the pooled file:
   documented members who are not the organizer and are not held at t + 1. R is ordered by ties
   (contacts + commitments + public activities, unweighted), then by member id. Each force f, in
   order:
   1. f takes as its candidate c the first member of R whom no earlier force took at this close.
      If no such member is left, f does nothing.
   2. f checks the yield. For City PD and the state force, c yields if at least one captured record
      named c in the last W = 3 periods. For the federal force, the organization yields if that is
      true of any member of R.
   3. If there is a yield, f watches c and takes c.
   4. If there is no yield, and f's remaining paid time covers 8 force hours at f's wage, f decides
      to detain c from t + 1, and takes c.
   5. Otherwise f holds for want of paid time and takes no one.
5. At t + 1 each pending detention resolves as City PD's does now. The length is drawn (C.6). The
   member gives the organization no hours while held. The member's contacts go cold for N = 3
   periods. The organization's next meeting gets an agenda item (C.7).

Each detention is an act with an actor (the force), a target (c) and a cost (8 force hours). Its
effect begins in the next period, as Article III asks. Each comparison sets a count the circuit
holds against zero, or paid time against a price. That is the form the Director approved for City
PD's watch rule. The only numbers the rule reads are W and the detention price, both already
approved under Amendment AO. Before node 5, City PD's candidate is the first member of R, as now.

As built (step 4): `decide_force_detentions` in `detention.rs` takes the forces that weigh and
walks them in `DETENTION_WEIGHING_ORDER`. Each force's ranking is R less the members a force
before it took, so the candidate is always the first of the force's own ranking, and god mode sees
whom each force could have picked. A force weighs only when the tree holds its tag, the campaign
carries it, and its detention terms are authored. It pays from what the tree's turn left of its
own paid time (`StateTreeTurn::remaining_of`). With City PD alone the decision is
`decide_detention`'s, so City PD-only campaigns keep their bytes. Each open question is one place
in code:

- Q1: `ForceKind::watches_the_organization`, read by `force_yields`;
- Q2: `FEDERAL_DETENTION_LONGEST_PERIODS`;
- Q3: `ForceKind::allows_support`;
- Q4: `DETENTION_WEIGHING_ORDER`, and the taking in `decide_force_detentions`.

The federal force's yield reads its own ranking. That ranking is R because the federal force
weighs first.

### C.5 How the federal force leans toward watching

The federal force watches its candidate while any member of the organization still yields. City PD
watches only while its own candidate yields. So the federal force watches in every case where City
PD would, and in more cases.

This is the "aircraft carrier" contradiction, one level up. City PD keeps a member free while that
member feeds its file. The federal force keeps the organization's best-documented member free while
the organization feeds the file, and moves when the organization goes quiet. The federal force
takes its candidate first, so its watch also keeps the state force and City PD off that member. The
lean needs no new number. It uses the same W.

Two other forms were considered and not chosen:

- **A longer federal window, W_fed.** This would be a new Designed number, and it would give a
  slower copy of City PD's rule. It is the alternative in Q1.
- **A federal hook on interstate aid,** that is, the organization's aid to its Cook County
  partner. It is realistic, because federal charges need a federal nexus. But the State would have
  to read the organizer's aid receipts, a source the State does not have now, and ADR344 gives
  the State no access to hidden edges. This form would need its own ruling.

### C.6 Longer detentions

A federal detention lasts 1 to 12 periods, and each length has an equal chance. The bound is
Calibrated:

- In the 12 months to 30 September 2025, the Eastern District of Michigan held 1,209 defendants in
  pretrial detention. The median time held was 176 days and the mean was 313 days (US Courts,
  table H-9A).
- 176 days is 6.3 periods of 28 days. A uniform draw from 1 to 12 has a median of 6.5 periods,
  that is, 182 days.
- A uniform draw cannot also match the mean. Its mean is also 182 days, against 313, because real
  detentions have a long tail.
- H-9A counts the time held until a case closes. The game frees every detainee, although many
  federal defendants are convicted.

The state force's detentions last 1 to 3 periods, like City PD's (ADR344 R2). State charges against
a Wayne member go to the same courts as City PD's.

**Exact odds.** A length is `drawn mod N + 1`, from a 64-bit stream. Values at or above
2^64 − (2^64 mod N) are refused and drawn again, so each length gets the same share of the values
accepted.

- For N = 3, 2^64 mod 3 = 1, so only `u64::MAX` is refused. That is City PD's draw today,
  unchanged.
- For N = 12, 2^64 mod 12 = 4, so the four highest values are refused.

Each force has its own domain, so no two forces share a stream.

As built: `exact_length(N, drawn)` applies the rule, and `draw_force_detention_length` draws with
it under the force's domain. `draw_detention_length` is City PD's form of it. On fixed seeds it
draws the same values as the rule it replaces. A held row's length is checked against its force's
N, and a held row with a refused draw is refused.

### C.7 Support and bail

City PD and the state force keep support as it is now. The organization pays bail to the county's
public account (#1220): the member's lost hours for one period at the local wage. Support releases
the member one period early.

The federal force allows no support. Federal law orders detention only when "no condition or
combination of conditions will reasonably assure the appearance of the person" (18 U.S.C.
§ 3142(e)(1)). It also says that "the judicial officer may not impose a financial condition that
results in the pretrial detention of the person" (§ 3142(c)(2)). So the federal agenda item reports
the detention and offers only absorb. No payment goes to the national fund, and the design adds no
money path.

As built in step 4, before the meeting's side (step 5): `DetentionAgendaItem::answer` refuses
support for a federal detention (`DetentionError::SupportRefused`). The meeting absorbs a
federal detention that the order names, with the new basis `NoSupport`, and prices its agenda item
at zero. A meeting receipt that pays support for a federal detention is refused. A state detention
is priced from City PD's record terms. Those are the state force's terms too while both are the
county's going wage for one period. Step 5 prices each from its own force and offers the federal
notice. The earned view still names node 2 for any detention until step 5.

As built in step 5: `OrganizationDetentions` carries City PD's price and, in
`state_support_hourly_micros`, the state force's own. The tick reads the second from the forces
the session carries (`organization_meeting::period_detentions`). A state detention in a campaign
that carries no state terms refuses the period, so no force's detention is priced from another's
terms. The meeting's paid support for City PD's and the state force's detentions is one order to
the county's public account (`organization_meeting::bail_payments`). A federal detention claims
nothing in the meeting's claim order, which is the declared doctrine node first and then each
support in member order. A book or a receipt that prices support for a federal detention is
refused. Each notice in the organizer's view (`OrganizerDetentionNotice`) names its force. The
federal notice is its `no_support` field, `federal_detention`. Both fields are absent for City
PD, so a City PD notice keeps its bytes.

### C.8 Events

Each force's decision is an event with its causes, as City PD's decisions are now. It has an act
and an outcome at the resolve period. Its decision body holds the ranking and each member's yield,
for god mode.

- The state and federal forces share one new decision kind, `force_decision`. Its body is City
  PD's detention body plus the force.
- The event store's check admits any lowercase word, so the SQL does not change.
- The client's event page must match the new kind. That is the UI thread's work. If it is missing,
  only CI catches it, because `babylon-client` does not build in the cloud.
- The events for adopting nodes 5 and 6 name the paying force as their actor.
- The earned view (`organizer_runtime/state_nodes.rs`) names node 5 or node 6 once its force has
  acted on the organization.

As built: a force's decision reuses City PD's detention receipt (`CityPdDecisionReceipt` with
`CityPdDecision::Detain`). Its actor is the force. Its campaign, authority and config digest are
those of City PD's register, which holds the pooled file. The ranking digest appends the force's
byte, as the State tree's digest does (C.2), so no two forces share a decision digest. The body,
`ForceDecisionBody`, is the force, then City PD's body fields in their order, and it is stored
under the kind `force_decision`. The act files under the node that opened it (node 5 or node 6).
The outcome writes `state-force/detained/…` or `federal-force/detained/…`. A period files City
PD's detention first, then the state force's, then the federal force's. Each held row keeps the
identity of its own outcome. The client's decision panel shows a `force_decision` body as it shows
City PD's. Its event page names the kind.

As built in step 5: the organization's own record names a node for each force that detained a
member, dated from that force's first detention (`state_nodes_used` in the practice contract). A
cold tie does not name a force. It is read with the detention of the same member and start, and a
tie that stands alone is City PD's. `state_nodes.rs` then adds the root and watch-the-workplace
and puts the nodes in the tree's order.

## D. What the player feels over 52 turns

The adoption turns are not measured yet. The play-through of 12 December (branch
`claude/wayne-playthrough`, with the fixes now in #1229) found three things: City PD acted once, no
strike entered the threat, and the organization never grew past one member. The Wayne finish thread
is working on these. The threat, and so every adoption, depends on membership growth and strikes.
Step 6 measures the timing, so the table follows nodes, not turns.

| Phase | What the State does | What the player feels and decides |
|---|---|---|
| Opening | City PD visits one case a period and files the records that name members | sees the visits, and learns who shows up in public |
| Nodes 2 and 3 | City PD weighs one member per close; strikes at linked workplaces open cases | the plays of the watch design: decoy, shield, cut loose |
| Node 5 | the state force weighs the best-documented member, and City PD weighs the next | two members are at risk at each close; two detentions can come in one period; the decoy play must cover the top two; a meeting can face two bail choices |
| Node 6 | the federal force takes the best-documented member, and watches while anyone in the organization yields | the leader is safe from every force while the organization keeps public work going; three quiet periods bring a takedown, in which the leader is held 1 to 12 periods with no bail and the next two members are taken in the same close; staying visible documents more members, and going quiet invites the takedown |
| Any time | | the tier pages show each force, what it holds, who pays, and which count must grow next |

An illustration, not a measurement: if the threat grows about once every five turns, node 2 comes
near turn 5, node 3 near turn 10, node 5 near turn 15 and node 6 near turn 20. Three forces would
then act for about 30 turns.

The felt check is part of step 6. For each of the three runs, step 6 reports the turn of each
adoption, the detentions by each force, the periods held, and any takedowns. If no run adopts
node 5, the feature does not reach the player by 8 January. Then the thread tells the Director
before it merges.

**Cut, because it would not change play:**

- apportioned paid time (B.3);
- a threat per tier, which would repeat the same three counts (C.3);
- stored force settings and stored tier figures, which can be recomputed (E).

**Left out for other reasons:**

- visits or other sources for the new forces, because they would move real money before state
  budgets exist (B.2);
- a state government's cash line, because no state account exists; the state page sums its places'
  public cash and says so;
- federal bail, because federal law gives none (C.7, Q3);
- an interstate hook for federal charges, because it needs a new source and its own ruling (C.5);
- the informant, node 4, as ruled.

**Kept, though they do not change play by themselves:** the tier pages' economic lines, and the
forces' payrolls. The Director ruled both. A.5 and B.3 give the reasons.

## E. Storage and hashing

### E.1 What persists

| What | Where | Bytes while unused |
|---|---|---|
| Nodes 5 and 6 in the State's holding | `StateTreeRecord`, format unchanged | unchanged |
| The state and federal forces' last watch and pending detention | `CityPdDetentionRecord.forces`, a new list of `ForceDetentionChoice`, absent when empty | unchanged |
| Which force holds a detention | `Detention.force`, absent for City PD | unchanged |
| Why a meeting absorbed a federal detention | `OrganizerDetentionAnswerBasis::NoSupport`, a new value | unchanged |
| Which force paid in a State tree decision | `StateTreeDecisionBody.payer` and the decision digest, absent for City PD | unchanged |

Detentions held by all three forces share `CityPdDetentionRecord.held`. A member is still held at
most once, because R leaves out held members.

### E.2 What is recomputed

The forces' settings come from the captured defines and the opening at admission. They reach the
tick the way the admitted venue sources already do (`PreparedMaterialWorld`). As built,
`MaterialRuntimeFoundation::from_parts`, the one path of a new and a reopened foundation,
recomputes them (`CapturedEconomicCatalog::state_forces`). `into_session` hands them to
`MaterialReplaySession::with_forces`, which keeps them across a checkpoint restore and passes them
through `MaterialBaseInputs` to `PreparedMaterialWorld` and to `material_period_events`. These are recomputed
too: detention terms, budgets, rankings, yields, the threat, the owner index and every tier page.
Captured content is part of the save, so a reopened game rebuilds the same values.

### E.3 No new tag, no SQL change

City PD's register frame keeps its tags, 0 to 3. The detention record is canonical JSON, and its
new fields are absent when empty. `DetentionDecisionBody.odds` set that precedent.

A new tag would need three readers to agree: `city_pd::decode`, the register's organizer-evidence
decoder, and `state_storage/schema.rs`. #1214 fixed a reopen fault caused by exactly that kind of
disagreement.

Nothing changes in `current_schema.sql`. So there is no schema ceremony, and no live Postgres is
needed.

### E.4 Pins

1. The new defines tables change the captured content, so the national opening pins move.
   Regenerate the metadata with `tools/make_national_opening_numbers.py`, then set each pin to the
   value its test reports. #1196 changed the defines in the same way, without a ceremony.
2. Every byte of a campaign stays the same until the first close at which node 3 is held. From that
   close, the State's hold decision names node 5 and the state force's paid time, so the 52-turn
   pins move. Under the Director's hash rule, this feature is judged on outcomes and its pins are
   re-pinned. "No change before node 3" is a free regression check on nodes 1 to 3.
3. The contract YAML documents for City PD's register and the State tree are updated, as ADR291
   asks for City PD.

## F. Build plan

The work is 7.5 thread-days. The critical path is steps 1, 3, 4, 5 and 6, about 6 days. Step 2
runs alongside. Steps 3 to 5 are in lane B's files, so lane B's thread should build them.

| # | Step | Days | Files | Tests |
|---|---|---|---|---|
| 1 | Forces from defines, recomputed at admission and carried to the tick | 1 | both `defines.toml`, the defines template, `policy/admission.rs` (`RawForce`), `national_economy/city_pd.rs` and a new `national_economy/forces.rs`, `state_opponent.rs` (`ForcePayroll`, `CityPdConfig::payroll`), `material_runtime/open.rs`, tick `register.rs` | positions and the federal derivation; the payroll site rule; exact payroll; refusals (tie, too few employees, zero, overflow); a reopen rebuilds the same settings; City PD's bytes do not change; re-pin |
| 2 | Tier pages | 1.5 | new `national_economy/tiers.rs`, new `observer_reader/tiers.rs`, `observer_reader.rs` | each parent line equals the sum of its children; the nation's cash equals its states plus the fund; owners sum to employment; a catchment's state is its hub's; overflow refuses; a reopen reads the same page |
| 3 | Nodes 5 and 6, settled by payer | 1 | `state_tree.rs`, `tree/upkeep.rs`, `state_tree_record.rs`, tick `state_tree_turn.rs` | adoption only when the threat grew and the payer can pay; node 4 refused; lapses cascade across payers; one-payer settlement equals today's (doctrine) |
| 4 | Detention by three forces | 2 | `detention.rs`, `detention_record.rs`, `event/period.rs`, tick `city_pd.rs`, `city_pd_detention.rs`, `city_pd_period_events.rs` | order and taking; the federal force watches while any member yields; the takedown; a force that cannot pay takes no one; no member held twice; N = 3 draws equal today's on fixed seeds; N = 12 exact odds and replay; record bytes unchanged when empty; a stored game with state and federal detentions reopens |
| 5 | The meeting's side | 1 | tick `organization_meeting.rs`, `organizer/organization_period.rs`, `detention.rs` (agenda item), `organizer_runtime/state_nodes.rs` | the federal item refuses support; state bail goes to the county; members held by any force give no hours; the earned view names nodes 5 and 6 |
| 6 | 52 turns × 3 session names, re-pin, contract docs, ADR347 to accepted | 1 | the play-through driver (`material_runtime/wayne_playthrough_tests.rs`), pins and metadata, contract YAML | the same name gives the same bytes; no pin moves before node 3; the felt report (D) |

Outside this count: the tier-page screen and the federal notice in the client belong to the UI
thread, about 1 to 1.5 days.

Dependencies:

- Step 5 needs #1220 merged.
- Step 6 needs #1229 merged, because without it every stored national game stops at period 16. It
  also needs the play-through driver, which is still on `claude/wayne-playthrough`.
- Step 6's felt check needs the Wayne thread's fixes for membership growth and strikes.

**Collision risk.**

| Step | Lane B | #1220, #1222 | #1225 (merged) | #1226 | #1229 | #1230 |
|---|---|---|---|---|---|---|
| 1 | medium: `city_pd.rs` | none | rebase only | medium: `open.rs` | none | high: `register.rs`, `open.rs` |
| 2 | none | none | rebase only | medium: `observer_material` | none | none |
| 3 | high: `state_tree*.rs` | none | none | none | none | none |
| 4 | high: `city_pd*.rs`, `detention*.rs` | medium: `event/adapters.rs` (#1222) | none | none | none | low |
| 5 | medium | high: the bail in `organization_meeting.rs`, `organization_period.rs` | none | none | low | none |
| 6 | low | low | none | medium: pins | none | medium: pins |

To lower the risk:

- build step 1 on top of #1230, or after #1230 merges;
- give steps 3 to 5 to lane B's thread, after #1220 merges;
- re-pin in step 6 last, after #1226 or #1230 lands, whichever is first.

## G. Questions for the Director

1. **How does the federal force lean toward watching?**
   - Recommended: it watches while any member of the organization yields (C.5). No new number.
     Consequence: the leader is safe while the organization stays public, and three quiet periods
     bring a takedown.
   - Alternative: City PD's member rule with a longer window, W_fed = 6 periods, under AO.
     Consequence: a new Designed number, and the federal force acts as a slower City PD.
2. **How long is a federal detention?**
   - Recommended: 1 to 12 periods, Calibrated to the Eastern District of Michigan's median.
     Consequence: a member is lost for 6.5 periods on average, and for up to 12 periods (336 days).
   - Alternative: 1 to 6 periods, Designed under AO. Consequence: milder, and with no source.
3. **Can the organization pay support for a federal detainee?**
   - Recommended: no, as federal law provides (C.7). Consequence: the federal notice offers no
     choice, and no new money path is needed.
   - Alternative: support as City PD allows, paid to the national fund. Consequence: one more
     payee in #1220's order, to buy at most one period of up to twelve.
4. **Who weighs first, and does a watch protect a member?**
   - Recommended: the highest tier weighs first, and a force that watches or detains a member takes
     that member for the close (C.4). Consequence: two members are at risk each close after node 5
     and three after node 6, and the federal watch keeps local forces off the leader.
   - Alternative: every force weighs the same best-documented member. Consequence: nodes 5 and 6
     add almost nothing the player feels, except the federal length.

## H. The Director's rulings of 2026-12-16

A 52-turn play-through of this branch showed three faults: the State took nodes 2, 3, 5 and 6 in
four closes, a detention cost the organization nothing because every member but the organizer
was a slice with no hours, and the forces detained people who had left. The Director ruled:

1. **Escalation answers survival.** The fusion center is adopted only once City PD has begun a
   detention in an earlier period, and federal charges only once the state force has. The check
   comes before "threat not grown" and holds as `TierBelowHasNotDetained`. City PD's detention
   record keeps the period each force first detained (`first_detentions`), because a held row
   leaves the record when its member is free. The field is absent until a force first detains.
2. **A held slice costs the organization.** While held it makes no contacts and pays no dues: a
   member share owes dues on `dues_hours`, its hours less one worker's hours for each held
   household. A held household counts among the share's workers, so a hold lowers dues even where
   the workplace employs fewer than the share's households. Its bail is each household's hours
   at the force's going wage, each household priced at the hours a household that joins whole
   gives. State bail still goes to the county at the state force's price, and a federal
   detention still allows none.
3. **Former members rank last.** Someone no longer on the roster stands as a former member and
   ranks after every current one. The Director re-ruled the rest of this rule on 2026-12-17 (see
   below): as first built, someone the file had not named in 13 periods also dropped from the known
   count, and a 52-turn run then saw known members fall from 18 to 1 or 2 and the federal tier
   never join.

No number is added.

### The Director's ruling of 2026-12-17 02:45Z

> The state can drop individuals from active pursuit/collection, but they **never** drop a file.
> everything accumulates. you can stop being surveilled temporarily, but its like gravity. your
> either stopped temporarily or being sucked more into the eye of sauron, but you never orbit
> further away from it. just like in real life.

- **The file never shrinks.** City PD's file keeps every lead and record. The known count of the
  perceived threat (`known_members`) counts everyone the file has ever named, so it never falls.
  The tree's "threat has grown" test, the tier pages and the county's debt choice read that count.
- **Only pursuit pauses.** Someone the file has named in none of the last 13 periods
  (`PUBLIC_ACT_MEMORY_PERIODS`) leaves every force's detention ranking. A new lead or captured
  record on them brings them back with every tie the file holds on them.
- Current members still rank before former members.

## Numbers and their classes

| Number | Value | Class | Basis |
|---|---|---|---|
| State force positions | 3,856 | Observed | Michigan State Police FTE, FY2024–25 |
| Federal force positions | floor(37,083 × Michigan persons ÷ national persons), about 1,100 | Derived | FBI positions, FY2025; field office counts are not published |
| Longest federal detention | 12 periods | Calibrated | median of 176 days, Eastern District of Michigan |
| Cost and upkeep of nodes 5 and 6 | 40 h and $960; 8 h and $192 a period | Designed: node 3's values | Amendment AO, below |
| W, N, detention price, longest state detention | 3 periods, 3 periods, 8 h, 3 periods | Designed, already approved | ADR344 R2; the Director's cards of 10 December 2026 |

Amendment AO, for the cost and upkeep of nodes 5 and 6 (40 hours to adopt, then 8 hours a period;
money at $24 an hour):

1. **Gameplay:** the node becomes an act with a price that its force must keep paying, and a force
   that loses its paid time drops the node. At sourced budgets the price never binds. Only a
   smaller force would feel it.
2. **Realism:** setting up a desk takes about a week of an officer's time, and keeping it takes
   about a day each period.
3. **Effort:** the sources give one 233-FTE intelligence line for the Michigan State Police, which
   covers more than this desk, and no lines for an FBI field office. A cost built from them would
   be a guess, and it would change no outcome.

## Sources

- Michigan State Police, FY2024–25 line-item summary, House Fiscal Agency: 3,849.0 classified and
  7.0 unclassified FTE; intelligence operations 233.0 FTE.
  <https://www.house.mi.gov/HFA/PDF/LineItemSummaries/MSP_lineFY25.pdf>
- FBI budget request for FY2025, testimony: 37,083 positions.
  <https://www.fbi.gov/news/testimony/federal-bureau-of-investigation-budget-request-for-fiscal-year-2025>
- Field office headcounts are not made public:
  <https://www.washingtontimes.com/national/20051114-014005-3365r.htm>. The Detroit office's
  history page gives no current count: <https://www.fbi.gov/history/field-office-histories/detroit>
- US Courts, table H-9A, 12 months ending 30 September 2025:
  <https://www.uscourts.gov/sites/default/files/document/jb_h9a_0930.2025.pdf>
- 18 U.S.C. § 3142: <https://www.law.cornell.edu/uscode/text/18/3142>

Related: ADR291, ADR331, ADR341, ADR344, ADR345, and
[the public agencies design](2026-11-28-public-agencies-as-agents-design.md). When real state
budgets come, these forces become ADR331 agencies with accounts, and their paid time becomes money
that moves.
