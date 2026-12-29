+++
date = "2026-12-24T11:38Z"
topics = ["value-theory", "wages"]
status = "accepted"
decided_by = "claude: her pick of 2026-11-23 (ADR322 H2) says which work stores nothing; how the ledger keeps it is Claude's"
issue = "PER-425"
replaces = []
changes = ["ADR322 H2: its open question, which trades, is answered, and the ledger posts those hours to an end of their own"]
open = []
readings = []
+++
# Which trades' hours store nothing

The hours of lending, letting and guarding enter no good. The labour ledger posts them to `stores_nothing`, an
end of its own, so given, stored and ended still balance to the micro-hour.

This text was written into ADR322 on 24 December 2026, on a branch. A record that dev holds is not edited, so
it stands here.

## Decision

R1. THE SHARE. A workplace of the catalog can carry the share of its hours that is stored, in ten-thousandths. One
without a share stores all of them. Whole hours are split, and the part that stores nothing is rounded down.

R2. WHICH HOURS. It holds for every hour worked at the workplace: making, handling, installing and repairing. The
hours a good takes by its recipe, which value the opening stock and the profit rate, use the same shares.

R3. WHICH TRADES. The shares are ADR461 R5's, held once in the scenario's `[value_accounts]` table. The ledger
and the accounts of value against price both read them there. Police and the rest of public provision hand over
nothing that is sold, so no share is named for them.

R4. OLD CATALOGS. A catalog that names no share keeps its bytes and its digest.
