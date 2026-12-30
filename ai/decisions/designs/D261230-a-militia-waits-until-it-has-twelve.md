+++
date = "2026-12-30T15:30Z"
topics = ["contact", "nation"]
status = "accepted"
decided_by = "R261230-a-militia-waits-until-it-has-twelve"
issue = "PER-210"
open = []
readings = []
changes = ["ADR481 M3"]
sets = ["national-rebuilt pace.militia_comes_from_people = 12"]
+++
# A militia waits until it has twelve people on the street

## Decision

R1. The county's militia comes for a program or for the organizer only in a period in which at least twelve of its people
are on the street. What ADR481 M3 asks besides stands: it outnumbers the organizer and the cadre, and its attacks are five
periods apart.

R2. People who sit out a period after a beating are not on the street. A militia that is left with fewer than twelve signs
people up until it has them again.

R3. The number is `militia_comes_from_people` in `[pace]` of the campaign's `game.toml`. At 0 a militia comes as soon as it
outnumbers us, as before.

R4. The news that a militia has formed says how many it waits for. How many it has shows where it did before: at a
workplace where the movement has members or has looked.

## What it does to breaking one up (ADR507)

Nothing changes there. Twelve who are beaten leave nine for good, and a second win within three periods breaks up those
nine and the few who joined since.
