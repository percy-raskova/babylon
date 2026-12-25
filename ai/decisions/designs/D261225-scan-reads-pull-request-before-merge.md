+++
date = "2026-12-25T12:30Z"
topics = ["ci", "governance"]
status = "accepted"
decided_by = "claude: when the scan runs is upkeep; which alert stops a merge is the Director's to rule"
issue = "PER-353"
replaces = []
changes = ["ADR181 R5: the scan reads a pull request into dev again, before it goes in"]
open = ["May a pull request go in while an old security alert is open? governance.md says no and AGENTS.md says yes. Rule 1: no merge while an alert is open on dev. Rule 2, Claude's pick: a merge goes by its own scan, and an old alert stops nothing."]
readings = []
+++
# The security scan reads a pull request before it goes in

GitHub's code scan ran on `dev` only after a merge, so nobody could know beforehand whether a change brought an
alert. From now on it also reads every pull request into `dev`, as it already did for `main`.

- **What fails.** The check `New Security Alerts` fails when an alert is open on the pull request and not open on
  its target branch. It names the file, the line and the alert's page. An alert that somebody dismissed on GitHub
  stays dismissed.
- **What stays.** The run after each merge, the weekly run, and the files it skips: the tests of the Rust code.
- **What it costs.** The four languages run side by side, beside CI. Rust takes 16 to 18 minutes and the others two
  at most, so a round of 40 to 46 minutes does not get longer. It uses five more machines.
- **What it does not do.** It changes no setting of the repository. GitHub itself requires `CI Gate` alone;
  `tools/pr_merge.py` and whoever merges look at every check, this one included.
