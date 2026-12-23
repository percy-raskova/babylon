"""Contracts for the wiring gate's commit-time driver (tools/wiring_gate.py)."""

from __future__ import annotations

import subprocess

import pytest
from tools import wiring_gate as gate

RATCHET_LINE = (
    "E-SENTINEL wiring: rust/wiring.toml:1040 — RATCHET: subsystem `feature/x` is a new "
    "`test-only` row (compared with origin/dev (merge base abc)); floating rows may only "
    'go down — fix: add `target = "<Linear milestone, or a YYYY-MM-DD date>"`: when it '
    'gets wired in — or wire it in and set status = "live"'
)


@pytest.mark.parametrize(
    ("path", "read"),
    [
        ("rust/wiring.toml", True),
        ("rust/crates/babylon-tick/src/phase_order.rs", True),
        ("rust/crates/extra/Cargo.toml", True),
        ("rust/crates/babylon-tick/content/rules/control-ratio.bsl", True),
        ("content/scenarios/michigan/strike.bsl", True),
        ("docs/agents/wiring-gate.md", False),
        ("tools/wiring_gate.py", False),
        ("content/scenarios/michigan/defines.toml", False),
        ("src/babylon/data/game/defines.py", False),
    ],
)
def test_only_inputs_the_check_reads_wake_the_gate(path: str, read: bool) -> None:
    assert gate.relevant([path]) == ([path] if read else [])


def test_findings_keep_location_problem_and_the_whole_fix() -> None:
    output = f"W-SENTINEL wiring: a.rs:1 — a warning — fix: x\n{RATCHET_LINE}\nnoise\n"
    [problem] = gate.parse_findings(output)
    assert problem.location == "rust/wiring.toml:1040"
    assert problem.what.startswith("RATCHET: subsystem `feature/x` is a new `test-only` row")
    assert problem.fix.startswith("add `target = ")
    assert problem.fix.endswith('or wire it in and set status = "live"')


def test_refusal_is_red_numbered_and_names_the_fix() -> None:
    text = gate.render_refusal(gate.parse_findings(RATCHET_LINE), RATCHET_LINE)
    assert "RED ALERT: COMMIT REFUSED" in text
    assert "found 1 problem." in text
    assert "  1. rust/wiring.toml:1040" in text
    assert "     fix:     add `target = " in text
    assert "--no-verify" in text
    assert gate.DOC in text


def test_a_check_that_cannot_run_refuses_with_install_steps() -> None:
    text = gate.render_cannot_run("`mise` is not on PATH.")
    assert "could not run" in text
    assert "mise install --locked" in text
    assert "rust/rust-toolchain.toml" in text


def _completed(code: int, stdout: str = "", stderr: str = "") -> subprocess.CompletedProcess[str]:
    return subprocess.CompletedProcess([], code, stdout=stdout, stderr=stderr)


@pytest.mark.parametrize(
    ("staged", "code", "stdout", "expected", "ran"),
    [
        (["docs/a.md"], 0, "", 0, False),
        (["rust/wiring.toml"], 0, "", 0, True),
        (["content/x.bsl"], 1, RATCHET_LINE, 1, True),
        (["rust/crates/x/src/lib.rs"], 101, "", 1, True),
    ],
)
def test_wiring_leg_skips_passes_refuses_and_fails_closed(
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    staged: list[str],
    code: int,
    stdout: str,
    expected: int,
    ran: bool,
) -> None:
    calls: list[list[str]] = []
    monkeypatch.setattr(gate, "changed_paths", lambda scope: staged if scope == "staged" else None)
    monkeypatch.setattr(gate.shutil, "which", lambda name: f"/bin/{name}")

    def fake_run(command: list[str], **_: object) -> subprocess.CompletedProcess[str]:
        calls.append(command)
        return _completed(code, stdout=stdout, stderr="error: build failed" if code > 1 else "")

    monkeypatch.setattr(gate.subprocess, "run", fake_run)
    assert gate.main(["wiring", "--scope", "staged"]) == expected
    assert bool(calls) == ran
    err = capsys.readouterr().err
    if code == 1:
        assert "COMMIT REFUSED" in err and "rust/wiring.toml:1040" in err
    if code > 1:
        assert "could not run" in err and "error: build failed" in err


def test_wiring_leg_without_cargo_fails_closed(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setattr(gate, "changed_paths", lambda _scope: None)
    monkeypatch.setattr(gate.shutil, "which", lambda _name: None)
    assert gate.main(["wiring"]) == 1
    assert "`cargo` is not on PATH" in capsys.readouterr().err


def test_hook_runs_the_mise_task_with_its_scope_and_fails_closed_without_mise(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    seen: list[tuple[list[str], str]] = []

    def fake_run(command: list[str], env: dict[str, str], **_: object):
        seen.append((command, env[gate.SCOPE_VARIABLE]))
        return _completed(1)

    monkeypatch.setattr(gate.subprocess, "run", fake_run)
    monkeypatch.setattr(gate.shutil, "which", lambda _name: "/usr/bin/mise")
    assert gate.main(["hook", "--scope", "staged"]) == 1
    assert seen == [(["/usr/bin/mise", "run", "--quiet", gate.TASK], "staged")]

    monkeypatch.setattr(gate.shutil, "which", lambda _name: None)
    assert gate.main(["hook"]) == 1
    assert "`mise` is not on PATH" in capsys.readouterr().err


def test_an_unknown_scope_refuses(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv(gate.SCOPE_VARIABLE, "everything")
    assert gate.main(["wiring"]) == 1


def test_changed_paths_include_deletions_and_untracked_files(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    listing = {
        "diff --cached": ["rust/crates/gone/src/lib.rs"],
        "diff --name-only": ["content/a.bsl"],
        "ls-files": ["rust/crates/new/Cargo.toml"],
    }

    def fake_paths(arguments: list[str]) -> list[str]:
        key = " ".join(arguments[:2]) if arguments[0] == "diff" else arguments[0]
        return listing[key]

    monkeypatch.setattr(gate, "_git_paths", fake_paths)
    assert gate.changed_paths("staged") == ["rust/crates/gone/src/lib.rs"]
    assert gate.changed_paths("worktree") == [
        "rust/crates/gone/src/lib.rs",
        "content/a.bsl",
        "rust/crates/new/Cargo.toml",
    ]
    assert gate.changed_paths("all") is None
