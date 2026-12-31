+++
date = "2026-12-31T00:10Z"
topics = ["performance", "storage"]
status = "proposed"
decided_by = "Babylon threads, within ADR465. Percy, 2026-12-30: 'Once we get past 16 gigabytes, we need to optimize.'"
issue = "PER-416"
open = []
readings = []
changes = ["ADR465", "ADR399"]
+++
# The rest of a turn is made while the player reads

## Decision

R1. THE PLAYER WAITS FOR THE TURN ALONE. Three things only read the period that has closed: its full view, City PD's odds for
the next period, and the money, labor and share records. A running game makes them once the period is saved, on threads of its
own. ADR465 R7 worked the records out beside the period's own storage, and ADR399 R1 made the view right after it; the rest of
both stands.

R2. CITY PD LAST. The records and the view are worked out side by side, because both read the worlds of the closed period, and
the records are stored beside whatever follows. City PD is asked once the view stands, so its model is never in memory beside
the making of the view.

R3. THE NEXT TURN WAITS FOR WHAT IS LEFT OF THEM. Nothing is asked, kept or stored in another order than before, so a game that
is played straight on and one that is played slowly are the same to the last number.

R4. CITY PD SEES THE CLOSED PERIOD AND NOTHING ELSE. It chooses while the player plans, so it is given the world of the period
that has closed. An order that the player has placed since is no part of it.

R5. A GAME THAT IS CLOSED finishes the view and the records first, for at most 150 seconds, as before. City PD isn't asked.

R6. A GAME THAT IS STOPPED DEAD opens again at its last saved turn. The records and the view that it still owed are made from
the save by the program that publishes records, while the player rests, one period after the other (ADR465 R5). The money page
says up to which period they reach. The game stores its own records again once that program has caught up. City PD's model ends
with the game, whatever ended it.
