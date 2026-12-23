//! Pinned state hashes: one tick, before and after, for each committed
//! content pair and for the engine's own fixtures.
//!
//! A structural test asserts the fields its author thought of. These pins
//! catch any other byte that moves: in the storage layer, in the canonical
//! state encoding, or in a content file.
//!
//! Measured, never derived: every hash was produced by one run of `run_once`
//! against the committed content and read back.

use babylon_tick::hex;

const SMALLEST_WORLD: &str = include_str!("fixtures/engine_smallest_world.bscn");
const SMALLEST_RULE: &str = include_str!("fixtures/engine_smallest_rule.bsl");
const TWO_FILES_WORLD: &str = include_str!("fixtures/engine_two_files.bscn");
const TWO_FILES_RULES: &str = concat!(
    include_str!("fixtures/engine_two_files_vitality.bsl"),
    "\n",
    include_str!("fixtures/engine_two_files_lifecycle.bsl")
);
const HYPEREDGE_WORLD: &str = include_str!("fixtures/engine_hyperedges.bscn");
const HYPEREDGE_RULES: &str = include_str!("fixtures/engine_hyperedges.bsl");

#[test]
fn the_smallest_fixture_hashes_are_pinned() {
    let report =
        babylon_tick::run_once(SMALLEST_WORLD, SMALLEST_RULE).expect("smallest fixture tick");
    assert_eq!(
        hex(&report.before),
        "5a44ab0c426eca240a0010cc70321bd0ff944d2eee2408454899a942dc85a205",
        "pre-tick hash moved — this is the SUBSTRATE'S load of engine_smallest_world.bscn"
    );
    assert_eq!(
        hex(&report.after),
        "783f651d04d32fffd0109e88423eb7a57b1e0836ed4a9f645d3a8a554e427679",
        "post-tick hash moved — one guarded `set` on the first of two classes"
    );
}

/// Two rule files in one set: an enum field, constants, an intrinsic, an
/// edge and an event beside plain node writes.
#[test]
fn the_two_file_fixture_hashes_are_pinned() {
    let report =
        babylon_tick::run_once(TWO_FILES_WORLD, TWO_FILES_RULES).expect("two-file fixture tick");
    assert_eq!(
        hex(&report.before),
        "55767a8a813b25efdfd4780be97b333a08db6d96e7513abbf6d00bd19cfc4aac",
        "pre-tick hash moved"
    );
    assert_eq!(
        hex(&report.after),
        "67f9fc17eeeedb7bb501844bd6e7a2c04dc07a6039594f1e67c38fab4c5b8687",
        "post-tick hash moved"
    );
    assert_eq!(report.fired, 3, "one active class and two places");
}

/// Hyperedge attributes: seeded, accumulated by members, read back, and an
/// enum member written to one.
#[test]
fn the_hyperedge_fixture_hashes_are_pinned() {
    let report =
        babylon_tick::run_once(HYPEREDGE_WORLD, HYPEREDGE_RULES).expect("hyperedge fixture tick");
    assert_eq!(
        hex(&report.before),
        "9eb4d0aa65c8ac34cdd45dc1e4cc5f28c2efbc983a057064f3d90d1c79d0689b",
        "pre-tick hash moved"
    );
    assert_eq!(
        hex(&report.after),
        "6ff15256f813cd9180f73a0513996b4fd3208a6d9fe38b01916fad17acb09dcf",
        "post-tick hash moved"
    );
    assert_eq!(
        report.fired, 10,
        "three register rules, b-add and f-factor-scale on two active classes, \
         e-factor-reset on all three classes"
    );
}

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
/// not to cover.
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
/// role every other pair in this file plays.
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
/// happens not to cover.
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
/// pasted here verbatim.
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
/// cover, applied to the concatenation of BOTH packs.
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
