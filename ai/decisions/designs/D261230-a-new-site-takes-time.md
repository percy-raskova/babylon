+++
date = "2026-12-30T05:00Z"
topics = ["production", "imperial-rent"]
status = "accepted"
decided_by = "R261224-big-things-take-longer"
issue = "PER-370"
open = []
readings = []
changes = []
sets = ["national-rebuilt pace.site_mines = 16", "national-rebuilt pace.site_chips = 13", "national-rebuilt pace.site_factories = 6"]
+++
# A new site takes time

A workplace has room for the machines it opened with and for each one it has built a site for since. A machine past that
room waits for its site: 16 turns at a mine, 6 at a factory or a power plant, none at a shop, a service or an office.

## Why

Every machine took two turns, one to make and one to put in, whether it replaced a worn lathe or doubled a mine. In a
game in which Latin America leaves and copper is its good, copper makers at home doubled within about a year, so losing
the region's copper cost the country little. A new copper mine takes 2.4 years to build, and years of permits before it.

The growth out of surplus (ADR463) doesn't slow this. Its limit of 1 in 100 machines a turn holds for growth past the
plan. A plan above what the machines can make asks for all it lacks at once, as far as the business's money goes and
its machine earns enough. In turns 2 to 25 of one game, businesses that lacked machines for their plan asked for all of
them in one close 32 times in 100, for all their money bought 51 times, and for less because a machine earned too
little 17 times.

This is the working period of Capital, Volume 2, chapters 12 and 13: money lies in a site for as long as it is built,
and brings nothing back.

## Decision

R1. A process has a room, the machines its installation policy replaces to at the opening. It only grows. Machines that
wear out or are let go leave their room behind, so putting them back is as quick as before.

R2. Machines past the room are ordered, paid for and brought in as any other. They stand on their site until its turns
are up, and nobody puts them in before. They count as held, so they aren't ordered twice.

R3. While a site is built, a machine that wears out in the room of before is replaced beside it.

R4. The turns come from the trade, in the rows of `[pace]` whose names start with `site_`. Each row names its trades. A
trade that no row names, or a value of 0, builds without a site.

R5. The yearly return of ADR463 counts the machines on a site as installed. A business whose machine would earn less
than the least return once the site's turns are added to its life grows no further than its room. How much work it needs
for that is D261230-a-machine-is-reckoned-over-a-year.

## The numbers

| Trades | Turns | From |
| --- | ---: | --- |
| Mines, copper, iron ore, steel, lithium and cobalt | 16 | half of the 31 a new copper mine takes to build (S&P Global, June 2024). The half is ours |
| Chips | 13 | about half of the 24 to 33 a new chip plant takes (Center for Security and Emerging Technology). The half is ours |
| Factories, car plants and power plants | 6 | ours, with no source |

Smelters and steel mills take as long as a mine by the same sources (43 and 31 turns for a new one), so they stand in
its row. No source here gives a car plant's time, so it takes a factory's.

Where jobs don't hold within 15% before the first region leaves, the 6 is shortened first, never the mines or the chips.

## Not chosen

- A longer time at the machine's maker. Every replacement would wait as long as a new mine.
- A machine that is installed but usable only later. Its wear, its hours and its owner's books all begin when it can run.
