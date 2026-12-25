# A playable country: reference

Date: 2026-12-03. Decision record: ADR341 (accepted 2026-12-03). Companion explanation:
[2026-12-03-a-playable-country-explanation.md](2026-12-03-a-playable-country-explanation.md).

This page states what "playable" means for v1, how to test it, the schemas it
rests on, and milestone 4 cut into pieces. It does not argue for any of it; the
explanation does.

## Marks

Every item carries one mark.

| Mark | Meaning |
|---|---|
| **Ruled** | The Director ruled it on 2026-12-03 (or earlier, where cited). |
| **Welcomed** | The lead proposed it in the interview and the Director welcomed it. |
| **Proposed** | Put to the Director or drafted here. Not objected to, not confirmed. |
| **Open** | Not settled. Nothing here settles it. |

The Director approved ADR341 as written on 2026-12-03 ("approve ADR341 and
PR1104"). Every item marked Proposed below is approved with it. Open items
stay open.

## 1. The definition

A v1 build is playable when all of D1 to D10 hold.

| # | Statement | Mark |
|---|---|---|
| D1 | A campaign starts at founding on the national world (the country), from a start-screen choice. | Ruled (goal "a playable country") |
| D2 | The v1 start offered is Wayne County / Detroit, the MIM(P) circle, Baseline Late-Empire. | Proposed |
| D3 | The campaign runs 260 four-week periods from founding, then reaches its verdict and returns the world state. A later period runs only when the player chooses Keep playing; the verdict at period 260 stays the verdict. | Ruled (amended by ADR370) |
| D4 | Through all 260 periods the national economy supplies: milestone 1's proof holds on the same world. | Ruled (milestone 1 at 260 periods) |
| D5 | Each period the player can order acts from the six demo verbs, filed into the 3x3 grid. | Welcomed |
| D6 | Each period non-player actors act through the same act schema: a business can play capital strike, the State can repress, the State and capital can adopt tech nodes. | Ruled (one schema, ADR340 D2); the verb set is Welcomed |
| D7 | Every act and every outcome is an event with its causes. The events form a DAG. | Ruled (ADR340 D1, D3) |
| D8 | Three trees exist: doctrine (about 12 nodes), State (6 nodes), capital (2 techniques per industry). Adopting a node is an act. | Ruled (sizes and the State and capital trees); node schema Proposed |
| D9 | God mode is on. Every event's page shows every quantity, each actor's ranking, the odds and the formulas behind an outcome. | Ruled (ADR340 D4) |
| D10 | Equal seed and equal acts give an equal world hash. Every draw is one Amendment AN allows. | Ruled (CONSTITUTION, Amendment AN) |

The return at the end of period 260 (D3) is the world state. Its form (a save, a
report, both) is **Open**.

## 2. Acceptance tests

Playable is reached when T1 to T9 pass. The set as a whole is **Proposed** as
milestone 4's finish line. It replaces the drafted "a playtest campaign of at
least 13 periods", which the Director never ruled.

| # | Test | Checks | Mark |
|---|---|---|---|
| T1 | Unattended run, no player acts, 260 periods on the national world. | Completes. The economy holds by milestone 1's measure. The world state is returned after period 260, and no period 261 runs unless the player chose Keep playing (ADR370). | Proposed (D3, D4 are Ruled) |
| T2 | Replay of T1 and of one played campaign. | Same world hash every period. | Proposed (D10 is Ruled) |
| T3 | One fixture per demo verb and for State repression. | The act validates, resolves, writes only its declared effects, and leaves an event whose causes name the order or the actor's decision. | Proposed |
| T4 | Propagation fixtures. | Agitate reaches the hex neighbours of its site and no other hex. A strike's effect reaches the target's supply and employment edges. | Proposed (the layers are Welcomed) |
| T5 | Causal record over a full T1 run with scripted test acts. | Every cause resolves to an earlier event. No cycle. Every event of an act names at least one cause. | Proposed |
| T6 | Tree fixtures. | Each node's adoption is an act with an event. A node with an unmet `requires` or a present `excludes` is refused. No node writes a numeric coefficient. The State adopts only when budget and perceived threat allow. | Proposed |
| T7 | God mode page check. | An event page shows rankings, odds and formulas. Toggling god mode leaves the world hash unchanged. | Proposed (D9 is Ruled) |
| T8 | Tendency runs: each founding tendency run unattended for 260 periods. | Each lands in its documented ending. | Proposed by the lead. What each tendency's ending is inside 260 periods is **Open** (see section 5). |
| T9 | A played campaign: a person plays the v1 start from founding to the return in god mode. | No dead end, every period offers at least one act that changes something the person can read back. | Proposed |

## 3. Schemas

### 3.1 The event

**Ruled** (ADR340): "event" names the one schema of records with causes. An act
is a kind of event. Every actor uses it.

The field list below is **Proposed**. It maps the ruling onto what the code
already has (the practice intent of ADR234, `PracticeId`, `AuditReceipt` rows).

| Field | Content |
|---|---|
| `event_id` | Stable id, ordered within a period. |
| `period` | The period the event closed in. |
| `kind` | `act` or `outcome`. An `act` is a decision by an actor; an `outcome` is what the engine wrote. |
| `actor` | For an act: the organization, business or State apparatus that decided. Empty for an outcome. |
| `cell` | For an act: its 3x3 cell (row, column). |
| `practice` | For an act: the concrete practice filed in the cell, such as `PracticeId::Agitate`, or a tree adoption. |
| `target` | A typed target as `intent.rs` validates it (SocialClass, LaborProcess, Facility, a commitment, a tree node). Never a hex. |
| `site` | The H3 res-7 cell where the act happens (Ruled: the hex is where an action happens). |
| `causes` | One or more earlier `event_id`s. Must be non-empty for an act. |
| `draws` | The seed-derived draws used, by Amendment AN slot. |
| `writes` | The typed effects written, by place kind. |
| `cost` | What the act spent. The resource set is **Open** (section 5). |

### 3.2 The tree node

The schema is **Proposed** (put to the Director, not objected to, not ratified).
It serves all three trees.

| Field | Content |
|---|---|
| `node_id`, `tree` | `doctrine`, `state` or `capital`. |
| `requires` | Nodes that must be held. |
| `excludes` | Nodes that cannot be held with this one. |
| `cost` | Paid at adoption. |
| `upkeep` | Paid each period. Unpaid upkeep decays the holder toward the parent node. |
| `adoption` | The act that adopts it (an event, section 3.1). |
| `grants` | Changes to the act schema and tags only: an act made available, a target made valid, a tag set. Never a numeric bonus. |

The "political decision chronology DAG" is the doctrine DAG made dated: the
versioned record of adoption events (**Proposed**).

### 3.3 The three trees for v1

| Tree | Shape | How it advances | Mark |
|---|---|---|---|
| Doctrine | About 12 nodes: four trunks, three deep. | The player's adoption acts. How a line is held (declared, practiced, drift) is **Open**. | Size Ruled; model Open |
| State | 6 nodes, nearly a straight line. | By a combination of its budget and its perceived threat. | Ruled. What perceived threat measures is **Open**. |
| Capital | Two techniques per industry: the core and periphery pair. | Each business adopts as an investment act out of realized surplus. | Ruled |

A capital technique (**Ruled**) carries a required equipment set, a labor
requirement per unit and a land footprint. Adoption sends displaced labor to
the reserve army at once. Land use changes only when a workplace opens or
closes.

Player appropriation of State tech is discarded (**Ruled**).

### 3.4 The demo verbs

**Welcomed**. Cells follow ADR187 and the mapping in ADR340's lead readings.

| Verb | Actor | 3x3 cell | Target (as `intent.rs`) | Travels on | Today in code |
|---|---|---|---|---|---|
| Investigate | player | Manage resources / Other actors | Facility | not stated (**Open**) | Validates; no effect |
| Agitate | player | Project power / Population | SocialClass | Hex adjacency (Welcomed) | Validates; no effect. No hex neighbour function exists in Rust. |
| Organize | player | Project power / Population | SocialClass or Organization | not stated (**Open**) | Validates; no effect |
| Strike | player (and unions) | Project power / Population | LaborProcess | Supply and employment edges (Welcomed) | Proposal admitted; resolver is the pay fight's (milestone 3) |
| Mutual aid | player | Manage resources / Population | SocialClass | not stated (**Open**) | Referenced in the tick and persistence crates |
| Capital strike | a business | outside the player's grid | its own commitment | through the economy | Validates; no effect |
| Repression | the State | outside the player's grid | the best-connected people | social edges (Welcomed) | Not built (PER-355 holds the old State automaton) |

Blockade, occupation and damage wait until after the demo (**Welcomed**).

## 4. Milestone 4, cut into pieces

The cut is **Proposed**. "Needs" lists hard dependencies. PER-381 to PER-389
were filed for this cut, in Backlog under milestone 4.

| # | Piece | Needs | Covers | Issue |
|---|---|---|---|---|
| M4.1 | Start the campaign from the v1 start on the national world; count 260 periods; stop and return the world state. | M1 | D1 to D3, T1 | PER-382 |
| M4.2 | God mode as one global debug setting, outside the tick hash; event pages show rankings, odds and formulas. | M4.3 | D9, T7 | PER-383 (PER-45 is the post-v1 dashboard, not this) |
| M4.3 | One event schema for every actor, with causes and the DAG check. | none | D6, D7, T3, T5 | PER-381 |
| M4.4 | Hex adjacency in Rust: res-7 neighbours loaded with the spatial reference. | none | T4 | PER-384 |
| M4.5 | Player verbs: investigate, organize, agitate, mutual aid. | M4.3, M4.4 (agitate), costs ruling | D5, T3 | PER-26, PER-56, PER-58 |
| M4.6 | Strike as a player act on the pay fight's resolver. | Milestone 3 | D5, T3, T4 | PER-371 |
| M4.7 | Non-player acts: capital strike by a business; State repression at the best-connected. | M4.3 | D6, T3 | PER-385 (PER-355 is wider) |
| M4.8 | The node schema and the doctrine tree (about 12 nodes). | Doctrine model ruling, M4.3 | D8, T6 | PER-386 |
| M4.9 | The State tree (6 nodes) on budget and perceived threat. | Perceived-threat ruling, M4.8's schema (PER-380 decided: set budgets, public debt) | D8, T6 | PER-387 |
| M4.10 | Capital techniques: two per industry, adopted from realized surplus. | M1, M4.8's schema (PER-379 decided: any maker, paid at delivery) | D8, T6 | PER-388 (related: PER-338) |
| M4.11 | Households and population groups on the national world. | M1 | D4, D6 | PER-369, PER-366 |
| M4.12 | The acceptance harness: T1, T2, T8 as commands; T9 as a playtest script. | M4.1 | T1, T2, T8, T9 | PER-389 |

Interface stage 3 (milestone 2) is where the 3x3 is shown. M4.5 to M4.7 need it
for T9, not for T3.

## 5. Open items

None of these is settled here.

| # | Question | Where it stands |
|---|---|---|
| O1 | The doctrine model. | The lead recommended a declared line plus a practiced line, with drift tracked between them. Not ruled. |
| O2 | Which edge layer each act travels on, beyond agitate (hex adjacency) and strike (supply and employment). | Not ruled. |
| O3 | The cost of each act in Cadre, Money and Supporters. | No cost per cell is stated anywhere; Rust has one `ActionBudget` number and organizer hours. |
| O4 | PER-378 (how abroad spends), PER-379 (equipment orders and growth), PER-380 (public accounts). | **Decided** under the Director's delegation on 2026-12-03, no longer open: any maker fills an equipment order, paid at delivery; orders bounded by the buyer's free cash; growth not bounded by the opening; abroad is a mirror economy; public accounts run set budgets with public debt. |
| O5 | Whether the tick loop keeps state out of Postgres. | A principle was given in the interview, not checked against the code. |
| O6 | What perceived threat measures, for the State tree. | Not ruled. |
| O7 | What each founding tendency's documented ending is inside 260 periods (T8). | The docs' four endgames (porch-02 §15) are basins, not mapped to tendencies, and the docs' clock started at the Party's founding, not the circle's. D2 offers one tendency, so T8 also needs the other three as start choices. |
| O8 | The form of the world state returned after period 260. | Not ruled. |

## 6. The hard dependency

Since 2026-12-05 milestone 1 is ADR343's good-enough bar (52 periods); holding
for 260 periods is the later proof (D4, T1). It does not hold yet.
The best buildable-only stack loses about 1.1% a period, and no run passes
period 22 until the equipment cohort table stops filling. The PER-370 repair
thread owns this. T1, T2, T8 and T9 cannot pass before it lands.
