"""Contracts for the agent harness git guard (tools/agent_git_guard.py)."""

from __future__ import annotations

import io
import json
import subprocess
from pathlib import Path

import pytest
from tools import agent_git_guard as guard

REPOSITORY_ROOT = Path(__file__).resolve().parents[3]


@pytest.mark.parametrize(
    "command",
    [
        "git commit --no-verify -m 'feat(x): y'",
        "git commit -n -m 'feat(x): y'",
        "git commit -anm 'feat(x): y'",
        "git add . && git commit -nm wip",
        "cd rust && git -C .. commit --no-verify",
        "git push --no-verify origin feature/x",
        "SKIP=wiring-gate git commit -m 'feat(x): y'",
        "export SKIP=wiring-gate; git commit -m 'feat(x): y'",
        "git -c core.hooksPath=/dev/null commit -m 'feat(x): y'",
        "git config core.hooksPath /tmp/none",
        "env FOO=1 git commit --no-verify",
        "echo $(git commit -n -m x)",
    ],
)
def test_hook_bypasses_are_blocked(command: str) -> None:
    code, message = guard.decide(command, REPOSITORY_ROOT)
    assert code == guard.BLOCK
    assert message.startswith("BLOCKED:")
    assert guard.DOC in message


@pytest.mark.parametrize(
    "command",
    [
        "git commit -m 'feat(x): -n is not a flag inside a message'",
        "git commit -m '--no-verify mentioned in prose'",
        "git commit --author 'A -n <a@example.invalid>' -m 'feat(x): y'",
        "git push -n origin feature/x",
        "git log --no-verify-signature",
        "git status",
        "echo git commit --no-verify",
        "grep -rn 'no-verify' docs/",
    ],
)
def test_ordinary_commands_are_not_called_bypasses(
    monkeypatch: pytest.MonkeyPatch, command: str
) -> None:
    monkeypatch.setattr(guard, "pre_commit_hook_installed", lambda _root: True)
    monkeypatch.setattr(guard, "run_gate", lambda *_: (0, ""))
    assert guard.decide(command, REPOSITORY_ROOT) == (0, "")


def test_commit_runs_the_gate_only_without_an_installed_hook(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    scopes: list[str] = []

    def fake_gate(root: Path, scope: str) -> tuple[int, str]:
        scopes.append(scope)
        return 1, "RED ALERT: COMMIT REFUSED. The wiring gate found 1 problem."

    monkeypatch.setattr(guard, "run_gate", fake_gate)
    monkeypatch.setattr(guard, "pre_commit_hook_installed", lambda _root: True)
    assert guard.decide("git commit -m 'feat(x): y'", REPOSITORY_ROOT) == (0, "")
    assert scopes == []

    monkeypatch.setattr(guard, "pre_commit_hook_installed", lambda _root: False)
    code, message = guard.decide("git commit -m 'feat(x): y'", REPOSITORY_ROOT)
    assert code == guard.BLOCK
    assert "COMMIT REFUSED" in message
    assert "refused this git commit" in message
    assert scopes == ["worktree"]


def test_push_always_runs_the_whole_gate(monkeypatch: pytest.MonkeyPatch) -> None:
    scopes: list[str] = []
    monkeypatch.setattr(guard, "pre_commit_hook_installed", lambda _root: True)
    monkeypatch.setattr(guard, "run_gate", lambda _root, scope: (scopes.append(scope), (0, ""))[1])
    assert guard.decide("git push -u origin feature/x", REPOSITORY_ROOT) == (0, "")
    assert scopes == ["all"]


def test_main_reads_the_harness_payload_and_exits_two_to_block(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    payload = {"tool_name": "Bash", "tool_input": {"command": "git commit -n -m x"}}
    monkeypatch.setattr(guard.sys, "stdin", io.StringIO(json.dumps(payload)))
    assert guard.main() == guard.BLOCK
    assert "--no-verify (-n)" in capsys.readouterr().err

    for raw in ["not json", json.dumps({"tool_input": {"file_path": "a"}})]:
        monkeypatch.setattr(guard.sys, "stdin", io.StringIO(raw))
        assert guard.main() == 0


def test_shell_wrapper_blocks_without_jq_and_passes_other_commands() -> None:
    wrapper = REPOSITORY_ROOT / "tools" / "agent_git_guard.sh"
    blocked = subprocess.run(
        ["sh", str(wrapper)],
        input=json.dumps({"tool_input": {"command": "git commit --no-verify -m x"}}),
        capture_output=True,
        text=True,
        check=False,
    )
    assert blocked.returncode == guard.BLOCK
    assert "BLOCKED" in blocked.stderr
    passed = subprocess.run(
        ["sh", str(wrapper)],
        input=json.dumps({"tool_input": {"command": "ls"}}),
        capture_output=True,
        text=True,
        check=False,
    )
    assert passed.returncode == 0


def test_harness_configs_point_at_the_guard() -> None:
    claude = json.loads((REPOSITORY_ROOT / ".claude/settings.json").read_text())
    [entry] = claude["hooks"]["PreToolUse"]
    assert entry["matcher"] == "Bash"
    assert entry["hooks"][0]["command"].endswith("/tools/agent_git_guard.sh")
    codex = json.loads((REPOSITORY_ROOT / ".codex/hooks.json").read_text())
    [entry] = codex["hooks"]["PreToolUse"]
    assert entry["matcher"] == "^Bash$"
    assert "tools/agent_git_guard.sh" in entry["hooks"][0]["command"]
