//! Behavioral contracts for the `wiring` check: a fixture tree whose every
//! subsystem is registered and truly wired passes, and each way a registry
//! can drift from the code fails with a message naming the fix.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const CHECK: &str = "wiring";
const REGISTRY: &str = "rust/wiring.toml";
static SCRATCH_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A private copy of the passing fixture tree, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let serial = SCRATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "bsl-wiring-{label}-{}-{serial}",
            std::process::id()
        ));
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wiring/base");
        copy_tree(&fixture, &root);
        Self(root)
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().expect("a fixture path has a parent"))
            .expect("scratch parent must be created");
        std::fs::write(path, text).expect("scratch file must be written");
    }

    fn read(&self, relative: &str) -> String {
        std::fs::read_to_string(self.0.join(relative)).expect("scratch file must be readable")
    }

    /// Replace `old` (which must be present) in a scratch file.
    fn edit(&self, relative: &str, old: &str, new: &str) {
        let text = self.read(relative);
        assert!(
            text.contains(old),
            "the fixture edit must apply: {relative} lacks {old:?}"
        );
        self.write(relative, &text.replacen(old, new, 1));
    }

    fn run(&self) -> (i32, String) {
        run_bsl_lint(&[CHECK, &self.0.to_string_lossy()])
    }

    /// Run the check with the ratchet's base taken from one environment
    /// variable (`WIRING_BASE_FILE` or `WIRING_BASE_REF`).
    fn run_against(&self, variable: &str, value: &str) -> (i32, String) {
        run_bsl_lint_with(&[CHECK, &self.0.to_string_lossy()], &[(variable, value)])
    }

    /// Write `text` as a base registry beside the tree and return its path.
    fn base_file(&self, text: &str) -> String {
        let path = self.0.join("base-wiring.toml");
        std::fs::write(&path, text).expect("the base registry must be written");
        path.to_string_lossy().into_owned()
    }

    /// Run `git` in the scratch tree; panics on failure.
    fn git(&self, arguments: &[&str]) {
        let status = Command::new("git")
            .current_dir(&self.0)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .args([
                "-c",
                "user.name=fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(arguments)
            .output()
            .expect("git must run");
        assert!(
            status.status.success(),
            "git {arguments:?} failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).expect("scratch root must be removed");
    }
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("scratch directory must be created");
    for entry in std::fs::read_dir(from).expect("fixture directory must be readable") {
        let entry = entry.expect("fixture entry must be readable");
        let target = to.join(entry.file_name());
        if entry
            .file_type()
            .expect("fixture entry has a type")
            .is_dir()
        {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("fixture file must copy");
        }
    }
}

fn run_bsl_lint(arguments: &[&str]) -> (i32, String) {
    run_bsl_lint_with(arguments, &[])
}

/// Run bsl-lint with the ratchet's base variables cleared, then `variables`
/// set, so an ambient CI base never leaks into a fixture run.
fn run_bsl_lint_with(arguments: &[&str], variables: &[(&str, &str)]) -> (i32, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bsl-lint"));
    command
        .env_remove("WIRING_BASE_FILE")
        .env_remove("WIRING_BASE_REF")
        .envs(variables.iter().copied())
        .args(arguments);
    let output = command.output().expect("bsl-lint must run");
    let mut report = String::from_utf8_lossy(&output.stdout).into_owned();
    report.push_str(&String::from_utf8_lossy(&output.stderr));
    (output.status.code().unwrap_or(-1), report)
}

fn assert_fails_with(scratch: &Scratch, needles: &[&str]) {
    assert_report_fails_with(scratch.run(), needles);
}

fn assert_report_fails_with((code, report): (i32, String), needles: &[&str]) {
    assert_eq!(code, 1, "the drift must gate; report was:\n{report}");
    for needle in needles {
        assert!(
            report.contains(needle),
            "the report must say {needle:?}; report was:\n{report}"
        );
    }
}

#[test]
fn a_fully_registered_and_wired_tree_passes() {
    let scratch = Scratch::new("clean");
    let (code, report) = scratch.run();
    assert_eq!(code, 0, "the base fixture is wired; report was:\n{report}");
    assert!(
        report.is_empty(),
        "a clean tree prints nothing; got:\n{report}"
    );
}

#[test]
fn an_unregistered_rule_file_fails_with_the_row_to_add() {
    let scratch = Scratch::new("new-rule");
    scratch.write("content/scenarios/added.bsl", "(rule fixture/added)\n");
    assert_fails_with(
        &scratch,
        &[
            "E-SENTINEL wiring",
            "unregistered rule-file: content/scenarios/added.bsl",
            "id = \"rule/scenarios/added\"",
            "producer = \"content/scenarios/added.bsl\"",
        ],
    );
}

#[test]
fn an_unregistered_crate_fails_and_cannot_claim_to_be_live() {
    let scratch = Scratch::new("new-crate");
    scratch.edit(
        "rust/Cargo.toml",
        "\"crates/orphan\",",
        "\"crates/orphan\",\n    \"crates/extra\",",
    );
    scratch.write(
        "rust/crates/extra/Cargo.toml",
        "[package]\nname = \"extra\"\n",
    );
    scratch.write("rust/crates/extra/src/lib.rs", "//! Extra.\n");
    assert_fails_with(&scratch, &["unregistered crate: rust/crates/extra"]);

    let registry = scratch.read(REGISTRY);
    scratch.write(
        REGISTRY,
        &format!(
            "{registry}\n[[subsystem]]\nid = \"crate/extra\"\nkind = \"crate\"\nstatus = \"live\"\n\
             producer = \"rust/crates/extra\"\nconsumer = \"rust/crates/extra/src/lib.rs::Extra\"\n\
             effect = \"Nothing.\"\n"
        ),
    );
    assert_fails_with(
        &scratch,
        &[
            "crate `extra` is `live` but neither babylon-runtime nor babylon-client depends on it",
            "set status to tooling, test-only or not-built",
        ],
    );
}

#[test]
fn a_dev_dependency_does_not_link_a_crate_into_the_game() {
    let scratch = Scratch::new("dev-dep");
    scratch.edit(
        REGISTRY,
        "status = \"test-only\"\nproducer = \"rust/crates/orphan\"",
        "status = \"live\"\nproducer = \"rust/crates/orphan\"\nconsumer = \"rust/crates/orphan/src/lib.rs::unused_heat\"",
    );
    assert_fails_with(
        &scratch,
        &[
            "crate `orphan` is `live` but neither babylon-runtime nor babylon-client depends on it",
            "no game binary reaches its consumer rust/crates/orphan/src/lib.rs",
        ],
    );
}

#[test]
fn a_rule_only_test_code_includes_cannot_be_live() {
    let scratch = Scratch::new("test-include");
    scratch.edit(
        REGISTRY,
        "status = \"test-only\"\nproducer = \"content/scenarios/floating.bsl\"",
        "status = \"live\"\nproducer = \"content/scenarios/floating.bsl\"\n\
         consumer = \"rust/crates/core/src/lib.rs::scenarios/floating.bsl\"",
    );
    assert_fails_with(
        &scratch,
        &[
            "rule file content/scenarios/floating.bsl is `live` but no non-test code the game binaries reach includes it",
            "consumer symbol `scenarios/floating.bsl` does not appear in rust/crates/core/src/lib.rs outside #[cfg(test)]",
        ],
    );
}

#[test]
fn wiring_a_rule_in_without_flipping_its_row_fails() {
    let scratch = Scratch::new("stale-status");
    scratch.edit(
        "rust/crates/babylon-persistence/src/catalog/roster.rs",
        "pub const ROSTER",
        "pub const FLOATING: &[u8] = include_bytes!(\"../../../../../content/scenarios/floating.bsl\");\n\
         pub const ROSTER",
    );
    assert_fails_with(
        &scratch,
        &[
            "rule file content/scenarios/floating.bsl is `test-only` but non-test code the game binaries reach includes it",
            "set status to live",
        ],
    );
}

#[test]
fn a_moved_path_or_renamed_symbol_fails() {
    let scratch = Scratch::new("stale-anchor");
    scratch.edit(
        REGISTRY,
        "producer = \"rust/crates/babylon-persistence/src/catalog.rs::period_events\"",
        "producer = \"rust/crates/babylon-persistence/src/moved.rs::period_events\"",
    );
    scratch.edit(
        REGISTRY,
        "consumer = \"rust/crates/babylon-client/src/main.rs::main\"",
        "consumer = \"rust/crates/babylon-client/src/main.rs::start\"",
    );
    assert_fails_with(
        &scratch,
        &[
            "subsystem `event/period_events`: producer path rust/crates/babylon-persistence/src/moved.rs no longer exists",
            "unregistered event: rust/crates/babylon-persistence/src/catalog.rs::period_events",
            "consumer symbol `start` does not appear in rust/crates/babylon-client/src/main.rs",
        ],
    );
}

#[test]
fn a_new_public_event_producer_must_be_registered_but_private_helpers_need_not() {
    let scratch = Scratch::new("new-event");
    let (code, report) = scratch.run();
    assert_eq!(
        code, 0,
        "private helper_events is not a subsystem; report was:\n{report}"
    );
    scratch.edit(
        "rust/crates/core/src/lib.rs",
        "pub fn record()",
        "pub struct StrikeEvents;\n\npub fn strike_events() -> Option<StrikeEvents> {\n    None\n}\n\npub fn record()",
    );
    assert_fails_with(
        &scratch,
        &["unregistered event: rust/crates/core/src/lib.rs::strike_events"],
    );
}

#[test]
fn a_test_module_never_hides_or_supplies_a_subsystem() {
    let scratch = Scratch::new("test-module-event");
    scratch.edit(
        "rust/crates/core/src/lib.rs",
        "    fn uses_floating()",
        "    pub fn test_events() -> Vec<CausalEvent> {\n        Vec::new()\n    }\n\n    fn uses_floating()",
    );
    let (code, report) = scratch.run();
    assert_eq!(
        code, 0,
        "an event fn inside #[cfg(test)] is not a subsystem; report was:\n{report}"
    );
}

#[test]
fn a_new_phase_slot_must_be_registered() {
    let scratch = Scratch::new("new-phase");
    scratch.edit(
        "rust/crates/babylon-tick/src/phase_order.rs",
        "        name: \"doctrine\",",
        "        name: \"electoral\",",
    );
    assert_fails_with(
        &scratch,
        &[
            "unregistered phase: rust/crates/babylon-tick/src/phase_order.rs::electoral",
            "producer symbol `doctrine` does not appear",
        ],
    );
}

#[test]
fn a_live_phase_needs_a_live_rule_file_as_its_consumer() {
    let scratch = Scratch::new("phase-consumer");
    scratch.edit(
        REGISTRY,
        "consumer = \"content/scenarios/live.bsl::metabolism\"",
        "consumer = \"content/scenarios/floating.bsl::fixture\"",
    );
    assert_fails_with(
        &scratch,
        &["its consumer content/scenarios/floating.bsl is not a rule-file row with status live, god-mode or off"],
    );
}

#[test]
fn rows_off_the_live_path_need_a_reason_and_tracking() {
    let scratch = Scratch::new("schema");
    scratch.edit(
        REGISTRY,
        "reason = \"Nothing reads a mod directory.\"\n",
        "",
    );
    scratch.edit(REGISTRY, "tracking = \"PER-4\"\n", "");
    scratch.edit(REGISTRY, "status = \"not-built\"\nproducer = \"rust/crates/babylon-tick/src/phase_order.rs::doctrine\"", "status = \"floating\"\nproducer = \"rust/crates/babylon-tick/src/phase_order.rs::doctrine\"");
    assert_fails_with(
        &scratch,
        &[
            "subsystem `feature/mods`: status `not-built` needs a `reason`",
            "subsystem `feature/mods`: status `not-built` needs `tracking`",
            "status `floating` is not one of live, god-mode, off, test-only, tooling, not-built",
        ],
    );
}

#[test]
fn a_missing_registry_fails_and_names_the_file_to_create() {
    let scratch = Scratch::new("no-registry");
    std::fs::remove_file(scratch.0.join(REGISTRY)).expect("the fixture registry must be removable");
    assert_fails_with(&scratch, &["no wiring registry at rust/wiring.toml"]);
}

#[test]
fn the_report_groups_rows_by_status_and_never_gates() {
    let scratch = Scratch::new("report");
    scratch.write("content/scenarios/added.bsl", "(rule fixture/added)\n");
    let (code, report) = run_bsl_lint(&["--wiring-report", &scratch.0.to_string_lossy()]);
    assert_eq!(code, 0, "the report never gates; report was:\n{report}");
    for needle in [
        "# Wiring registry",
        "| live | 6 |",
        "| test-only | 2 |",
        "| not-built | 2 |",
        "## live (6)",
        "| `rule/floating` | rule-file | Only a cfg(test) module includes it. | PER-2 |",
        "## Open check findings (1)",
        "unregistered rule-file: content/scenarios/added.bsl",
    ] {
        assert!(
            report.contains(needle),
            "the report must hold {needle:?}; got:\n{report}"
        );
    }
}

#[test]
fn more_than_one_root_is_an_infrastructure_error() {
    let (code, report) = run_bsl_lint(&[CHECK, "a", "b"]);
    assert_eq!(code, 2, "report was:\n{report}");
    assert!(
        report.contains("wiring accepts zero or one root"),
        "report was:\n{report}"
    );
}

#[test]
fn the_real_repository_registry_matches_the_code() {
    let (code, report) = run_bsl_lint(&[CHECK]);
    assert_eq!(
        code, 0,
        "rust/wiring.toml must match dev; report was:\n{report}"
    );
}

/// A registered, test-only rule file row for `content/scenarios/added.bsl`,
/// with the given extra keys.
fn added_floating_rule(extra: &str) -> String {
    format!(
        "\n[[subsystem]]\nid = \"rule/scenarios/added\"\nkind = \"rule-file\"\nstatus = \"test-only\"\n\
         producer = \"content/scenarios/added.bsl\"\neffect = \"An added rule.\"\n\
         reason = \"Nothing loads it yet.\"\n{extra}"
    )
}

#[test]
fn a_new_floating_row_needs_a_per_issue_and_a_target() {
    let scratch = Scratch::new("ratchet-new");
    let base = scratch.base_file(&scratch.read(REGISTRY));
    scratch.write("content/scenarios/added.bsl", "(rule fixture/added)\n");
    let registry = scratch.read(REGISTRY);
    scratch.write(
        REGISTRY,
        &format!(
            "{registry}{}",
            added_floating_rule("tracking = \"wiring workstream\"\n")
        ),
    );
    assert_eq!(
        scratch.run().0,
        0,
        "without a base the ratchet does not run"
    );
    assert_report_fails_with(
        scratch.run_against("WIRING_BASE_FILE", &base),
        &[
            "RATCHET: subsystem `rule/scenarios/added` is a new `test-only` row",
            "floating rows may only go down",
            "set `tracking = \"PER-<n>\"` to the Linear issue that wires it in",
            "add `target = \"<Linear milestone, or a YYYY-MM-DD date>\"`",
            "or wire it in and set status = \"live\"",
        ],
    );

    scratch.write(
        REGISTRY,
        &format!(
            "{registry}{}",
            added_floating_rule("tracking = \"PER-9\"\n")
        ),
    );
    let (code, report) = scratch.run_against("WIRING_BASE_FILE", &base);
    assert_eq!(
        code, 1,
        "a PER issue alone is not enough; report was:\n{report}"
    );
    assert!(report.contains("add `target = "), "report was:\n{report}");
    assert!(!report.contains("set `tracking"), "report was:\n{report}");

    scratch.write(
        REGISTRY,
        &format!(
            "{registry}{}",
            added_floating_rule("tracking = \"PER-9\"\ntarget = \"2027-01-08\"\n")
        ),
    );
    let (code, report) = scratch.run_against("WIRING_BASE_FILE", &base);
    assert_eq!(
        code, 0,
        "tracking and target admit it; report was:\n{report}"
    );
}

#[test]
fn a_row_that_stops_being_live_must_say_when_it_returns() {
    let scratch = Scratch::new("ratchet-moved");
    // At the base the floating rule file was live; under check it floats.
    let base = scratch.base_file(&scratch.read(REGISTRY).replacen(
        "status = \"test-only\"\nproducer = \"content/scenarios/floating.bsl\"",
        "status = \"live\"\nproducer = \"content/scenarios/floating.bsl\"",
        1,
    ));
    assert_report_fails_with(
        scratch.run_against("WIRING_BASE_FILE", &base),
        &[
            "RATCHET: subsystem `rule/floating` moved from `live` to `test-only`",
            "add `target = ",
        ],
    );
    scratch.edit(
        REGISTRY,
        "tracking = \"PER-2\"\n",
        "tracking = \"PER-2\"\ntarget = \"1 — The country holds\"\n",
    );
    let (code, report) = scratch.run_against("WIRING_BASE_FILE", &base);
    assert_eq!(code, 0, "report was:\n{report}");
}

#[test]
fn rows_that_already_floated_are_left_alone() {
    let scratch = Scratch::new("ratchet-level");
    let base = scratch.base_file(&scratch.read(REGISTRY));
    let (code, report) = scratch.run_against("WIRING_BASE_FILE", &base);
    assert_eq!(
        code, 0,
        "an unchanged registry passes; report was:\n{report}"
    );
    // Moving sideways between floating statuses, or deleting a floating
    // row's subsystem and row together, never needs a target.
    scratch.edit(
        REGISTRY,
        "status = \"not-built\"\nproducer = \"rust/crates/babylon-tick/src/phase_order.rs::doctrine\"",
        "status = \"test-only\"\nproducer = \"rust/crates/babylon-tick/src/phase_order.rs::doctrine\"",
    );
    scratch.edit(
        REGISTRY,
        "[[subsystem]]\nid = \"feature/mods\"\nkind = \"feature\"\nstatus = \"not-built\"\n\
         effect = \"Mods load at New Game.\"\nreason = \"Nothing reads a mod directory.\"\n\
         tracking = \"PER-4\"",
        "",
    );
    let (code, report) = scratch.run_against("WIRING_BASE_FILE", &base);
    assert_eq!(code, 0, "report was:\n{report}");
}

#[test]
fn the_ratchet_reads_a_git_base_and_fails_closed_on_a_missing_one() {
    let scratch = Scratch::new("ratchet-git");
    scratch.git(&["init", "-q", "-b", "dev"]);
    scratch.git(&["add", "-A"]);
    scratch.git(&["commit", "-q", "-m", "base"]);
    scratch.write("content/scenarios/added.bsl", "(rule fixture/added)\n");
    let registry = scratch.read(REGISTRY);
    scratch.write(
        REGISTRY,
        &format!(
            "{registry}{}",
            added_floating_rule("tracking = \"PER-9\"\n")
        ),
    );
    assert_report_fails_with(
        scratch.run_against("WIRING_BASE_REF", "dev"),
        &[
            "RATCHET: subsystem `rule/scenarios/added` is a new `test-only` row",
            "(compared with dev (merge base ",
        ],
    );
    let (code, report) = scratch.run_against("WIRING_BASE_REF", "origin/absent");
    assert_eq!(
        code, 2,
        "a named base that is missing fails closed; report was:\n{report}"
    );
    assert!(
        report.contains("WIRING_BASE_REF=origin/absent names no commit in this checkout"),
        "report was:\n{report}"
    );
}

#[test]
fn a_floating_row_cannot_wait_for_a_merged_pull_request() {
    let scratch = Scratch::new("landed");
    scratch.write("content/scenarios/added.bsl", "(rule fixture/added)\n");
    let registry = scratch.read(REGISTRY);
    scratch.write(
        REGISTRY,
        &format!(
            "{registry}{}",
            added_floating_rule("tracking = \"PR #12\"\n")
        ),
    );
    scratch.git(&["init", "-q", "-b", "dev"]);
    scratch.git(&["add", "-A"]);
    // Neither another request nor a mention of this one is its merge.
    scratch.git(&["commit", "-q", "-m", "Merge pull request #123 from a/b"]);
    scratch.git(&["commit", "-q", "--allow-empty", "-m", "prepare #12"]);
    let (code, report) = scratch.run();
    assert_eq!(code, 0, "PR 12 is still open; report was:\n{report}");

    scratch.git(&[
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "Merge pull request #12 from a/b",
    ]);
    assert_fails_with(
        &scratch,
        &["subsystem `rule/scenarios/added` waits for PR #12, which has merged"],
    );
}

#[test]
fn an_unreadable_base_file_is_an_infrastructure_error() {
    let scratch = Scratch::new("ratchet-no-file");
    let missing = scratch.0.join("absent.toml");
    let (code, report) = scratch.run_against("WIRING_BASE_FILE", &missing.to_string_lossy());
    assert_eq!(code, 2, "report was:\n{report}");
    assert!(
        report.contains("WIRING_BASE_FILE="),
        "report was:\n{report}"
    );
}

/// The registry row the nationalism guard needs before a household carries a nation (ADR171 OQ9,
/// ADR366 R8): a live or god-mode feature row, anchored like any other.
const GUARD_ROW: &str = r#"
[[subsystem]]
id = "feature/nationalism-guard"
kind = "feature"
status = "god-mode"
producer = "rust/crates/babylon-client/src/main.rs::main"
consumer = "rust/crates/babylon-client/src/main.rs::main"
effect = "The guard."
reason = "God mode only."
tracking = "PER-5"
"#;

#[test]
fn a_household_cannot_carry_a_nation_before_the_nationalism_guard_ships() {
    for declaration in [
        "(deffield household/nation enum Nation)",
        "(deffield class/oppressed-nation int intensive :member NodeType/HOUSEHOLD)",
        "(deffield class/nationality enum Nation :member NodeType/HOUSEHOLD)",
    ] {
        let scratch = Scratch::new("nation");
        scratch.write(
            "content/scenarios/nation.bscn",
            &format!("(scenario\n  {declaration})\n"),
        );
        assert_fails_with(
            &scratch,
            &[
                "E-SENTINEL wiring",
                "content/scenarios/nation.bscn",
                "nationalism guard",
                "feature/nationalism-guard",
            ],
        );
    }
}

#[test]
fn a_nation_off_the_households_or_a_word_that_only_holds_nation_needs_no_guard() {
    let scratch = Scratch::new("no-nation");
    scratch.write(
        "content/scenarios/places.bscn",
        "(scenario\n  (deffield territory/nation enum Nation)\n  \
         (deffield household/destination int extensive)\n  \
         (deffield class/international int intensive :member NodeType/HOUSEHOLD))\n",
    );
    let (code, report) = scratch.run();
    assert_eq!(
        code, 0,
        "no household carries a nation; report was:\n{report}"
    );
}

#[test]
fn a_household_may_carry_a_nation_once_the_guard_is_wired() {
    let scratch = Scratch::new("guarded");
    scratch.write(
        "content/scenarios/nation.bscn",
        "(scenario\n  (deffield household/nation enum Nation))\n",
    );
    let registry = scratch.read(REGISTRY);
    scratch.write(REGISTRY, &format!("{registry}{GUARD_ROW}"));
    let (code, report) = scratch.run();
    assert_eq!(code, 0, "the guard is wired; report was:\n{report}");
}
