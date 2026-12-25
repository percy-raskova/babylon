+++
date = "2026-12-25T02:55Z"
topics = ["constitution", "governance"]
status = "accepted"
decided_by = "claude: the Director approved the removal of the old papers; where a clause of them is read from now on is upkeep, and no rule changes"
issue = ""
open = []
readings = []
+++
# Clauses of the old Constitution keep a home when the old papers go

ADR221 maps each clause of the Constitution's version 3.2 to the file that carries it now. Some of
those files are old papers of the Python engine, and they leave the tree. This record gives each such
clause its next home. It changes no rule of the game. Where a row of ADR221 names other files too, those
files stay its home, and only the paper that left drops out.

The words of version 3.2 stay readable in blob `e905e90d66bddc6e4eca36a3896428f5ce63de5b`, and every paper
that left stays readable in commit `0a079d3df`.

| Clause | What it says | The paper that leaves | Its home now |
| --- | --- | --- | --- |
| I.5 | Department III, the work of keeping people alive, is in the model | `ai/shadow-labor-spec.yaml`, `docs/reference/tensor.rst` | R261218-department-three-is-babylons-own |
| I.15 | A tie between two groups changes only in permitted steps | `docs/reference/dialectical-field-topology.rst`, `specs/002-dialectical-field-topology/` | `docs/gameplay/waiting/ideology-and-ties/tie-changes.md`, until the work on ties builds it |
| II.2 | Store what is primary and work out the rest | `ai/architecture.yaml`, `docs/reference/data-models.rst` | R261212-it-is-a-video-game-store-no-more, and ADR289 for the store |
| II.11, amendment F | Each part owns its tables, and others read through declared views | `docs/reference/projection-registry.rst`, `ai/architecture.yaml` | ADR220 and ADR289: Rust owns the three schemas |
| II.12 | One library makes the graph and another does the matrix work | `ai/graph-abstraction-spec.yaml`, `docs/reference/tensor-hierarchy.rst` | ADR193 for the graph. The part on a matrix library retires, because no crate uses one |
| VII.2, VII.6, VII.7, VII.9 | A colour means one thing everywhere, differences stay small, each typeface has one job | `docs/reference/design-system.rst` | ADR350 and `rust/crates/babylon-interface/tokens.json` |
| VIII.10 | The disabled, queer, undocumented and imprisoned communities have no oppressor community across from them, unlike an oppressed nation and the settlers | `docs/reference/community-system.rst` | This row, until a rule of the game carries it |
| IV, IV.1, amendments E and R | Detroit and Windsor are a proving ground, and the country is the scale | `specs/063-vol-ii-circulation/spec.md` | `NORTH_STAR.md` |
| Amendments J and O | Goods move over real roads, rails and ships that wear and get repaired | `specs/108-transport-substrate/spec.md` | ADR260, ADR405 and ADR470 for the ways. Wear and repair of a way wait for the living map, with the spec in commit `0a079d3df` |
| Amendment M | A palette that nobody ratified | `specs/090-cold-collapse/article-vii-amendment.md` | None. ADR221 had already retired it |

The papers leave in several steps. A row holds from the day its paper is gone, and until then ADR221 stands
as it is.

The Director approved the removal of the old papers on 25 December 2026. She has not ruled on this table row
by row.
