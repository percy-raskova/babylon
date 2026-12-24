"""The check that a pull request says why it drops or loosens a test, or changes a setting."""

from __future__ import annotations

import pytest
from tools.check_test_changes import (
    Change,
    findings,
    moved_settings,
    python_tests,
    rust_tests,
    unexplained,
)

RUST = "rust/crates/a/tests/a.rs"
PYTHON = "tests/unit/test_a.py"
SETTINGS = "content/scenarios/a/game.toml"


def rust(name: str, *lines: str, attributes: str = "") -> str:
    body = "\n".join(f"    {line}" for line in lines)
    return f"{attributes}#[test]\nfn {name}() {{\n{body}\n}}\n"


def starts(*changes: Change) -> list[str]:
    return [finding.start for finding in findings(list(changes))]


def test_a_change_that_only_adds_needs_no_reason() -> None:
    before = rust("holds", "assert_eq!(two(), 2);")
    after = before + rust("holds_more", "assert_eq!(three(), 3);")
    assert starts(Change(RUST, RUST, before, after)) == []
    assert starts(Change(None, RUST, "", after)) == []
    assert starts(Change(SETTINGS, SETTINGS, "a = 1\n", "a = 1\nb = 2\n")) == []


def test_a_removed_test_is_named_and_a_moved_or_renamed_one_is_not() -> None:
    kept = rust("kept", "assert!(yes());")
    lost = rust("lost", "assert_eq!(two(), 2);")
    assert starts(Change(RUST, RUST, kept + lost, kept)) == [f"- `lost` (removed from `{RUST}`):"]
    elsewhere = "rust/crates/a/tests/b.rs"
    assert starts(Change(RUST, RUST, kept + lost, kept), Change(None, elsewhere, "", lost)) == []
    renamed = lost.replace("lost", "found")
    assert starts(Change(RUST, RUST, kept + lost, kept + renamed)) == []


def test_a_test_with_a_name_another_file_shares_is_still_missed() -> None:
    same = rust("same", "assert!(yes());")
    other = "rust/crates/b/tests/b.rs"
    changed = same.replace("yes", "no")
    found = starts(Change(RUST, None, same, ""), Change(other, other, changed, changed + "\n"))
    assert found == [f"- `same` (removed from `{RUST}`):"]


def test_a_file_that_loses_many_tests_gets_one_line_with_their_number() -> None:
    text = "".join(rust(f"t{n}", f"assert!(f{n}());") for n in range(25))
    (finding,) = findings([Change(RUST, None, text, "")])
    assert finding.start == f"- `{RUST}` (25 tests removed):"
    assert len(finding.details) == 25


@pytest.mark.parametrize(
    "attributes", ['#[ignore = "slow"]\n', '/// Slow.\n#[ignore = "slow"]\n#[cfg(unix)]\n']
)
def test_a_rust_test_that_is_switched_off(attributes: str) -> None:
    on = rust("holds", "assert!(yes());")
    off = rust("holds", "assert!(yes());", attributes=attributes)
    after = "#[test]\n#[ignore]\nfn holds() {\n    assert!(yes());\n}\n"
    for text in (off, after):
        assert starts(Change(RUST, RUST, on, text)) == ["- `holds` (switched off):"]
        assert starts(Change(None, RUST, "", text)) == ["- `holds` (switched off):"]
        assert starts(Change(RUST, RUST, text, text + "\n")) == []


@pytest.mark.parametrize("mark", ["skip", "skipif(True, reason='x')", "xfail"])
def test_a_python_test_that_is_switched_off(mark: str) -> None:
    on = "def test_a():\n    assert two() == 2\n"
    assert starts(Change(PYTHON, PYTHON, on, f"@pytest.mark.{mark}\n{on}")) == [
        "- `test_a` (switched off):"
    ]
    inside = "class TestA:\n    def test_a(self):\n        assert two() == 2\n"
    assert starts(Change(PYTHON, PYTHON, inside, f"@pytest.mark.{mark}\n{inside}")) == [
        "- `test_a` (switched off):"
    ]


def test_a_test_that_stays_and_asserts_less_or_something_else() -> None:
    before = rust("holds", "assert_eq!(share(), 11);", 'assert!(no(), "a ) in {words}");')
    looser = rust("holds", "assert!(share() < 14);", 'assert!(no(), "a ) in {words}");')
    (finding,) = findings([Change(RUST, RUST, before, looser)])
    assert finding.start == f"- `{RUST}` (1 test no longer asserting what it did):"
    assert finding.details == ("holds: assert_eq!(share(), #)",)
    over_lines = rust(
        "holds", "assert_eq!(", "    share(),", "    11", ");", 'assert!(no(), "a ) in {words}");'
    )
    assert starts(Change(RUST, RUST, before, over_lines)) == []

    before = (
        "def test_a():\n    with pytest.raises(OSError):\n        go()\n    assert two() == 2\n"
    )
    after = "def test_a():\n    go()\n    assert two()\n"
    (finding,) = findings([Change(PYTHON, PYTHON, before, after)])
    assert len(finding.details) == 2


def test_a_moved_number_shows_its_old_and_new_value() -> None:
    before = rust("holds", "with_savings(SHOP, 100_000);", "assert_eq!(rows(), [1644, 527, 2816]);")
    after = rust("holds", "with_savings(SHOP, 40_000);", "assert_eq!(rows(), [1644, 70, 3791]);")
    (finding,) = findings([Change(RUST, RUST, before, after)])
    assert finding.start == f"- `{RUST}` (2 lines with a moved number):"
    assert [line.split("   in   ")[0] for line in finding.details] == [
        "100_000 -> 40_000",
        "527 -> 70, 2816 -> 3791",
    ]


def test_a_moved_digest_counts_and_a_number_outside_the_tests_does_not() -> None:
    path = "rust/crates/a/src/lib.rs"

    def text(limit: int, digest: str) -> str:
        test = rust("holds", f'assert_eq!(hash(), "{digest * 16}");')
        return f"const ROOM: u64 = {limit};\n\n#[cfg(test)]\nmod tests {{\n{test}}}\n"

    assert starts(Change(path, path, text(1, "0a1b"), text(2, "0a1b"))) == []
    assert starts(Change(path, path, text(1, "0a1b"), text(1, "0c1d"))) == [
        f"- `{path}` (1 line with a moved number):"
    ]


def test_a_named_limit_of_a_checking_tool_that_moves_or_goes() -> None:
    path = "tools/adr343_check.py"
    (finding,) = findings([Change(path, path, "MOVE = 0.05\nFADE = 0.05\n", "FADE = 0.06\n")])
    assert sorted(line.split("   in   ")[0] for line in finding.details) == [
        "0.05 -> 0.06",
        "MOVE = 0.05 -> gone",
    ]


def test_a_setting_shows_its_old_and_new_value_and_one_more_row_moves_no_other() -> None:
    row = '[[share]]\nissuer = "canada"\nowner = "{}"\nbps = {}\n'
    before = "[police]\nbps = 400\n" + row.format("a", 1) + row.format("b", 2)
    after = "[police]\nbps = 200\n" + row.format("0", 9) + row.format("a", 1) + row.format("b", 3)
    assert moved_settings(before, after) == [
        "police.bps: 400 -> 200",
        "share[canada,b].bps: 2 -> 3",
    ]
    assert starts(Change(SETTINGS, SETTINGS, before, after)) == [
        f"- `{SETTINGS}` (2 settings changed):"
    ]
    assert starts(Change(SETTINGS, None, before, "")) == [f"- `{SETTINGS}` (7 settings changed):"]


def test_a_target_that_no_longer_runs_on_a_pull_request() -> None:
    path = "tools/rust_test_report.py"
    one = 'SLOW_TARGETS: Final = {"a": {"one": "20 s: a year"}}\n'
    two = one.replace("}}", ', "two": "30 s: two years"}}')
    assert starts(Change(path, path, one, two)) == ["- `a:two` (no longer runs on a pull request):"]
    assert starts(Change(path, path, two, one)) == []


def test_only_a_reason_on_its_own_line_explains_a_change() -> None:
    before = rust("lost", "assert!(yes());") + rust("gone", "assert!(no());")
    found = findings([Change(RUST, None, before, "")])
    line = f"- `lost` (removed from `{RUST}`):"

    def missing(description: str) -> list[str]:
        return [finding.start.split("`")[1] for finding in unexplained(found, description)]

    assert missing("Both tests were old.") == ["lost", "gone"]
    assert missing(line) == ["lost", "gone"]
    assert missing(f"{line} <why>") == ["lost", "gone"]
    assert missing(f"Text\n\n* {line[2:]} `kept` holds the same rule") == ["gone"]
    # A reason for one test removed is no reason for the 25 that a later push removes.
    assert missing(f"- `{RUST}` (1 tests removed): it was a duplicate test") == ["lost", "gone"]


def test_tests_are_read_from_nested_modules_and_classes() -> None:
    nested = "mod inner {\n    #[test]\n    fn deep() {\n        assert!(a());\n    }\n}\n"
    assert [(test.name, test.asserts) for test in rust_tests(nested)] == [
        ("deep", ("assert!(a())",))
    ]
    assert [test.name for test in python_tests("class TestA:\n    def test_b(self): ...\n")] == [
        "test_b"
    ]
