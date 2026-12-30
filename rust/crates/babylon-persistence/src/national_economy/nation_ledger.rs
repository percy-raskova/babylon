//! A second count of Wayne's nations, for the tests alone (ADR480 N1 to N3).
//! It reads the game's own `[nations]` table and follows the people by a path of its own, so that what the live graph
//! holds can be checked against a ledger that shares none of its code.

mod living;
mod membership;
mod policy;
mod records;
mod replay;
mod tests;
use living::WayneNationLedger;
use membership::{NationCountError, WayneNationCounts, WayneNationShares};
use policy::{GroupShares, NationPolicyError, WayneNationPolicy, GROUPS};
