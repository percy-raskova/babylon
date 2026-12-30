+++
date = "2026-12-30T14:00Z"
topics = ["contact", "nation"]
status = "accepted"
decided_by = "R261225-street-brawling-is-built-as-on-paper"
issue = "PER-210"
open = []
readings = []
changes = ["ADR481 M7"]
sets = ["national-rebuilt pace.militia_leaves_one_in = 4", "national-rebuilt pace.militia_out_periods = 1", "national-rebuilt pace.militia_breaks_up_at_losses = 2", "national-rebuilt pace.militia_breaks_up_within_periods = 3", "national-rebuilt pace.militia_breaks_up_under_people = 12", "national-rebuilt pace.militia_gone_periods = 13"]
+++
# Street brawling joins the Wayne version, with its numbers in the table of tuned numbers

What brawling does stands in ADR507 (going to the militia, and what breaks a small one up) and ADR508 (officers we beat
stay off the street). This record says where its numbers stand and what the join settled.

## Decision

R1. What a lost fight costs the militia and what breaks it up are six numbers of `[pace]` in the campaign's `game.toml`,
each with its unit, its target and its reason. The values are the ones the Director approved on 25 December 2026. They
were never played against another setting in a whole game.

R2. A campaign whose county can grow a militia gives all six. One without a militia asks for none.

R3. A test game changes them with `WORLD_PACE`, as it does the two numbers for abroad.

## Not chosen

Defaults in the code for a table that leaves one out. A mod would then play by a number that its files don't show.
