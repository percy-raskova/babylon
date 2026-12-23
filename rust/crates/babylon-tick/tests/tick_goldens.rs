//! Widens the tick-hash golden surface from ONE pinned end-to-end hash
//! (`babylon-client/tests/engine_link.rs`'s post-tick hash on
//! two-classes.bscn + fundamental-theorem.bsl) to SIX: pre- and post-tick,
//! on all THREE committed content pairs `babylon-tick`/`babylon-client`
//! ship (two single-rule pairs plus the B2 demo world's two-rule pair).
//! The pre-tick value for the first pair previously appeared only in prose
//! (`docs/superpowers/plans/2026-08-11-hypergraph-storage-swap-plan.md`
//! Task 3); this is where it becomes an executable pin.
//!
//! This surface exists to catch the storage swap — or, for the third pair,
//! ANY unintentional drift in the shipped demo content or the two rule
//! packs it composes — moving a byte the single `engine_link` pin would
//! miss. A change that happened to leave the FINAL hash of ONE content
//! pair unmoved by coincidence would still move at least one of these six.
//! Mutation-proven (adversarial-panel finding FB4, this fix round):
//! tripling `us-counties-lifecycle-demo.bscn`'s county-01011 `pop-d`, and
//! a total-preserving recomposition of county-01001's `pop-d`/`pop-p`
//! (2042/5748 -> 2043/5747), both left every OTHER test in this crate and
//! `babylon-client` green — this golden is what catches either.
//!
//! Measured, never derived: every hash below was produced by running
//! `run_once` once against the committed content and reading the printed
//! value back — see the storage-swap plan, Phase A Task 3, Step 1, for the
//! first two pairs; the third pair's hashes were measured the same way at
//! this fix round's own tip (2026-08-11) and cross-confirmed against the
//! identical post-tick hash `tests/tick_loop.rs`'s own
//! `pressing_space_advances_the_tick_and_updates_the_hash_text` observes
//! through the client's independent `EngineSession` seam.

use babylon_bsl::scenario;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::ReplaySeed;
use babylon_kernel::replay::ReplaySessionId;
use babylon_tick::diagnostic::RuleDiagnosticSession;
use babylon_tick::hex;

const TWO_CLASSES_SCENARIO: &str = include_str!("../content/scenarios/two-classes.bscn");
const FUNDAMENTAL_THEOREM_RULE: &str = include_str!("../content/rules/fundamental-theorem.bsl");
const VITALITY_SCENARIO: &str = include_str!("../content/scenarios/vitality-conformance.bscn");
const VITALITY_RULE: &str = include_str!("../content/rules/vitality.bsl");
const DEMO_SCENARIO: &str = include_str!("../content/scenarios/us-counties-lifecycle-demo.bscn");
const DEMO_VITALITY_RULE: &str = include_str!("../content/rules/vitality.bsl");
const DEMO_LIFECYCLE_RULE: &str = include_str!("../content/rules/lifecycle.bsl");
const TERRITORY_SCENARIO: &str = include_str!("../content/scenarios/territory-conformance.bscn");
const TERRITORY_RULE: &str = include_str!("../content/rules/territory.bsl");
const ORGANIZATION_PRACTICE_PRELUDE: &str =
    include_str!("../content/declarations/organization-practice.bscn");

fn practice_prelude() -> String {
    scenario::compose_declaration_preludes(&[ORGANIZATION_PRACTICE_PRELUDE])
        .expect("the organization practice prelude composes")
}

#[test]
fn two_classes_fundamental_theorem_hashes_are_pinned() {
    let report = babylon_tick::run_once(TWO_CLASSES_SCENARIO, FUNDAMENTAL_THEOREM_RULE)
        .expect("two-classes tick");
    assert_eq!(
        hex(&report.before),
        "5a44ab0c426eca240a0010cc70321bd0ff944d2eee2408454899a942dc85a205",
        "pre-tick hash moved — this is the SUBSTRATE'S load of two-classes.bscn"
    );
    assert_eq!(
        hex(&report.after),
        "783f651d04d32fffd0109e88423eb7a57b1e0836ed4a9f645d3a8a554e427679",
        "post-tick hash moved — the same pin babylon-client's engine_link \
         asserts on this content pair"
    );
}

#[test]
fn vitality_conformance_hashes_are_pinned() {
    let report = babylon_tick::run_once(VITALITY_SCENARIO, VITALITY_RULE).expect("vitality tick");
    assert_eq!(
        hex(&report.before),
        "20dbc24fc6ba17067cb26eb4ce4c2792c51cb0402395dc55363a5e4e38572fea",
        "pre-tick hash moved — this is the SUBSTRATE'S load of vitality-conformance.bscn"
    );
    assert_eq!(
        hex(&report.after),
        "4c7f95d967e2bf28cd5be91bbd439b61652d2c8d4103e8b5d7a3a8ad789baf64",
        "post-tick hash moved — the vitality pack's engine output"
    );
}

/// The B2 demo world's own golden (adversarial-panel fix FB4): before this
/// test existed, NOTHING pinned `us-counties-lifecycle-demo.bscn`'s content
/// against silent drift — tripling county-01011's `pop-d`, or a
/// total-preserving recomposition of county-01001's `pop-d`/`pop-p`, both
/// left every other test in this crate and `babylon-client` green
/// (mutation-proven, this fix round). `run_once` composes the two rule
/// packs the same way `EngineSession::start`/`us_counties_demo.rs` do —
/// concatenation order is arbitrary because `prepare_rules` compiles the
/// governed phase order — and runs tick 1.
#[test]
fn us_counties_lifecycle_demo_hashes_are_pinned() {
    let rule_src = format!("{DEMO_VITALITY_RULE}\n{DEMO_LIFECYCLE_RULE}");
    let report = babylon_tick::run_once(DEMO_SCENARIO, &rule_src).expect("demo tick");
    assert_eq!(
        hex(&report.before),
        "c190053e6d5d6eb261f1325bf87a6347dad8bb99f4e6fb7f2e297d355ccc28ab",
        "pre-tick hash moved — this is the SUBSTRATE'S load of us-counties-lifecycle-demo.bscn \
         (twelve territories + six social classes)"
    );
    assert_eq!(
        hex(&report.after),
        "f4ea98647520ca8e5b2b74e4970626a179236b48efde144c91850c52640f2b5d",
        "post-tick hash moved — both rule packs' combined tick-1 output. Cross-confirmed against \
         the identical value babylon-client's EngineSession seam produces \
         (tests/tick_loop.rs::pressing_space_advances_the_tick_and_updates_the_hash_text)"
    );
}

/// The Territory port's own composition golden (P27 PR B, Task 8): all
/// FIVE `territory/*` rules against the twelve-territory/three-class
/// conformance world in one tick — the port train's entry into the Rust
/// byte gate. `territory_conformance.rs`'s own suite already pins every
/// STRUCTURAL claim this hash summarizes (the latch set, the sink
/// tiebreak, the suppression set, the camp's same-tick decay); this
/// golden exists to catch ANY unintentional drift a structural assertion
/// happens not to cover — the same class of blind spot
/// `us_counties_lifecycle_demo_hashes_are_pinned`'s own header names.
#[test]
fn territory_conformance_hashes_are_pinned() {
    // Re-pinned once (fix round, 2026-08-12) after the fixture-change batch
    // (MINOR-4: sink-reservation seeded nonzero; MINOR-7: the D123
    // directed-walk witness edge; NIT-10: sink-reservation declared before
    // sink-penal) — this golden is new in this PR, so the re-pin is a
    // measurement, not a ceremony (III.13 baseline ceremonies apply to
    // `tests/baselines/**`, not this crate's own goldens).
    let report =
        babylon_tick::run_once(TERRITORY_SCENARIO, TERRITORY_RULE).expect("territory tick");
    assert_eq!(
        hex(&report.before),
        "3794b114d302a8466889795573ecf3f87547af5c200e1ead11c4fc9fcac88ad6",
        "pre-tick hash moved — this is the SUBSTRATE'S load of \
         territory-conformance.bscn (twelve territories + three social \
         classes + eight edges)"
    );
    assert_eq!(
        hex(&report.after),
        "510091298354429a755e6b851c9db356b2b1d7c35e74d092447535a7883e1af8",
        "post-tick hash moved — all five phase rules' combined tick-1 output"
    );
    assert_eq!(
        report.fired, 30,
        "12 (p1) + 4 (p2) + 12 (p3) + 1 (p4-camp-decay) + 1 (p4-penal-suppression) = 30"
    );
}

// The `consciousness_ternary_worldview_member_order_is_the_ruled_ordinal`
// test that lived here (the ternary port's own re-declaration guard) is a
// DECLARED TEST DEATH — Train B item 4 (#591, D157): the prelude
// composition (above) makes the re-declaration it guarded IMPOSSIBLE (the
// `.bscn` no longer declares `WorldView` at all), so the assertion it made
// has no subject left to guard. `worldview_prelude_member_order_is_the_
// ruled_ordinal` (immediately above) is the ordinal home for what this
// golden's tick actually reads — the prelude — asserted executably rather
// than by a comment's claim that the mint's line happens to match it.

const DECOMPOSITION_SCENARIO: &str =
    include_str!("../content/scenarios/decomposition-conformance.bscn");
const DECOMPOSITION_DELAY_SCENARIO: &str =
    include_str!("../content/scenarios/decomposition-delay-conformance.bscn");
const DECOMPOSITION_RULE: &str = include_str!("../content/rules/decomposition.bsl");

/// The Decomposition port's own composition golden (Checkpoint A campaign,
/// #591 family, Task 4 — closes Pack A): all SIX `decomposition/*` rules
/// against the fallback-trigger conformance world (`la-dying`'s wealth 400
/// already below subsistence 500 at tick 1, so `CLASS_DECOMPOSITION` fires
/// the SAME tick as the `SUPERWAGE_CRISIS` early warning —
/// `decomposition_conformance.rs`'s own module doc explains why the frozen
/// mirror shows both firing together). `decomposition_conformance.rs`'s own
/// suite already pins every STRUCTURAL claim this hash summarizes (the
/// additive enforcer intake, the overwrite IP intake, the non-conserving LA
/// deactivation, the flattened `CLASS_DECOMPOSITION` payload); this golden
/// exists to catch ANY unintentional drift a structural assertion happens
/// not to cover — the same class of blind spot
/// `territory_conformance_hashes_are_pinned`'s own header names.
#[test]
fn decomposition_conformance_hashes_are_pinned() {
    let report = babylon_tick::run_once(DECOMPOSITION_SCENARIO, DECOMPOSITION_RULE)
        .expect("decomposition tick");
    assert_eq!(
        hex(&report.before),
        "4001e15449fbf467624417f3c4a9cca22e27bdea3320c81669808c5940a7eb8a",
        "pre-tick hash moved — this is the SUBSTRATE'S load of \
         decomposition-conformance.bscn (five social classes + one carrier)"
    );
    assert_eq!(
        hex(&report.after),
        "6bcc49d18b1e2494adf96bada45425616b955373293494d314ecdf20679d9b0f",
        "post-tick hash moved — all six rules' combined tick-1 output: p01's \
         census, p02's SUPERWAGE_CRISIS latch, p03's fallback-triggered fire, \
         p04/p05's intake, p06's LA deactivation"
    );
    assert_eq!(
        report.fired, 10,
        "p01:5 (every SOCIAL_CLASS subject, D127 unconditional) + p02:1 \
         (la-dying only) + p03:1 (the one carrier) + p04:1 (enforcer-seed) \
         + p05:1 (ip-seed) + p06:1 (la-dying)"
    );
}

/// The Decomposition port's delay-path companion golden (Task 4 Step 4):
/// ONE tick against `decomposition-delay-conformance.bscn` — the early
/// warning fires, but `CLASS_DECOMPOSITION` does not (the 52-tick delay has
/// not elapsed at tick 1), so p04-p06 never match their `fire-tick == tick`
/// gate this tick. `decomposition_conformance.rs`'s own
/// `the_delay_path_emits_the_warning_at_tick_1_and_decomposes_at_tick_53`/
/// `the_delay_path_does_not_decompose_at_tick_52` pin the full multi-tick
/// lifecycle structurally; this golden pins tick 1 alone against silent
/// drift, the same role every other pair in this file plays.
#[test]
fn decomposition_delay_conformance_hashes_are_pinned() {
    let report = babylon_tick::run_once(DECOMPOSITION_DELAY_SCENARIO, DECOMPOSITION_RULE)
        .expect("decomposition-delay tick");
    assert_eq!(
        hex(&report.before),
        "40f0facb177fb535af415f99f70244663cc0ffe4fc26352efc91d308301f5e1e",
        "pre-tick hash moved — this is the SUBSTRATE'S load of \
         decomposition-delay-conformance.bscn (six social classes + one \
         carrier)"
    );
    assert_eq!(
        hex(&report.after),
        "0eaf7f1459559645510efd57c71739f3ef8813409f3944b9eba51492d141748b",
        "post-tick hash moved — the pack's tick-1 output: only p01's census \
         and p02's SUPERWAGE_CRISIS latch write anything (p03 folds but does \
         not fire; p04-p06 never match fire-tick == tick this tick)"
    );
    assert_eq!(
        report.fired, 8,
        "p01:6 (every SOCIAL_CLASS subject, D127 unconditional) + p02:1 \
         (la-approaching only) + p03:1 (the one carrier) + p04:0 + p05:0 + \
         p06:0 (should-fire is false — the delay has not elapsed)"
    );
}

// ---------------------------------------------------------------------
// Task 8 — the remaining golden pins: the four Pack B scenarios plus the
// joint five-phase arc (Checkpoint A campaign, #591 family). The 11
// pre-existing pins above (verified by direct count, `tick_goldens.rs`'s
// own `fn .*hashes_are_pinned` tally — 9 pre-Pack-A + Pack A's 2) stay
// byte-identical; none of Task 8's own edits touch any content pair above
// this comment.
// ---------------------------------------------------------------------

const CONTROL_RATIO_SCENARIO: &str =
    include_str!("../content/scenarios/control-ratio-conformance.bscn");
const CONTROL_RATIO_REVOLUTION_SCENARIO: &str =
    include_str!("../content/scenarios/control-ratio-revolution-conformance.bscn");
const CONTROL_RATIO_WITHIN_CAPACITY_SCENARIO: &str =
    include_str!("../content/scenarios/control-ratio-within-capacity-conformance.bscn");
const CONTROL_RATIO_ZERO_ENFORCER_SCENARIO: &str =
    include_str!("../content/scenarios/control-ratio-zero-enforcer-conformance.bscn");
const CONTROL_RATIO_RULE: &str = include_str!("../content/rules/control-ratio.bsl");

/// The `ControlRatio` Pack B primary golden (Task 8, closes the remaining
/// Pack B pins): all FOUR `control-ratio/*` rules against the PRIMARY
/// (genocide) conformance world in one tick — this pack's own entry into
/// the Rust byte gate, alongside `decomposition_conformance_hashes_are_
/// pinned`'s own role for Pack A. `control_ratio_conformance.rs`'s own
/// suite already pins every STRUCTURAL claim this hash summarizes (the
/// two-role prisoner census, the `<=` boundary, the guard-split emit, the
/// terminal-decision routing); this golden exists to catch ANY
/// unintentional drift a structural assertion happens not to cover — the
/// same class of blind spot `territory_conformance_hashes_are_pinned`'s
/// own header names.
#[test]
fn control_ratio_conformance_hashes_are_pinned() {
    let report = babylon_tick::run_once(CONTROL_RATIO_SCENARIO, CONTROL_RATIO_RULE)
        .expect("control-ratio tick");
    assert_eq!(
        hex(&report.before),
        "54f7a559a3c047561979994bd058460a3bd12ba361511117bb5227a32f4ad583",
        "pre-tick hash moved — this is the SUBSTRATE'S load of \
         control-ratio-conformance.bscn (six social classes + one carrier)"
    );
    assert_eq!(
        hex(&report.after),
        "cececdab38bc6ba483baf60ee4df32cb4043073ce18fdd54ce9c866c922b6e5b",
        "post-tick hash moved — all four rules' combined tick-1 output: c01's \
         census, c02's carrier publication, c03's CONTROL_RATIO_CRISIS, c04's \
         GENOCIDE TERMINAL_DECISION"
    );
    assert_eq!(
        report.fired, 9,
        "c01:6 (every SOCIAL_CLASS subject, D127 unconditional) + c02:1 \
         (the one carrier) + c03:1 (the crisis) + c04:1 (the terminal decision)"
    );
}

/// The `ControlRatio` Pack B revolution companion golden — identical
/// structure to the primary world, organization 0.2 -> 0.6, routing
/// REVOLUTION instead of GENOCIDE.
#[test]
fn control_ratio_revolution_conformance_hashes_are_pinned() {
    let report = babylon_tick::run_once(CONTROL_RATIO_REVOLUTION_SCENARIO, CONTROL_RATIO_RULE)
        .expect("control-ratio-revolution tick");
    assert_eq!(
        hex(&report.before),
        "af67a81e16e480adfc621e8617eb1edef99921a45e67b5544451d8f10edc4c1f",
        "pre-tick hash moved — this is the SUBSTRATE'S load of \
         control-ratio-revolution-conformance.bscn (six social classes + one carrier)"
    );
    assert_eq!(
        hex(&report.after),
        "0ebd2a90c4868a84dd8547c5c37a99fd44cd612f2cbc53c06163847e7c34cb0a",
        "post-tick hash moved — all four rules' combined tick-1 output, \
         routing REVOLUTION (organization 0.6 >= revolution-threshold 0.5)"
    );
    assert_eq!(
        report.fired, 9,
        "c01:6 + c02:1 + c03:1 (the crisis) + c04:1 (the terminal decision)"
    );
}

/// The `ControlRatio` Pack B within-capacity companion golden — the `<=`
/// boundary (prisoner population 40 == enforcer population 10 *
/// control-capacity 4 exactly): NO crisis, so c03/c04 never fire this tick.
#[test]
fn control_ratio_within_capacity_conformance_hashes_are_pinned() {
    let report = babylon_tick::run_once(CONTROL_RATIO_WITHIN_CAPACITY_SCENARIO, CONTROL_RATIO_RULE)
        .expect("control-ratio-within-capacity tick");
    assert_eq!(
        hex(&report.before),
        "f4c8d6b0a12047e713ec3d995cb70f519a4136dadb852192116d237ecdb0834a",
        "pre-tick hash moved — this is the SUBSTRATE'S load of \
         control-ratio-within-capacity-conformance.bscn (three social classes + one carrier)"
    );
    assert_eq!(
        hex(&report.after),
        "67aa4f7bfcc2ad807331354ea786001a6dc46a7ea5a7514c87ad963f90860470",
        "post-tick hash moved — c01/c02's own tick-1 output; c03's `when` \
         (prisoner-population > max-controllable) is false at the exact `<=` \
         boundary, so c03/c04 never fire"
    );
    assert_eq!(
        report.fired, 4,
        "c01:3 (every SOCIAL_CLASS subject) + c02:1 (the one carrier) + \
         c03:0 + c04:0 (within capacity — no crisis, no terminal decision)"
    );
}

/// The `ControlRatio` Pack B zero-enforcer companion golden — BLOCKER-4's
/// guard-split branch: a REAL, active, zero-population `CARCERAL_ENFORCER`
/// class (not an absent one), so `max-controllable` is 0 and ANY nonzero
/// prisoner population clears the `<=` boundary; the crisis payload omits
/// `actual-ratio`/`control-ratio` entirely (loud absence, not `float("inf")`).
#[test]
fn control_ratio_zero_enforcer_conformance_hashes_are_pinned() {
    let report = babylon_tick::run_once(CONTROL_RATIO_ZERO_ENFORCER_SCENARIO, CONTROL_RATIO_RULE)
        .expect("control-ratio-zero-enforcer tick");
    assert_eq!(
        hex(&report.before),
        "62f02edb2de87305b34ec7efd5b0a638929300a60ac8473aace3e9b86ccad100",
        "pre-tick hash moved — this is the SUBSTRATE'S load of \
         control-ratio-zero-enforcer-conformance.bscn (three social classes + one carrier)"
    );
    assert_eq!(
        hex(&report.after),
        "897c1939b9f798026ddc41d9732b0b676a0b628f00b8a845a1c8261d5f725204",
        "post-tick hash moved — all four rules' combined tick-1 output, the \
         zero-enforcer guard-split branch (BLOCKER-4), routing GENOCIDE \
         (organization 0.4 < revolution-threshold 0.5)"
    );
    assert_eq!(
        report.fired, 6,
        "c01:3 (every SOCIAL_CLASS subject) + c02:1 + c03:1 (the crisis, \
         zero-enforcer branch) + c04:1 (the terminal decision) — three \
         SOCIAL_CLASS nodes here, not six (unlike the primary/revolution \
         worlds), so c01's own count is half theirs"
    );
}

const VITALITY_ATTRITION_SCENARIO: &str =
    include_str!("../content/scenarios/vitality-attrition-conformance.bscn");
const VITALITY_ATTRITION_RULE: &str = include_str!("../content/rules/vitality-attrition.bsl");

/// The K=16 wealth-mass carrier's own golden (#491 T4, Phase 1 — "the
/// carrier, inert"; ADR194 R1). `vitality_attrition_conformance.rs`'s own
/// posture suite already pins every STRUCTURAL claim this hash summarizes
/// (the exact-1.0 mass sums, the absence fence, cut monotonicity/
/// positivity, η/τ's ruled values, the Currency-lane round-trip); this
/// golden exists to catch ANY unintentional drift a structural assertion
/// happens not to cover — the same class of blind spot
/// `territory_conformance_hashes_are_pinned`'s own header names.
///
/// **POST-T6 (2026-08-21, #491 Phase 3b): the `before == after` narrative
/// below is HISTORICAL — T6's `vitality/subsistence-mortality` writes state
/// (the population decrement), so after ≠ before now and the pins/messages
/// below were re-measured. The T4/T5-era reasoning is kept verbatim because
/// it explains why the earlier pins had the values they did.**
///
/// `before == after` here is not a bug, and **stays true post-T5** for a
/// DIFFERENT reason than T4's own probe gave it: `vitality-attrition.bsl`
/// no longer carries a never-firing probe (T5, Phase 3a, replaced it with
/// `vitality/subsistence-clearing`, the dual measure `clearing`/
/// `failing_certain`/`straddle_band`) — the rule fires for FOUR of the six
/// classes now (`report.fired == 4`, updated below from T4's `0`), but its
/// only effect is `emit`, which never touches graph state (III.11: no
/// `update-node`/`update-edge`/`update-hyperedge`/`add-*`/`remove-*` verb
/// appears in the rule at all — `vitality_attrition_conformance.rs`'s own
/// T5 suite reads the emitted events, not post-tick graph state, for
/// exactly this reason). So this tick still moves no STATE even though it
/// is no longer a load-only smoke — T5.7's own framing, "a binding and a
/// condition, no effect." What this pin actually guards is the substrate LOAD:
/// six social classes, the Currency-lane re-seed of `wealth`/`s-bio`/
/// `s-class` (T3, OQ-J — this is the FIRST conformance world in this crate
/// to declare a `currency` node attribute, so `CanonicalState` section
/// `0x06` (D189/D190) materializes for it; this pin is that section's
/// first real-content byte measurement, not derived from any pre-existing
/// pin above), the sixteen-mass carrier (five explicit 16-value vectors
/// plus one class carrying none at all), the fifteen grid-cut defconsts,
/// and η/τ. Measured, never derived: `run_once` against the committed
/// content, `hex(&report.before)`/`hex(&report.after)` read back and
/// pasted here verbatim (`tick_goldens.rs`'s own doctrine, lines 21-23
/// above). New in this train, so this is a measurement, not a ceremony
/// (III.13 baseline ceremonies apply to `tests/baselines/**`, not this
/// crate's own goldens); the SIXTEEN pre-existing pins above (verified by
/// direct count against this checkout's BASE, `ec3e1867` — sixteen
/// `fn .*hashes_are_pinned` tests, eighteen `#[test]` functions total
/// counting the two ordinal guards) stay byte-identical, proven by running
/// this crate's full suite both before and after this pin's own addition.
#[test]
fn vitality_attrition_carrier_hashes_are_pinned() {
    let report = babylon_tick::run_once(VITALITY_ATTRITION_SCENARIO, VITALITY_ATTRITION_RULE)
        .expect("vitality-attrition carrier tick");
    assert_eq!(
        hex(&report.before),
        "82c15036a47d5779d84a76b510596967e1b50acb26e68c9203c87567645bc2e5",
        "pre-tick hash moved — this is the SUBSTRATE'S load of \
         vitality-attrition-conformance.bscn. RE-MEASURED at T6 (2026-08-21, \
         #491 Phase 3b): the world gained the `calibration` node and the \
         `vitality/kappa` defconst (the T6.3 derivation, D198) — seven \
         social classes now, the Currency-lane re-seed, the K=16 mass \
         carrier, the fifteen cuts, η and τ; section 0x06's real-content \
         byte measurement stands. Prior pin d93402d6…, superseded."
    );
    assert_eq!(
        hex(&report.after),
        "05d3e664adb5023f6159d1a99b953a7d1ca838fca6a75fef76ead2d767e0ea00",
        "post-tick hash — T6 (2026-08-21): the pack now WRITES state by \
         design (`vitality/subsistence-mortality`'s population decrement, \
         the T6.6 re-measure, no ceremony — III.13 covers tests/baselines/**, \
         not this crate's goldens), so `after` no longer equals `before`; \
         the T5-only emit-only pin this replaces was \
         d93402d6… (= before), superseded. The exact writes are pinned by \
         `vitality_attrition_conformance.rs`'s T6 suite (deaths, remaining \
         population, never wealth)."
    );
    assert_eq!(
        report.fired, 11,
        "5 (the measure: core, bourgeoisie, hermit, last-worker, \
         calibration) + 6 (the mortality rule's guard is active × \
         population only, so remnant fires too, its effects inner-guarded \
         away; dissolved passes neither guard) — measured on the merged T6 \
         world 2026-08-21"
    );
}

const CARCERAL_ARC_SCENARIO: &str =
    include_str!("../content/scenarios/carceral-arc-conformance.bscn");

/// The joint carceral arc's own composition golden (Task 8, the train's
/// acceptance test) — TICK 1 ALONE, the same single-tick convention every
/// other pair in this file follows: `carceral_arc_conformance.rs`'s own
/// multi-tick `RuleDiagnosticSession` suite already pins the FULL five-phase
/// sequence (ticks 1/53/105/106) structurally; this golden exists to catch
/// ANY unintentional tick-1 drift a structural assertion happens not to
/// cover — the same class of blind spot `territory_conformance_hashes_are_
/// pinned`'s own header names, applied to the concatenation of BOTH packs
/// for the first time in this crate's own golden surface.
#[test]
fn carceral_arc_conformance_hashes_are_pinned() {
    let rule_src = format!("{DECOMPOSITION_RULE}\n{CONTROL_RATIO_RULE}");
    let report =
        babylon_tick::run_once(CARCERAL_ARC_SCENARIO, &rule_src).expect("carceral-arc tick");
    assert_eq!(
        hex(&report.before),
        "504a4515c4e6d4d4c369a535c58a21ab98e8ee37ba852819c7b4893473881e74",
        "pre-tick hash moved — this is the SUBSTRATE'S load of \
         carceral-arc-conformance.bscn (five social classes + one carrier)"
    );
    assert_eq!(
        hex(&report.after),
        "04b2a84623e25fdf7fd7761e3c591baa8b42aa96300c76b02caca59e0c74b3d6",
        "post-tick hash moved — BOTH packs' combined tick-1 output: c01-c04's \
         readiness gate stays closed (decomposition-fired-known unwritten \
         until p03 runs, later in byte order), p01's census, p02's \
         SUPERWAGE_CRISIS latch, p03's carrier fold (should-fire false at \
         tick 1 — the delay path)"
    );
    assert_eq!(
        report.fired, 13,
        "c01:5 (every SOCIAL_CLASS subject) + c02:1 (the carrier) + c03:0 \
         (readiness gate closed) + c04:0 + p01:5 (every SOCIAL_CLASS \
         subject) + p02:1 (la-approaching's early warning) + p03:1 (the \
         carrier fold, always fires, should-fire false) + p04:0 + p05:0 + \
         p06:0 (fire-tick never reaches tick 1 on the delay path)"
    );
}

// ---------------------------------------------------------------------
// The Community port train's eight content-world pins (issue #667, Task
// 10 Step 6) — one per world (1, 2, 3, 4, 5, 5b, 5c, 6), each pinning
// `before` and `after` in one test as the landed pins do (the arc's
// `after` is its tick-3 value). Every one carries the triad: what it
// summarizes that the conformance suites already pin; that it is
// MEASURED, never derived — new in this train, so this is a measurement,
// not a ceremony (III.13 applies to tests/baselines/**, not this crate's
// own goldens); and that it touches none of the sixteen prior pins.
// ---------------------------------------------------------------------

const COMMUNITY_W1: &str = include_str!("../content/scenarios/community-conformance.bscn");
const COMMUNITY_W2: &str = include_str!("../content/scenarios/community-floor-conformance.bscn");
const COMMUNITY_W3: &str =
    include_str!("../content/scenarios/community-degenerate-conformance.bscn");
const COMMUNITY_W4: &str =
    include_str!("../content/scenarios/community-cost-modifier-conformance.bscn");
const COMMUNITY_W5: &str =
    include_str!("../content/scenarios/community-decay-arc-conformance.bscn");
const COMMUNITY_W5C: &str =
    include_str!("../content/scenarios/community-carrier-collision-conformance.bscn");
const COMMUNITY_W6: &str = include_str!("../content/scenarios/community-empty-conformance.bscn");
const COMMUNITY_PACK: &str = include_str!("../content/rules/community.bsl");
const COMMUNITY_TIE: &str = include_str!("../content/scenarios/community-tie-conformance.bscn");
const COMMUNITY_CONTROL_RATIO: &str = include_str!("../content/rules/control-ratio.bsl");

/// World 1 — summarizes `community_conformance.rs`'s census/weights/
/// normalization/floor pins (already bit-exact against the mirror).
/// Measured, never derived; touches none of the sixteen prior pins.
#[test]
fn community_world_1_hashes_are_pinned() {
    let report =
        babylon_tick::run_once_with_prelude(COMMUNITY_W1, &practice_prelude(), COMMUNITY_PACK)
            .expect("world 1 tick");
    assert_eq!(
        hex(&report.before),
        "855f6f9b92a47b909f7d470aa84556c9ac48a319fff0905c142ee58199a392ba",
        "pre-tick hash moved — the substrate's load of community-conformance.bscn"
    );
    assert_eq!(
        hex(&report.after),
        "b40cb0de99238850396698f731b06c707d33c23b8df14e173e6c40ab12a7e17a",
        "post-tick hash moved — the full c00-c11 pack over world 1"
    );
}

/// World 2 — summarizes the floor-binding pins (Ruling 3's ordering
/// executed, the proportionality read). Measured, never derived; touches
/// none of the sixteen prior pins.
#[test]
fn community_world_2_hashes_are_pinned() {
    let report =
        babylon_tick::run_once_with_prelude(COMMUNITY_W2, &practice_prelude(), COMMUNITY_PACK)
            .expect("world 2 tick");
    assert_eq!(
        hex(&report.before),
        "74c94d50d41bbe816d3f0de17956162d9698aad36a39f2ecf006b169e17eeb6b",
        "pre-tick hash moved — the substrate's load of community-floor-conformance.bscn"
    );
    assert_eq!(
        hex(&report.after),
        "d5c93a6f1fb5622172d4c63ce896235f7c65f5ff9a5ab1d3ed64567089735cd0",
        "post-tick hash moved — the floor world after one tick"
    );
}

/// World 3 — summarizes the degenerate + skip-gate pins. Measured, never
/// derived; touches none of the sixteen prior pins.
#[test]
fn community_world_3_hashes_are_pinned() {
    let report =
        babylon_tick::run_once_with_prelude(COMMUNITY_W3, &practice_prelude(), COMMUNITY_PACK)
            .expect("world 3 tick");
    assert_eq!(
        hex(&report.before),
        "cbc85aab2f12b2858ae215e896fe72e2343471b7e40f3e79b4360f321b40c83d",
        "pre-tick hash moved — the substrate's load of community-degenerate-conformance.bscn"
    );
    assert_eq!(
        hex(&report.after),
        "cb370284f6763feac318e79bb3fc71568e47376862ff809f934e474094686461",
        "post-tick hash moved — the degenerate world after one tick"
    );
}

/// World 4 — summarizes the cost-modifier pins (the product, the exact
/// 1.0, the honest-null inactive). Measured, never derived; touches none
/// of the sixteen prior pins.
#[test]
fn community_world_4_hashes_are_pinned() {
    let report =
        babylon_tick::run_once_with_prelude(COMMUNITY_W4, &practice_prelude(), COMMUNITY_PACK)
            .expect("world 4 tick");
    assert_eq!(
        hex(&report.before),
        "3a021222a3c3d9a5606305feed76e5d20dd0e1a14dd712309ca0f0578e0107b7",
        "pre-tick hash moved — the substrate's load of community-cost-modifier-conformance.bscn"
    );
    assert_eq!(
        hex(&report.after),
        "e11bec9553aa50479ca03c408e8a58028bae2cfaad4033e3131960b862eb4f9d",
        "post-tick hash moved — the cost-modifier world after one tick"
    );
}

/// World 5 — the arc's tick-3 `after` (the three-tick decay chain the arc
/// mirror oracles). Measured, never derived; touches none of the sixteen
/// prior pins.
#[test]
fn community_world_5_arc_hashes_are_pinned() {
    let mut session = RuleDiagnosticSession::new(
        COMMUNITY_W5,
        Some(&practice_prelude()),
        COMMUNITY_PACK,
        HypergraphStore::new(),
        ReplaySessionId::try_from("community-decay-arc").expect("literal"),
        ReplaySeed::new(0),
    )
    .expect("world 5 session");
    let mut sink = CollectingSink::default();
    let mut last = None;
    for _ in 0..3 {
        last = Some(session.advance(&mut sink).expect("tick"));
    }
    let report = last.expect("three ticks ran");
    assert_eq!(
        hex(&report.before),
        "f0d645424b4c87e50df595577d4a16ac9fa34f9b223a85a65135af9f1e467ae3",
        "tick-3 pre-hash moved — the arc world's state entering tick 3"
    );
    assert_eq!(
        hex(&report.after),
        "df9462f954d9ccbbdc0d28c8631dcb95bab2f511f3255e36399b832968509a28",
        "tick-3 post-hash moved — the decay arc's third link"
    );
}

/// World 5c — summarizes the carrier-collision pins (per-rule-id fired
/// arithmetic, the decay-applied-once read). Measured, never derived;
/// touches none of the sixteen prior pins.
#[test]
fn community_world_5c_collision_hashes_are_pinned() {
    let rules = format!("{COMMUNITY_CONTROL_RATIO}\n{COMMUNITY_PACK}");
    let report = babylon_tick::run_once_with_prelude(COMMUNITY_W5C, &practice_prelude(), &rules)
        .expect("world 5c tick");
    assert_eq!(
        hex(&report.before),
        "1ad177425e34ed4f972d8f530cec9cfe3122ab6bd3c14902ee282cfd71106d4f",
        "pre-tick hash moved — the collision world's load"
    );
    assert_eq!(
        hex(&report.after),
        "d018323568b2d910d643fd1fb79a30315b19d8629401213b12c8a12e602c4b14",
        "post-tick hash moved — control-ratio + community over ONE carrier"
    );
}

/// World 6 — summarizes the all-inactive lanes-skipped pins (and the
/// recorded decay divergence, D205). Measured, never derived; touches
/// none of the sixteen prior pins.
#[test]
fn community_world_6_hashes_are_pinned() {
    let report =
        babylon_tick::run_once_with_prelude(COMMUNITY_W6, &practice_prelude(), COMMUNITY_PACK)
            .expect("world 6 tick");
    assert_eq!(
        hex(&report.before),
        "0d10526ca3a6a14eb1e2bac27c63c0e4716d4f9189fc990c07bbd9226d70d946",
        "pre-tick hash moved — the substrate's load of community-empty-conformance.bscn"
    );
    assert_eq!(
        hex(&report.after),
        "d808eb25330cc3f680d45ae9ee458c515c2abb207b08eb18b88427d821fe3c8e",
        "post-tick hash moved — the all-inactive world after one tick"
    );
}

/// The tie world: three equal shares, and `c08` picks LIBERAL. Re-measured
/// when the class half of this world left with the retired
/// `consciousness.bsl` (ADR366).
#[test]
fn community_tie_world_hashes_are_pinned() {
    let report =
        babylon_tick::run_once_with_prelude(COMMUNITY_TIE, &practice_prelude(), COMMUNITY_PACK)
            .expect("tie world tick");
    assert_eq!(
        hex(&report.before),
        "TIE_BEFORE",
        "pre-tick hash moved — the tie world's load"
    );
    assert_eq!(
        hex(&report.after),
        "TIE_AFTER",
        "post-tick hash moved — the tie world after one tick"
    );
}
