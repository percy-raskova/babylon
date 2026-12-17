#!/usr/bin/env python3
"""The wiring gate: refuse a commit that leaves a subsystem unwired (ADR109, PER-97).

Two modes, both stdlib only:

``hook``
    The entry the pre-commit hook and the agent harness hooks call. It runs
    ``mise run check:wiring-gate`` with ``WIRING_GATE_SCOPE`` set, so every
    check later added to that task runs at commit time too. It refuses, and
    says how to install the toolchain, when ``mise`` is missing.

``wiring``
    One leg of ``check:wiring-gate``: the ``bsl-lint wiring`` check (registry
    plus floating ratchet). With ``WIRING_GATE_SCOPE=staged`` it runs only
    when a staged path (deletions included) is one the check reads; with
    ``worktree`` only when such a path is changed, staged or not; with
    ``all`` (the default) always. Findings print as a numbered list naming
    the file, the line and the fix. When the check cannot run, the leg
    refuses (fails closed).

Exit codes: 0 pass, 1 refused (findings or a check that could not run).
See docs/agents/wiring-gate.md.
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Final

REPOSITORY_ROOT: Final = Path(__file__).resolve().parents[1]
TASK: Final = "check:wiring-gate"
SCOPE_VARIABLE: Final = "WIRING_GATE_SCOPE"
SCOPES: Final = ("staged", "worktree", "all")
DOC: Final = "docs/agents/wiring-gate.md"
BSL_LINT: Final = ("cargo", "run", "-q", "-p", "bsl-lint", "--locked", "--", "wiring")
# Every input `bsl-lint wiring` reads: Rust sources and manifests, BSL rule
# files (content/ and rust/crates/*/content/), and the registry itself.
WIRING_INPUT: Final = re.compile(r"^(rust/.*\.(rs|toml|bsl)|content/.*\.bsl)$")
FINDING: Final = re.compile(r"^E-SENTINEL wiring: (?P<location>\S+) — (?P<rest>.*)$")
RULE: Final = "=" * 74
INSTALL_HINT: Final = (
    "Install the pinned toolchain, then commit again:\n"
    "  1. mise (https://mise.jdx.dev), then: mise install --locked\n"
    "  2. the Rust toolchain named in rust/rust-toolchain.toml:\n"
    "       rustup toolchain install "
    '"$(sed -n \'s/^channel = "\\(.*\\)"$/\\1/p\' rust/rust-toolchain.toml)"'
)


@dataclass(frozen=True)
class Problem:
    """One gating finding: where it is, what is wrong, how to fix it."""

    location: str
    what: str
    fix: str


def relevant(paths: Iterable[str]) -> list[str]:
    """Return the paths the wiring check reads, in order."""
    return [path for path in paths if WIRING_INPUT.match(path)]


def parse_findings(output: str) -> list[Problem]:
    """Read ``E-SENTINEL wiring`` lines into problems; other lines are ignored."""
    problems = []
    for line in output.splitlines():
        match = FINDING.match(line.strip())
        if match is None:
            continue
        # The wiring check's evidence is always `fix: ...`; a fix may itself
        # hold an em dash, so split at the first ` — fix: `.
        what, _, fix = match["rest"].partition(" — fix: ")
        problems.append(Problem(match["location"], what.strip(), fix.strip()))
    return problems


def render_refusal(problems: Sequence[Problem], raw: str) -> str:
    """Render the red refusal for a check that ran and found problems."""
    count = len(problems)
    lines = [
        RULE,
        f"✖ RED ALERT: COMMIT REFUSED. The wiring gate found {count} "
        f"problem{'s' if count != 1 else ''}.",
        "Every subsystem must reach the live game, or its rust/wiring.toml row",
        "must say why not, which Linear issue wires it in, and when.",
        RULE,
    ]
    for number, problem in enumerate(problems, start=1):
        lines += ["", f"  {number}. {problem.location}", f"     problem: {problem.what}"]
        if problem.fix:
            lines.append(f"     fix:     {problem.fix}")
    if not problems:
        lines += ["", "The check failed without a finding line. Its output:", raw.rstrip()]
    lines += [
        "",
        "Fix each item, `git add` the files (usually rust/wiring.toml), and commit again.",
        "Do not bypass this with --no-verify: CI runs the same check, and dev refuses",
        f"the merge. `mise run wiring:report` lists every row. Help: {DOC}",
        RULE,
    ]
    return "\n".join(lines) + "\n"


def render_cannot_run(reason: str, raw: str = "") -> str:
    """Render the red refusal for a check that could not run (fail closed)."""
    lines = [
        RULE,
        "✖ RED ALERT: COMMIT REFUSED. The wiring gate could not run, so it cannot",
        "prove this commit keeps the game wired.",
        RULE,
        "",
        f"Why: {reason}",
    ]
    if raw.strip():
        lines += ["", "Output:", raw.rstrip()[-4000:]]
    lines += ["", INSTALL_HINT, "", f"Help: {DOC}", RULE]
    return "\n".join(lines) + "\n"


def _git_paths(arguments: Sequence[str]) -> list[str]:
    completed = subprocess.run(  # noqa: S603 -- fixed git executable with repository-owned arguments
        ["git", *arguments],  # noqa: S607
        cwd=REPOSITORY_ROOT,
        capture_output=True,
        text=True,
        check=True,
    )
    return [line for line in completed.stdout.split("\0") if line]


def changed_paths(scope: str) -> list[str] | None:
    """Return the changed paths for ``scope``, or ``None`` for ``all``."""
    if scope == "all":
        return None
    staged = _git_paths(["diff", "--cached", "--name-only", "--no-renames", "-z"])
    if scope == "staged":
        return staged
    unstaged = _git_paths(["diff", "--name-only", "--no-renames", "-z"])
    untracked = _git_paths(["ls-files", "--others", "--exclude-standard", "-z"])
    return [*staged, *unstaged, *untracked]


def run_wiring(scope: str) -> int:
    """Run the wiring leg: skip when nothing it reads changed, else gate."""
    paths = changed_paths(scope)
    if paths is not None and not relevant(paths):
        return 0
    if shutil.which("cargo") is None:
        sys.stderr.write(render_cannot_run("`cargo` is not on PATH."))
        return 1
    completed = subprocess.run(  # noqa: S603 -- fixed cargo invocation
        BSL_LINT,
        cwd=REPOSITORY_ROOT / "rust",
        capture_output=True,
        text=True,
        check=False,
    )
    output = completed.stdout + completed.stderr
    if completed.returncode == 0:
        return 0
    if completed.returncode == 1:
        sys.stderr.write(render_refusal(parse_findings(completed.stdout), output))
        return 1
    sys.stderr.write(
        render_cannot_run(
            f"`{' '.join(BSL_LINT)}` (in rust/) exited {completed.returncode}.", output
        )
    )
    return 1


def run_hook(scope: str) -> int:
    """Run the whole ``check:wiring-gate`` task through mise, failing closed."""
    mise = shutil.which("mise")
    if mise is None:
        sys.stderr.write(render_cannot_run("`mise` is not on PATH."))
        return 1
    environment = {**os.environ, SCOPE_VARIABLE: scope}
    completed = subprocess.run(  # noqa: S603 -- the repository's own task runner
        [mise, "run", "--quiet", TASK],
        cwd=REPOSITORY_ROOT,
        env=environment,
        check=False,
    )
    return 0 if completed.returncode == 0 else 1


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("mode", choices=("hook", "wiring"))
    parser.add_argument(
        "--scope",
        choices=SCOPES,
        default=None,
        help=f"changed-path scope; defaults to ${SCOPE_VARIABLE}, then 'all'",
    )
    arguments = parser.parse_args(argv)
    scope = arguments.scope or os.environ.get(SCOPE_VARIABLE) or "all"
    if scope not in SCOPES:
        sys.stderr.write(render_cannot_run(f"{SCOPE_VARIABLE}={scope!r} is not one of {SCOPES}."))
        return 1
    if arguments.mode == "hook":
        return run_hook(scope)
    return run_wiring(scope)


if __name__ == "__main__":
    sys.exit(main())
