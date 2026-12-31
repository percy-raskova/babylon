+++
date = "2026-12-31T06:30Z"
topics = ["prices", "labor"]
status = "accepted"
decided_by = "claude: it stops two rules of ours from swinging against each other; the one number in it, one hand in a hundred, is ours"
issue = "PER-425"
open = []
readings = []
changes = []
+++
# A service steps its price down when its crew had time

Care in Wayne ran short every second turn from turn 24 of a played game: nobody, then thousands, then nobody. A service
hires for exactly what it was asked for, and it cut its price by a fortieth whenever its machines could have served more,
which is nearly always. The lower price brought more people than its crew could serve, the next turn sold out, the price
went back up and the crew with it, and it began again.

## Decision

R1. **A local service hires one hand in a hundred more than it was asked for.** Local services are care, restaurants and
hotels, business services and public offices. A public office that keeps the staff its data gives it isn't touched.

R2. **It steps its price down only where more of its crew than that stood idle.** Its machines no longer count. The steps up
are as before.

R3. **Homes and power stay as they were.** Rent falls when homes stand empty and power's price when plants have room,
because those sell what stands there, not a crew's hours.

It is a rule that a world asks for (`AdjustmentRule::ServiceStepDownWithSpareCrew`), so a world that doesn't keeps every
byte. The national game asks.

## Why both halves

R2 with any idle hour counted, and without R1, changes next to nothing: six turns of the same game came out the same. When
the price fell the crew had been idle by 0.1 to 1.1%, and that already counted. With one hand in a hundred more, a service
that is asked for as much as the turn before holds its price and its crew.

## Measured

Four games of 40 turns with nobody acting, on b3fa10bc8: from the scenario's own start, and from one where each home opens
with up to a tenth more or less money (a new seed changes nothing in such a game).

| | Before, start 1 | With it, start 1 | Before, start 2 | With it, start 2 |
|---|---|---|---|---|
| At work in the US at turn 40, millions | 160.6 | 164.4 | 160.5 | 164.5 |
| A unit of care at turn 40 | $23.78 | $22.49 | $23.85 | $22.53 |
| An hour's pay at turn 40 | $34.35 | $34.88 | $34.31 | $34.94 |
| Hours of pay for a unit of care | 0.69 | 0.65 | 0.70 | 0.65 |
| Turns 13 to 40 with 1,000 or more without care in Wayne | 16 | 4 | 14 | 5 |
| People without care in Wayne, mean of turns 13 to 40 | 1,740 | 640 | 1,950 | 560 |

The first twelve turns are as before: Wayne is short of care in most of them, up to 29,000 people in turn 4. Those come from
the opening and the hiring that follows it, not from this swing.
