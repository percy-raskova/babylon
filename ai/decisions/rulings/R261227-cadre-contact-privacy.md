+++
date = "2026-12-27T10:40Z"
topics = ["police", "organizing", "organizations"]
how = "picked"
said = ["Keep internal work private. Name the member only for public contacts."]
asked = "The Wayne test found a conflict in the design notes. Should City PD be able to identify a cadre member from a meeting when that member only did two hours of internal work and made no public contacts? ADR363 and ADR503 support the current contact rule. ADR505 says both shifts should name the member once."
where = "Director, Babylon Duet completion conversation with Codex, 27 December 2026"
+++
# Internal work stays private at a meeting

The meeting names a member for public contacts only. Internal work stays private.

## What City PD can see

A cadre member who spends two hours on internal work makes no public contact.
Even if other members make contacts that turn, their public record does not name
this member. If the same member spends another 158 hours meeting people, the
record names them once.

This ruling settles the two-hour example in the consequences of ADR505.
ADR363 R2.4 governs public contacts. ADR503 R4 covers internal assignments.
