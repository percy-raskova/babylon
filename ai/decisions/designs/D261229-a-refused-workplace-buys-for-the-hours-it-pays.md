+++
date = "2026-12-29T15:45Z"
topics = ["labor", "production"]
status = "accepted"
decided_by = "claude: it makes the service orders follow a rule already in the game and sets no new number"
issue = "PER-425"
open = []
readings = []
changes = ["D261225-workplace-refused-service-hires-less"]
+++
# A refused workplace buys services only for the hours it pays

Where a workplace that was refused a service hires for less, it also plans, asks for and buys the services of those
batches alone (`hiring_reads_refused_services`).

## Why

A crew stays on the rolls one period longer than its hours are paid: people are laid off once the need has been low for
two closes. The next period's batches were planned by the people on the rolls, so a refused workplace asked for the
services of its whole crew and paid for them, while it paid only part of the crew.

In a recorded game (`adjusted/tick-read`, seed 319, at `ad0b80549`) the private food maker of Wayne County held $87
million at turn 38. Its one provider of power, the public utility of Riverside County in California, had run out of
consumer goods and ran 44 batches instead of 810. At turn 38 the food maker got power for 752 of 9,132 batches. It
then paid for 4,946 batches of labor, asked for the services of 9,136, and spent its last $18.7 million on them. The
money ran out before the last two services, so it made nothing, and it stood still through turn 53, the last one played.

## Decision

R1. The batches a workplace plans for the next period are no more than the batches the bound on hiring pays for. Its
service orders follow its plan.

R2. A workplace that was refused nothing plans as before. So does every world whose policy does not read refusals.

## Not chosen

Laying the crew off at once. That is the rule on layoffs, and it isn't what emptied the workplace.

Owners' money for the stopped workplace. Its owner is a company, which pays out what it earns and puts nothing into a
losing workplace (ADR318 L1).
