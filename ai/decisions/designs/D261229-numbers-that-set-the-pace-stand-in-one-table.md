+++
date = "2026-12-29T16:00Z"
topics = ["abroad", "imperial-rent"]
status = "accepted"
decided_by = "R261223-first-region-breaks-near-turn-45"
issue = "PER-425"
open = []
readings = []
changes = ["ADR392 B6"]
sets = ["national-rebuilt pace.police_abroad = 150", "national-rebuilt pace.movements_abroad = 12"]
+++
# The numbers that set the pace stand in one table

The numbers tuned for play stand in the `[pace]` table of `content/scenarios/national-rebuilt/game.toml`, each with
its unit, its target, its reason and the record that sets it. The game, its tests and the test games read them there.

## Why

Two numbers set when a region abroad leaves: what its government pays its police, and how many people its movement
opens with. The class rules read a region's people one by one (ADR425), so its movement grows faster, and they moved
the second number from 1,000 in a million to 12. A later join of two branches brought 1,000 back, and nothing noticed.

With 1,000, the first region left at turns 24, 28 and 31. The first number was measured again with 12, in one game in
which no region leaves (police at 10,000, 56 turns, the joined line `befb7e2e4`). Its hours and people were then played
against 200,000 throws of the movements' dice for each setting:

| police, in 10,000 hours of tax | usual first break | first break at turns 40 to 50 |
| ---: | ---: | ---: |
| 150 | 45 | 84% |
| 170 | 47 | 80% |
| 190 | 49 | 71% |
| 230 | 52 | 48% |

Three games were then played at 150. The first region left at turns 40 (`tick-third`), 43 (`tick-read`) and 51
(`national-tick`), and the last one three to five turns later.

## Decision

R1. Each of these numbers is changed in one place, its `value` in `[pace]`. A test game changes it with `WORLD_PACE`.

R2. A decision record that `sets` a number gives the same value. `python3 tools/decisions.py check` compares the table
with the newest such record. A join can bring back an old scenario file, but it can't take a record away.

R3. The game refuses a tuned number without its unit, target, reason and record.

## Not chosen

`defines.toml` of the same scenario, where AGENTS.md puts numbers. `tools/make_national_opening_numbers.py` writes that
file from a template, and its test compares the two byte for byte. A number there would take an edit in three files.
