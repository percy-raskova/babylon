+++
date = "2026-12-29T23:58Z"
topics = ["police", "public-money"]
status = "accepted"
decided_by = "claude: it mends a count that left the record (ADR362 R7) and adds no number; it merges on Percy's yes"
issue = "PER-425"
open = ["Whose hours does an office keep first when it cuts? No ruling says. The force takes the office's cut evenly until one does."]
readings = []
changes = ["ADR362"]
+++
# Detroit's police are paid for the part of its first crew that their office still pays

City PD's paid time is the lower of two parts of its whole: what the county paid of the force's row, and the hours the
office that employs the force paid in the period that closed, over the hours it paid its whole crew in the game's first
period. It never passes the whole. The rest of ADR362 R7 stays.

## Why

ADR362 rests on the Director's words of 2026-12-10, that the State's budget is the whole force's paid hours. The line
of PER-393 already counts the hours the office paid, but against the crew it still has. An office that lets people go
shrinks both, so its police read as whole. In one game in which the first region left at turn 43, the office paid 20% of
its first crew's hours at turn 56 and 40% at turn 58, and read as 99% both times.

## Decision

R1. The office's hours are the ones it really paid, read once as the period closes, as before.

R2. They are measured against its crew's hours in the game's first period, which the campaign keeps with City PD's books
(`payroll_site_hours`). A bigger crew than the first pays the whole force and no more. A campaign without that count
keeps the crew of the period.

R3. The force takes the office's cut evenly. This is an assumption: no ruling says whose hours an office keeps first.

## Not chosen

Reading the attendance the office plans as the period opens, on the branch this was first written on. It misses hours
that were planned and never paid.
