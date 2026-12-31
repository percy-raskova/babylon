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

R5. A GAME THAT IS CLOSED finishes the view and the records of the turns it played first, for at most 150 seconds, as before.
City PD isn't asked.

R6. A GAME THAT IS STOPPED DEAD opens again at its last saved turn. It owes the records of three turns at most: one being
worked out, one that waits and one being stored. It makes them from its save as soon as it is open, oldest first, beside
whatever the player does, and one large rebuild at a time (ADR465 R5). The next turn waits until they are worked out, so what
is owed never grows. Closed before that, it makes the rest the next time. ADR465 R7 left them to the program that publishes
records, which starts over whenever a turn begins, so a player who never rests would not have had them.

R7. MORE THAN THREE were played without records, or by a version before this one, or follow a period whose storage was
refused. That program still makes those while the player rests (ADR465 R5), and the money page says up to which period the
records reach. It also makes the full view that a stopped game owed, as before.

R8. CITY PD'S MODEL ENDS WITH THE GAME, whatever ended it.
