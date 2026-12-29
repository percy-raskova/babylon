+++
date = "2026-12-25T14:02Z"
topics = ["ci", "governance"]
how = "typed"
asked = "1467's rule: should only new security alerts stop a merge, or any open one? I'd pick only new ones."
said = ["New only"]
where = "Director, conversation with Claude, 14:02Z"
answers = ["D261225-scan-reads-pull-request-before-merge Q1: rule 2, only a new alert stops a merge"]
changes = ["ADR230: an alert that is open on dev no longer blocks a merge into dev", "ADR241: the zero floor of alerts gives way to the pull request's own scan"]
+++
# Only a new security alert stops a merge

A merge into `dev` waits for the scan of its own pull request, and the check `New Security Alerts` must pass. An
old alert that is still open on `dev` stops nothing.

## Claude's reading

The rule for `main` stays as it was: no open alert there. Each merge into `dev` still needs her approval of the
pull request by its number, as it has since 24 December 2026; this answer changes nothing about that.
