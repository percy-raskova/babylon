//! `bsl-fuel-report` — Task W3 (BSL Hygiene Knock-out train): the fuel-bound
//! report mode. Prints, for every rule in its explicitly listed content sets,
//! `rule-id declared=<n> computed=<m> headroom=<n-m>` — the same numbers
//! `bound_checker::check_rule` already computes on a successful load
//! (`bound_checker.rs:757-769`, `LoadedRule::{declared_fuel, static_bound}`),
//! surfaced without the "red-run ritual" (temporarily lowering a rule's
//! `:fuel` until `E-LOAD-040` fires, just to read its error message's
//! `computed_bound`/`declared_budget` fields).
//!
//! This is a REPORT, not a gate: it runs no tick, calls no second
//! reader/parser (`babylon_tick::fuel_bound_report` is a thin wrapper over
//! `prepare_rules`, the identical seam `run_once` uses), and changes no
//! load behavior. Exit is non-zero ONLY when a rule's declared budget is
//! under its computed bound — a condition `E-LOAD-040` already refuses at
//! load, so in practice this branch is unreachable for any content set
//! that made it into a printed row at all (a `check_rule` failure there
//! surfaces as this binary's `Err` branch instead, before any row for that
//! content set exists) — see [`babylon_tick::any_over_budget`]'s own doc
//! for the same documented redundancy on the library side.
//!
//! **Content-set enumeration.** This report uses an explicit subset of
//! solo and combined loads. The canonical `content/content-sets.toml`
//! manifest includes additional scenarios and combinations; this binary
//! does not enumerate that manifest. Its output describes the listed loads,
//! not complete corpus fuel coverage.
//!
//! **Bounds are per scenario, not per rule.** The three `(fold sum (nodes
//! NodeType/SOCIAL_CLASS) …)` bindings of `control-ratio/c02-publish-census`
//! scale its computed bound with the declared `SOCIAL_CLASS` ceiling, which
//! differs between its solo world (six classes) and the co-load world (five).
//! So a rule prints once for each content set it loads in, `SOLO_PACKS` and
//! `CO_LOADS`, each time with that set's own ceilings. Two rows with one rule
//! id and different computed bounds are the correct output.
//!
//! **Enumeration sentinel (Medium finding #2):**
//! `tests::solo_packs_names_match_the_content_rules_directory_exactly`
//! checks that the hand-maintained `SOLO_PACKS` names cover the rule-file
//! directory. It catches a missing pack, but does not prove coverage of
//! every scenario or combination in `content-sets.toml`.

use std::process::ExitCode;

/// (pack name, scenario source, rule source) — the SAME scenario each pack's own dedicated conformance test loads it
/// against (see this file's module doc for the citations backing each
/// pairing). `name` doubles as the expected `content/rules/<name>.bsl`
/// file stem the enumeration sentinel test cross-checks — keep it exactly
/// equal to the file's own stem, or that test fails.
const SOLO_PACKS: &[(&str, &str, &str)] = &[
    (
        "decomposition",
        include_str!("../../content/scenarios/decomposition-conformance.bscn"),
        include_str!("../../content/rules/decomposition.bsl"),
    ),
    (
        "control-ratio",
        include_str!("../../content/scenarios/control-ratio-conformance.bscn"),
        include_str!("../../content/rules/control-ratio.bsl"),
    ),
    (
        "dispossession",
        include_str!("../../content/scenarios/dispossession-conformance.bscn"),
        include_str!("../../content/rules/dispossession.bsl"),
    ),
    (
        "metabolism",
        include_str!("../../content/scenarios/metabolism-conformance.bscn"),
        include_str!("../../content/rules/metabolism.bsl"),
    ),
    (
        // ImperialRent BSL port train (Task 1, plan
        // `docs/superpowers/plans/2026-08-18-imperialrent-port.md`) — the
        // pack's own conformance test loads it solo against this scenario
        // (`imperial_rent_conformance.rs`'s SCENARIO/RULE pair).
        "imperial-rent",
        include_str!("../../content/scenarios/imperial-rent-conformance.bscn"),
        include_str!("../../content/rules/imperial-rent.bsl"),
    ),
    (
        // #491 T5+T6 (the rung-ladder train): the pack's conformance test
        // loads it solo, no prelude (`vitality_attrition_conformance.rs`'s
        // `run_once(SCENARIO, RULE)`).
        "vitality-attrition",
        include_str!("../../content/scenarios/vitality-attrition-conformance.bscn"),
        include_str!("../../content/rules/vitality-attrition.bsl"),
    ),
];

/// The one multi-file co-load that a committed test loads. Its `name` is a
/// pack pair, not a file stem, so the enumeration sentinel below does not
/// read it.
const CO_LOADS: &[(&str, &str, &str)] = &[(
    "decomposition+control-ratio",
    include_str!("../../content/scenarios/carceral-arc-conformance.bscn"),
    concat!(
        include_str!("../../content/rules/decomposition.bsl"),
        "\n",
        include_str!("../../content/rules/control-ratio.bsl"),
    ),
)];

fn main() -> ExitCode {
    let mut rows = Vec::new();
    for (pack, scenario, rule) in SOLO_PACKS.iter().chain(CO_LOADS) {
        match babylon_tick::fuel_bound_report(scenario, None, rule) {
            Ok(pack_rows) => rows.extend(pack_rows),
            Err(e) => {
                eprintln!("bsl-fuel-report: {pack}: {e}");
                return ExitCode::from(2);
            }
        }
    }
    // Global presentation sort by rule-ID bytes. Each pack's rows arrive in
    // executable phase order from `prepare_rules`; this report deliberately
    // re-sorts the WHOLE inventory so its output stays independent of the
    // table's declared order, which
    // (like any content ordering, §2.2) carries no semantics. `sort_by` is
    // STABLE, so when a rule-id repeats across a solo row and a co-load
    // row (see the module doc), the two keep their relative iteration
    // order (`SOLO_PACKS` then `CO_LOADS`) rather than swapping
    // unpredictably run to run.
    rows.sort_by(|a, b| a.rule_id.as_bytes().cmp(b.rule_id.as_bytes()));

    for row in &rows {
        println!("{row}");
    }

    if babylon_tick::any_over_budget(&rows) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::SOLO_PACKS;
    use std::path::Path;

    /// Fix round 1 (`task-w3-review.md`, Medium finding #2): `SOLO_PACKS`
    /// is hand-maintained with no prior link to the real filesystem, so a
    /// 14th landed `content/rules/*.bsl` pack this table forgot to add
    /// would silently under-report — `bsl-fuel-report` keeps exiting 0,
    /// printing only the packs it already knows about. This reads the
    /// real directory listing (sorted, byte order — same convention
    /// `bsl-lint`'s own directory walks use) and fails loudly, naming
    /// exactly what drifted, the moment the table and the filesystem
    /// disagree.
    #[test]
    fn solo_packs_names_match_the_content_rules_directory_exactly() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/content/rules");
        let mut on_disk: Vec<String> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("cannot read {dir}: {e}"))
            .map(|entry| {
                entry
                    .expect("directory entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|name| {
                Path::new(name)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("bsl"))
            })
            .collect();
        on_disk.sort();

        let mut in_table: Vec<String> = SOLO_PACKS
            .iter()
            .map(|(name, ..)| format!("{name}.bsl"))
            .collect();
        in_table.sort();

        assert_eq!(
            in_table, on_disk,
            "SOLO_PACKS (bsl_fuel_report.rs) has drifted from content/rules/*.bsl — add \
             (or remove) a row so bsl-fuel-report covers every landed pack, then re-run \
             this test (task-w3-review.md fix round 1, Medium finding #2)"
        );
    }
}
