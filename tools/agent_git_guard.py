#!/usr/bin/env python3
"""Agent harness guard: no bypassed hooks, and the wiring gate before commit and push.

Claude Code and Codex call this as a PreToolUse hook on their Bash tool
(``.claude/settings.json``, ``.codex/hooks.json``, through
``tools/agent_git_guard.sh``). It reads the hook's JSON on stdin and:

* blocks ``git commit --no-verify`` / ``-n``, ``git push --no-verify``,
  a ``SKIP=`` override of pre-commit hooks, and any ``core.hooksPath``
  override, because each skips the gate;
* before ``git commit``, runs the wiring gate over the working tree when the
  checkout has no installed pre-commit hook (an installed hook runs it on
  the exact staged content);
* before ``git push``, always runs the wiring gate.

Blocking is exit code 2 with the reason on stderr, which both harnesses show
to the agent. Any other command passes untouched (exit 0). Stdlib only.
See docs/agents/wiring-gate.md.
"""

from __future__ import annotations

import json
import os
import re
import shlex
import subprocess
import sys
from collections.abc import Iterator, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Final

REPOSITORY_ROOT: Final = Path(__file__).resolve().parents[1]
BLOCK: Final = 2
DOC: Final = "docs/agents/wiring-gate.md"
# Shell control operators that start a new simple command.
SEPARATOR: Final = re.compile(r"&&|\|\||[;&|\n()]|\$\(|`")
ASSIGNMENT: Final = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*=")
# pre-commit skips the hook ids listed in SKIP, however it is set.
SKIP_ASSIGNMENT: Final = re.compile(r"(?:^|[\s;&|(])SKIP=[^\s;&|)]")
# git's global options that take a separate value.
GIT_VALUE_OPTIONS: Final = frozenset({"-C", "-c", "--git-dir", "--work-tree", "--namespace"})
# Short commit options whose value follows (attached or as the next word).
COMMIT_VALUE_LETTERS: Final = frozenset("mFCctS")
COMMIT_VALUE_WORDS: Final = frozenset(
    {
        "--message",
        "--file",
        "--reuse-message",
        "--reedit-message",
        "--template",
        "--author",
        "--date",
        "--fixup",
        "--squash",
        "--cleanup",
        "--trailer",
        "--pathspec-from-file",
    }
)


@dataclass(frozen=True)
class GitCall:
    """One ``git`` invocation found in a shell command."""

    subcommand: str
    arguments: tuple[str, ...]
    configs: tuple[str, ...] = ()


def _words(segment: str) -> list[str]:
    try:
        return shlex.split(segment, comments=True)
    except ValueError:
        return segment.split()


def _simple_commands(command: str) -> Iterator[list[str]]:
    """Split on shell control operators, keeping quoted text intact."""
    command = command.replace("`", " ; ")
    try:
        lexer = shlex.shlex(command, posix=True, punctuation_chars=";&|()\n")
        lexer.whitespace_split = True
        lexer.commenters = "#"
        tokens = list(lexer)
    except ValueError:
        for segment in SEPARATOR.split(command):
            if words := _words(segment):
                yield words
        return
    current: list[str] = []
    for token in tokens:
        if token and set(token) <= set(";&|()\n"):
            if current:
                yield current
            current = []
        else:
            current.append(token)
    if current:
        yield current


def git_calls(command: str) -> list[GitCall]:
    """Return every ``git`` invocation in a shell command, with its context."""
    calls = []
    for words in _simple_commands(command):
        index = 0
        while index < len(words) and (
            ASSIGNMENT.match(words[index])
            or words[index] in {"env", "command", "exec", "nice", "time", "sudo"}
        ):
            index += 1
        if index >= len(words) or Path(words[index]).name != "git":
            continue
        index += 1
        configs = []
        while index < len(words) and words[index].startswith("-"):
            option = words[index]
            if option in GIT_VALUE_OPTIONS and index + 1 < len(words):
                if option == "-c":
                    configs.append(words[index + 1])
                index += 2
            else:
                if option.startswith("--config-env") or option.startswith("-c"):
                    configs.append(option)
                index += 1
        if index >= len(words):
            continue
        calls.append(GitCall(words[index], tuple(words[index + 1 :]), tuple(configs)))
    return calls


def commit_skips_hooks(arguments: Sequence[str]) -> bool:
    """Whether ``git commit`` arguments include ``--no-verify`` or ``-n``."""
    skip_next = False
    for argument in arguments:
        if skip_next:
            skip_next = False
            continue
        if argument == "--":
            return False
        if argument == "--no-verify":
            return True
        if argument in COMMIT_VALUE_WORDS:
            skip_next = True
            continue
        if argument.startswith("--") or not argument.startswith("-") or argument == "-":
            continue
        letters = argument[1:]
        for position, letter in enumerate(letters):
            if letter == "n":
                return True
            if letter in COMMIT_VALUE_LETTERS:
                skip_next = position == len(letters) - 1
                break
    return False


def bypass_reason(call: GitCall, command: str) -> str | None:
    """Why this git call, in ``command``, would skip the gate, or ``None``."""
    if call.subcommand not in {"commit", "push", "config"}:
        return None
    if call.subcommand == "config":
        if any("hookspath" in argument.lower() for argument in call.arguments):
            return "it changes core.hooksPath, which disconnects the repository's hooks"
        return None
    if any("hookspath" in config.lower() for config in call.configs):
        return "it overrides core.hooksPath, which skips the repository's hooks"
    if SKIP_ASSIGNMENT.search(command):
        return "SKIP= tells pre-commit to skip hooks"
    if call.subcommand == "commit" and commit_skips_hooks(call.arguments):
        return "--no-verify (-n) skips the pre-commit hooks"
    if call.subcommand == "push" and "--no-verify" in call.arguments:
        return "--no-verify skips the pre-push hooks"
    return None


def pre_commit_hook_installed(root: Path) -> bool:
    """Whether the checkout's Git pre-commit hook is the pre-commit framework's."""
    try:
        hooks = subprocess.run(  # noqa: S603 -- fixed git executable
            ["git", "rev-parse", "--path-format=absolute", "--git-path", "hooks"],  # noqa: S607
            cwd=root,
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
        return "pre_commit" in (Path(hooks) / "pre-commit").read_text(errors="replace")
    except (OSError, subprocess.CalledProcessError):
        return False


def run_gate(root: Path, scope: str) -> tuple[int, str]:
    """Run the wiring gate's hook entry and return its exit code and output."""
    completed = subprocess.run(  # noqa: S603 -- the repository's own gate
        [sys.executable, str(root / "tools" / "wiring_gate.py"), "hook", "--scope", scope],
        cwd=root,
        env={**os.environ, "NO_COLOR": "1"},
        capture_output=True,
        text=True,
        check=False,
    )
    return completed.returncode, completed.stdout + completed.stderr


def decide(command: str, root: Path) -> tuple[int, str]:
    """Return the hook's exit code and stderr for one Bash command."""
    calls = git_calls(command)
    for call in calls:
        reason = bypass_reason(call, command)
        if reason is not None:
            return BLOCK, (
                f"BLOCKED: `git {call.subcommand}` here would bypass the wiring gate: {reason}.\n"
                "Agents may not skip repository hooks. Fix what the gate reports and run the "
                f"command without the bypass. See {DOC}.\n"
            )
    subcommands = {call.subcommand for call in calls}
    gate_scope = None
    if "push" in subcommands:
        gate_scope = "all"
    elif "commit" in subcommands and not pre_commit_hook_installed(root):
        gate_scope = "worktree"
    if gate_scope is None:
        return 0, ""
    code, output = run_gate(root, gate_scope)
    if code == 0:
        return 0, ""
    verb = "push" if gate_scope == "all" else "commit"
    return BLOCK, (
        f"{output.rstrip()}\n\nBLOCKED: the wiring gate refused this git {verb}. Fix the items "
        f"above and run it again; never add --no-verify. See {DOC}.\n"
    )


def main() -> int:
    try:
        payload = json.load(sys.stdin)
    except ValueError:
        return 0
    tool_input = payload.get("tool_input") if isinstance(payload, dict) else None
    command = tool_input.get("command") if isinstance(tool_input, dict) else None
    if not isinstance(command, str) or "git" not in command:
        return 0
    try:
        code, message = decide(command, REPOSITORY_ROOT)
    except Exception as error:  # noqa: BLE001 -- fail closed for commit and push only
        if not re.search(r"\bgit\b.*\b(commit|push)\b", command, re.DOTALL):
            return 0
        code, message = BLOCK, f"BLOCKED: the git guard failed ({error!r}); see {DOC}.\n"
    if message:
        sys.stderr.write(message)
    return code


if __name__ == "__main__":
    sys.exit(main())
