+++
date = "2026-12-25T11:00Z"
topics = ["old-version", "tests"]
status = "accepted"
decided_by = "claude: she agreed that Michigan's step leaves once a run of the real game takes its place; which files leave with it is upkeep"
issue = "PER-353"
replaces = []
changes = ["ADR251 R8: no check compares Michigan's deliveries any more; Michigan itself stays playable until after 0.6.0"]
open = []
readings = []
+++
# A run of the real game takes the place of Michigan's comparison

Every change to the code played four small games of Michigan and compared them with a recording: goods that
come on time or late, with an opening stock or without one. The recording said what had happened, not what
should. The Director agreed on 25 December 2026 ("Yes, all three parts") that this step leaves once runs of
the real game are on every change.

| What the step looked at | What looks at it now |
| --- | --- |
| The run closes, period after period | Six turns of the shipped game: `the_game_reads_its_relations_into_the_class_hypergraph` |
| No goods lost, on the road or in stock | The same six turns, added up by `tests/support/game_books.rs`, and the tests of `babylon-material-circuit` |
| Late goods start work late; a stock covers the wait | The tests of `babylon-material-circuit`: `delivered_inputs_feed_the_following_period_not_the_arrival_period`, `final_arrival_can_form_and_execute_following_period_production` |
| People at work and people waiting add up | The tests of that crate's staffing rule, `src/staffing/tests.rs` |

With every trip made one period longer, 39 of that crate's tests fail. With one unit lost at each arrival,
22 fail. With one waiting person lost from each pool, 15 fail.

Read what left in commit `0a079d3df`: `rust/crates/babylon-persistence/examples/michigan_experiment.rs` and
its folder, `tools/devtools/causal_report.py`, `tests/unit/tools/test_causal_report.py` and
`tests/baselines/michigan_causal.json`.
