# Wayne County replay inputs and jobs, December 29, 2026

The main campaign branch is `codex/PER-425-wayne-resume`. This report records
two earlier builds on that branch. Use the commit in each row to reproduce
that run. Both campaigns use seed 319 and the trade union line.

| Input | Commit | Session | What to check |
| --- | --- | --- | --- |
| [Food](wayne-tick-read.jsonl) | `ad0b80549436326b523a2d430ad71e0030888f2f` | `adjusted/tick-read` | 53 turns. At the organizer's own workplace, employment fell from 7,081 on turn 38 to 3,834 on 39 and zero on 40. It stayed at zero through 53. |
| [Election](wayne-election.jsonl) | `e7deddb41302166dfadf8ebf5cf839558a179f26` | `adjusted/tick-third` | 58 turns. The organization won its first seat, then lost its relief motion 1–14. The runtime recovered the view after the turn 57 message exceeded 1 MiB. |

The files keep the fields that the respective Rust replay readers use.
These include the commands, expected admissions, action bytes, complete
turn identities, checkpoints and order waiting at turn 52. The election
file also keeps the checkpoint walkouts. Both records include a final reopen.
The original playthroughs used PostgreSQL. These inputs let the engine replay
orders from founding in memory. They omit the database and most screen data.
They cannot establish whether the window, the installer or a fresh database
restart works.

## Reproduce a run

From this report directory, check the files and save its absolute path.

```sh
sha256sum -c SHA256SUMS
records="$PWD"
```

Use a clean, separate checkout of the indicated commit for each command.
Keep the report directory available. Run from the checkout root with the
repository's pinned toolchain. Run the two jobs sequentially.

For the election, the original full record replayed through all 58 turns.
The smaller file preserves the same fields used by the replay. Check the new
run for a match at every turn.

```sh
test "$(git rev-parse HEAD)" = e7deddb41302166dfadf8ebf5cf839558a179f26 &&
(cd rust && BABYLON_PLAYTHROUGH_REPLAY="$records/wayne-election.jsonl" \
  mise exec -- cargo test --locked --release -p babylon-persistence --lib -- \
  material_runtime::wayne_replay_tests::recorded_wayne_commands_replay_from_founding \
  --exact --ignored --nocapture --test-threads=1)
```

For Food, the [diagnostic patch](food-trace.patch) adds an ignored test
on the historical build. It reads money, wages, staffing, production,
stocks, orders, debts and hiring limits at each close. It also records
Kalawao's sites and household consumption. The original diagnostic run
was interrupted by a reboot. The cause of the job loss remains open.
Keep this experiment separate from the current campaign code.

```sh
test "$(git rev-parse HEAD)" = ad0b80549436326b523a2d430ad71e0030888f2f &&
git apply --check "$records/food-trace.patch" &&
git apply "$records/food-trace.patch" &&
(cd rust && BABYLON_PLAYTHROUGH_REPLAY="$records/wayne-tick-read.jsonl" \
  mise exec -- cargo test --locked --release -p babylon-persistence --lib -- \
  material_runtime::food_trace_tests::recorded_wayne_commands_replay_from_founding \
  --exact --ignored --nocapture --test-threads=1)
```

Read the `DETAIL` lines around turns 38–40 and through turn 53. Compare
employment at the close with `organizing_food` in [employment.csv](employment.csv)
for `tick-read` and `surveys`. Check payroll holds, available inputs, rejected
orders, bills and later restart decisions before assigning a cause. Neither
strike targeted Food. In the matched Hold campaign, Food employed 7,059
on turn 40 and 5,932 on turn 52.

## Matched controls at ad0b80549

[Summary](summary.csv) compares the three organizing campaigns
(`newcomer`) with the ten 53-turn controls. [Employment](employment.csv)
pairs each control with the organizing run of the same opening.
[Pacing](pacing.json) records the separate employment loss and recovery tests.
The three ordinary Hold runs used survey hours. They reproduced all 18
departure dates and causes. All met the loss limits. Each missed the 25%
recovery requirement through turn 52.

| Opening | First departure | All six left by | Best national recovery |
| --- | ---: | ---: | ---: |
| national-tick | 28 | 33 | 7.00% |
| tick-read | 31 | 34 | 24.93% |
| tick-third | 24 | 29 | 15.67% |

The first region to leave was India each time. The closest recovery fell
short by 1,475 jobs. The other controls changed one input at a time.
`fallback` used the fixed household hours allowance, `twelve` started with
12 members per million, and `even` used average pay at each workplace.
These comparisons predate the later grant and election changes.
