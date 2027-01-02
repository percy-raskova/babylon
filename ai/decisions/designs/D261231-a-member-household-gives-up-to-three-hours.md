+++
date = "2026-12-31T00:20Z"
topics = ["organizing", "labor", "county"]
status = "accepted"
decided_by = "R261231-a-member-household-gives-up-to-three-hours"
issue = "PER-210"
open = ["whether the hours can be split between places"]
readings = []
changes = ["ADR363 R2: the hours a member household gives its fellow workers are the player's to set", "ADR363 R2.2: hours left over at a workplace can go to doors", "ADR441 C2: the 20 hours of common land are the most a household gives, and it weighs them", "ADR521: the first count takes the hours of members who are with the movement, not everybody's"]
sets = ["national-rebuilt pace.member_hours_most = 3"]
+++
# A member household gives up to three hours a turn, and weighs them

## Decision

R1. The organization sets how many hours each of its member households gives a turn, from 0 to `member_hours_most`. It
sets them at a meeting, beside whatever else it does that turn. They hold from that meeting on until it sets others. A
game opens at the hours its defines write (`member_contact_hours`, 1).

R2. These hours go where the members are sent: their own workplace, doors, a prison or a strike. A program has hours of
its own (R6).

R2.1 Once everybody at a workplace was talked with, its members have hours left over. They keep them, and the game says
how many there are. The organization can send them to doors in the home district with those hours, by the same order that
sets the hours. It is a choice, because City PD can see who stands at doors: the meeting's receipt names every crew that
gave hours, and a crew that keeps them isn't named (ADR363 R2.4, R261227-cadre-contact-privacy). A crew weighs the
hours it is asked for, also those it keeps, because any meeting can send it to doors with them. Only hours that were
given count for holding the county. Two played games showed why it matters: member households rose from 918 to 2,234 in
eight turns while their hours fell from 1,760 to 304 a turn.

R3. A household weighs its hours whenever it weighs its dues: when it is asked to join and at every meeting after. An
hour given costs it an hour of its own pay after tax. A year of what membership costs is thirteen turns of dues and of
hours. Someone out of work has no pay to weigh.

R4. The organizer and the cadre weigh nothing, as before (ADR503 R7). Someone learning to be cadre gives the hours their
training sets, so only their dues are weighed.

R5. For holding the county, a supporter's hours count if they are with the movement by the class rules. Those rules say
how many people of a household group are with it, not which. The group's members are taken for the first of them: where a
group has 100 member households and 25 people with the movement, a quarter of its members' hours count. The hours of the
organizer and the cadre all count. Everybody's hours count for everything else, surviving repression included.

R6. Common land and care take more hours than everybody is asked for: up to 20 a household. A crew sent to one takes on as
many of them as it still comes out ahead with, and weighs those. So a crew with one step asked for it gives 2 hours in
Wayne, one that won a raise of 10% gives 17, and one that won 20% gives all 20. No crew leaves over a program. For holding
the county a program's hours count up to `member_hours_most` a household and no further, or sending everyone to the land
would hold it with a seventh of the members.

R7. The hours are saved as a list with one row. A row can name a place, and none does today. When the hours can be split,
each place gets a row and the save keeps its form.

## Played

Three games from one start, 68 turns, 15 past the last region leaving: an hour a household with leftover hours kept, up
to three with them kept, and up to three with them given at doors. At turn 68 the third had 15,859 member households, which gave 47,578
hours, a ninth of the 435,000 the city could pay its police for that turn. 826 of them counted for holding the county, because 291 people of their groups
were with the movement. Everyone who joins at work and still has something to lose stays outside that count.

## Not chosen

- Weighing the hours at a flat price. The pay of an hour is already in the game for every household.
- A second number for how much a household can stand. What it gets from the organization already says that.
- Counting a won raise as being with the movement. The class rules put it on the order's side (R261217-trade-union-strikes-win-and-that-is-the-lesson).
