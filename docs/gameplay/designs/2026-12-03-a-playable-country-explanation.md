# A playable country: explanation

Date: 2026-12-03. Decision record: ADR341 (accepted 2026-12-03). The definition, the
acceptance tests, the schemas and the breakdown are in
[2026-12-03-a-playable-country-reference.md](2026-12-03-a-playable-country-reference.md).
This page says why they take the shape they do. The marks (Ruled, Welcomed,
Proposed, Open) mean what the reference says they mean.

## Why define playable now

The goal "a playable country" was chosen on the morning of 3 December, and
Linear was rebuilt around it. Milestone 4 then carried a finish line of "a
playtest campaign of at least 13 periods". The lead wrote that line; the
Director never ruled it. Thirteen periods is one year. It shows that a loop
turns, not that a game exists. The Director asked for an interview to fix the
target before more is built toward the wrong one, and said what was wanted: a
4X political decision strategy game, hyper-realistic yet also fantasy, whose
realism from real data is what makes it engaging.

A finish line that can be argued about is not a finish line. So the reference
states playable as ten statements and nine tests. Each statement is either
something the Director ruled, or it is marked as not yet ruled.

## Why the game ends at 260 periods, and why that is not the Party clock

The Director ruled that a v1 game runs 20 years from founding and then returns
the world state (Ruled). The docs had a different clock: porch-02 §6 starts a
20-year clock when the organization becomes a Party through a two-key lock, and
the simulation keeps running afterward ("No End of History"). The two differ on
when the clock starts and on whether play continues.

The Director kept the docs' clock as the long-term plan and overruled it for
v1. The reason is practical. 260 periods is "plenty of time to see behaviors",
and a fixed end gives every test a fixed length. It also means the economy must
hold for 260 periods, which is why milestone 1's proof moved from 13 periods to
260 the same day.

## Why the correct line is structural, not declared

The Director ruled that the MIM line is correct, and also that the game must
allow other styles of play to be meaningful (Ruled). These fit together only
one way: the rules never name a line as correct. They make the world such that
the practice the MIM line advocates is the one that survives the threat
environment and expands, and every other practice runs into a structural
pitfall. The Constitution already requires this (nothing may guarantee victory
or collapse), and research/24 already says there is no "correct line" button.

So nothing in the definition tests that a label wins. T8, the tendency runs,
tests the structure instead: left to run, each founding tendency should land
where its practice leads. That test is only Proposed, because the docs' four
endgames are basins of a longer game, not named endings per tendency inside 20
years (Open, O7).

## Why god mode first

The Director ruled that development runs in god mode, with filters added later
(Ruled). The events design (ADR327) had built its pages around earned
knowledge: a quantity appears only once an organization has earned it, and a
page never says why an actor chose. Designing those filters before the things
they filter exist would fix the fog around guesses. In god mode every event
page shows the actor's ranking, the odds and the formulas, so the designer can
see why the world did what it did. The earned-knowledge rules then become the
filters, one at a time. God mode never enters the world hash, so the filters
cannot change what happens, only what is shown.

## Why the hex is the site, not the target

The docs settled on H3 res-7 hexes with the county above them (Amendment U,
ADR091). They never said what a player aims at. The Director ruled that the hex
is where an action happens, not what the player aims at (Ruled). Targets stay
the typed things the practice contract already validates: a class, a labor
process, a facility, a commitment.

This leaves the hex two jobs: it places an act, and it carries what spreads face
to face. That is why agitate spreads along hex adjacency while a strike travels
the supply and employment edges of the economy (Welcomed). The docs already had
both layers: a physical layer of adjacent hexes and a social layer of relations
(specs/036 and the old topology edge types). Rust today has neither hex
adjacency nor a spreading step, so M4.4 builds the first.

## Why one schema for every actor

The Director asked for events and actions to be separated, actions being a kind
of event, in one schema aimed at emergence (Ruled, ADR340). If the player acts
through one machinery and capital and the State through another, the player's
acts are special and the world is scripted around them. With one schema, a
business's capital strike, the State's repression and the player's agitation are
the same kind of record. Each names its causes, and the records form a DAG. That
DAG is what lets an event page answer "who did what after what".

## Why trees change grammar, not numbers

The docs say the Line/Doctrine screen is "never a generic bonus tech tree". The
Constitution forbids imposing a functional form on mechanics. A node that adds
ten percent to recruitment would do both. So the Proposed node schema lets a node
open an act, validate a target or set a tag, and nothing else. What the act then
achieves comes from the world.

The Director asked for a "political decision chronology DAG". Read against the
docs on ideology, that is the doctrine DAG with dates: the record of which nodes
an organization adopted, in what order, and what it gave up to do so (Proposed).

## Why the State's tree runs on budget and threat

The lead offered three drivers: a clock, the budget or perceived threat. The
Director chose a combination of budget and perceived threat (Ruled). Threat gives
pressure without a timer, so the State escalates because of what the player and
others do. Budget ties repression to the public accounts, so repression competes
with transfers for the same money. That is why M4.9 rests on PER-380 (now decided: set budgets with public debt),
and why "perceived threat" still needs a measure (Open, O6).

Appropriating State tech was discarded (Ruled).

## Why capital's tree makes the economy complex

The Director ruled that capital has a tech tree and that it must show in land
use, the composition of capital, the labor force, equipment and machinery. This
is the reason the economy cannot be a backdrop. A technique is a recipe that
needs a set of equipment, a number of hours per unit and a footprint of land
(Ruled). A business that adopts a cheaper technique out of its realized surplus
needs fewer hands; the displaced go to the reserve army at once. That is a
decision a business takes for its own reasons, and the player feels it as
unemployment in a place. Two techniques per industry, the core and periphery
pair, is the smallest form that still shows this.

It also means the capital tree sits on top of equipment orders, the subject of
PER-379, now decided: any maker fills an order, paid at delivery.

## Why the breakdown is ordered as it is

The pieces of milestone 4 that need a full campaign (M4.1, M4.10, M4.11, M4.12)
cannot be accepted before milestone 1 holds for 260 periods. It does not yet:
the best buildable stack loses about 1.1% a period, and runs stop near period 22
when the equipment table fills. The pieces that do not need a full campaign can
go first: the event schema (M4.3), hex adjacency (M4.4) and the non-player acts
(M4.7) all test on fixtures. The verbs (M4.5) need a ruling on costs. The
doctrine tree (M4.8) needs a ruling on the doctrine model.
