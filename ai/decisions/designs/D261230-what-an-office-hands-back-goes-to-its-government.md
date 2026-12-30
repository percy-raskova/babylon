+++
date = "2026-12-30T00:25Z"
topics = ["public-money", "county"]
status = "accepted"
decided_by = "R261225-police-cuts-and-unused-grants"
issue = "PER-425"
open = []
readings = ["The ruling returns what a state or federal office can't use. That is two sums: the part of its grant it never needed, which stays in the place's account and which grant_returns.rs already sends back out of what that account has left; and the part it was handed and couldn't use, which it pays out of its own cash. The ruling's limit, only what the paying account can cover, bounds the first. No obligation or debt of the place stands behind the second."]
changes = ["ADR381"]
+++
# What a federal or state office hands back goes to its government

A public workplace hands what its grant leaves over to its public owner, as its payout (ADR381). The owner was always
the public account of its place, so a city kept the federal and state money that its offices couldn't use.

## Decision

In a scenario with a national fund, a public office at home hands back:

R1. to the national fund, when it is a federal office;

R2. to the public accounts of its state, by the people each serves, when it is a state office. No state has an account
of its own in the game yet, and a state's money is its people's taxes. When states get accounts, it goes there;

R3. to its place, when it is a local office, as before.

No money is made or lost: only who is paid changes. Offices abroad and in the dependencies stay as they were.

## Beside the grants that are never handed over

The two don't overlap. `grant_returns.rs` sends back what an office's row offered above its need. This sends back what
the office was paid and didn't spend. In two played games the first came to $19 to 29 billion a turn, and the second to
$2 to 3 billion before the regions abroad left and $6 to 12 billion after.

## Sources

Federal awards: a recipient refunds what it was paid and is not authorized to keep (2 CFR 200.344). Michigan: an
unspent appropriation lapses to the fund it came from (MCL 18.1451).
