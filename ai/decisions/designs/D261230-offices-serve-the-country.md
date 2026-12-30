+++
date = "2026-12-30T19:31Z"
topics = ["public-money", "households"]
status = "accepted"
decided_by = "claude: the opening left people without offices because of where an office stands"
issue = "PER-425"
open = ["Offices still stop for a turn when a rented room, a consultant or power is missing. What a missing good stops (D261230-what-a-missing-good-stops) takes the first two away."]
readings = ["ADR326 S5 names five services: utility, leisure and business services sold across the country, housing and household services in their own state. It doesn't name public provision. That offices are used in the household's own place was a reading of Claude's under it, and that reading is what changes here.", "The design of 27 November 2026 left public provision out of shared custom until the public agencies are built. It gave no reason that a household group should use one office alone."]
changes = ["ADR326"]
+++
# Offices serve the country, and a household group uses several of them

Every household group in the country is dealt public offices the way it is dealt every other service: several of them,
each with its share. A place's own offices serve its people first. Where they are too few, the nearest offices with room
serve the rest, those of its state before the others.

## Why

Everybody needs one unit of public provision a turn, and the country's 9.27 million office workers can do 334.1 million
units for 334.9 million people. Yet 50.5 million people opened without it, for two reasons, both ours:

- A place could use its own offices only. The payroll says where an office stands and not whom it serves. The federal
  offices of Washington could serve eight times the people who live there, and Fort Bend County's 39 in 100.
- A household group was tied to one office for the whole game. In Wayne everybody with no job and no property used the
  federal office alone, so that office's bad turn was theirs.

Whoever goes without counts as stranded, so the class counts moved with this and with nothing that happened to anyone.

## Decision

R1. With a table of day-one demand, public provision is dealt over the whole country by `targets::deal_area`, as leisure,
utility and business services are. A place's demand is what its households need, so the table has no row for it.

R2. A household group holds a row at each office it is dealt, with its weight. The weights follow what each office can do
from turn to turn, as they do for every shared service.

R3. Public provision still has no market. It is paid first, at its token price (ADR375). What one office doesn't do is
not carried to the next one.

R4. The class rules don't change: whoever is short of public provision goes without, as the Director ruled on December
30 (R261230-offices-count-among-the-needs).

## Played

One start (seed 319), 26 turns, nobody acting. People in the country who went without a unit of public provision, on
average: 38.5 million before and 14.0 million after. In turn 1: 50.5 million and 0.8 million. What is left in the later
turns is offices that stop when a rented room, a consultant or power is missing (9.3 million) and offices that lost
staff (4.7 million).

## Not chosen

- **Offices across the country with one office for each group.** Tried: 23.9 million people still open short, because
  the groups don't come in the sizes of the offices.
- **By owner: federal offices for the country, state offices for their state, local ones for their place.** It is the
  truer picture, but it leaves 23 million short on paper. Local payrolls differ from place to place, and a place with
  fewer clerks a head isn't shown to go without anything.
- **A smaller need where offices are few.** It would hide a cut in a place's offices, which should be felt.
