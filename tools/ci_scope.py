#!/usr/bin/env python3
"""Select changed-input CI jobs and reject incomplete execution receipts."""

from __future__ import annotations

import argparse
import json
import os
import subprocess
from pathlib import Path

# The nightly database shard that runs each live test source. A pull request that edits one runs its
# shard; every other pull request to dev keeps the smoke alone. The money journal's own code counts too:
# only its shard runs the queries behind the money map.
_PERSISTENCE = "rust/crates/babylon-persistence/"
LIVE_TEST_SHARDS = {
    f"{_PERSISTENCE}src/runtime.rs": "runtime",
    f"{_PERSISTENCE}src/runtime/live_tests/city_pd_atomic.rs": "city_pd_atomic",
    f"{_PERSISTENCE}src/archive_revision/worker/live_tests/": "archive",
    f"{_PERSISTENCE}tests/observer_material_live/organizer.rs": "organizer",
    f"{_PERSISTENCE}tests/observer_material_live/state_opponent_history.rs": "city_pd_history",
    f"{_PERSISTENCE}tests/observer_material_live/state_opponent_nonwitness.rs": "city_pd_nonwitness",
    f"{_PERSISTENCE}src/money_journal": "money_journal",
    f"{_PERSISTENCE}tests/observer_material_live/money_journal": "money_journal",
    f"{_PERSISTENCE}tests/observer_material_live/payment_flows.rs": "money_journal",
    f"{_PERSISTENCE}tests/observer_material_live/recorded_labor.rs": "money_journal",
    f"{_PERSISTENCE}tests/observer_material_live/share_prices.rs": "money_journal",
    f"{_PERSISTENCE}tests/reader_role_live": "reader",
    "rust/crates/babylon-client/tests/dossier_cli_live": "client",
}


# A shard whose tests take longer than one job's limit runs as these jobs, each with that limit.
SPLIT_SHARDS = {"money_journal": ("money_journal", "money_journal_shipped")}

# Finished plans, specifications and reports, whatever their file type.
HISTORY = ("reports/", "project/", "specs/", "openwiki/", "design/mockups/", ".design-sync/", "ai/")


def live_shards(paths: list[str]) -> list[str]:
    """The shards whose own tests these paths edit, each once, in the table's order."""
    edited = (
        job
        for source, shard in LIVE_TEST_SHARDS.items()
        if any(path.startswith(source) for path in paths)
        for job in SPLIT_SHARDS.get(shard, (shard,))
    )
    return list(dict.fromkeys(edited))


def scope(paths: list[str], *, full: bool) -> dict[str, bool]:
    """Unknown executable inputs run every lane; prose alone needs static checks."""
    selected = dict.fromkeys(("rust", "python", "postgres"), full)
    for path in paths:
        if path.startswith((".github/", ".mise/")) or path in {
            ".mise.toml",
            "mise.lock",
            ".pre-commit-config.yaml",
            "tools/ci_scope.py",
        }:
            selected = dict.fromkeys(selected, True)
        elif path.startswith("rust/"):
            selected["rust"] = True
            selected["postgres"] = True
        elif path.startswith(
            ("docker/", "contracts/", "content/", "src/babylon/data/")
        ) or path.startswith("docker-compose"):
            selected = dict.fromkeys(selected, True)
        elif path in {
            # It chooses which Rust tests a PR runs, so a change to it must run them.
            "tools/rust_test_report.py",
            "tests/unit/tools/test_rust_test_report.py",
        }:
            selected["rust"] = True
            selected["python"] = True
        elif path.endswith(".py") or path in {"pyproject.toml", "uv.lock", ".python-version"}:
            selected["python"] = True
            if path.startswith("tools/"):
                selected["postgres"] = True
        elif path.endswith((".md", ".rst")):
            continue
        elif path.startswith(("docs/", "reports/", "project/", "specs/", "openwiki/")) and (
            path.endswith((".png", ".jpg", ".jpeg", ".webp", ".pdf"))
        ):
            continue
        elif path.startswith(HISTORY) and not path.startswith("ai/decisions/"):
            # No Rust source, content or database test reads these. Some Python tests do.
            selected["python"] = True
        else:
            selected = dict.fromkeys(selected, True)
    return {"full": full, **selected}


def verify_results(plan: dict[str, bool], results: dict[str, str]) -> None:
    """Only explicitly unselected jobs may skip; failed prerequisites never pass."""
    expected = {
        "scope": True,
        "fast-gate": True,
        "ceremony-gate": True,
        "gitleaks": True,
        "trivy-config": True,
        "rust-lint": plan["rust"],
        "rust-gate": plan["rust"],
        "test-unit": plan["python"],
        "security": plan["python"],
        "pg-integration-shards": plan["postgres"],
    }
    unexpected = results.keys() - expected.keys()
    if unexpected:
        raise ValueError(f"unexpected job receipts: {', '.join(sorted(unexpected))}")
    failures = [
        f"{job}: expected {'success' if required else 'skipped'}, got {results.get(job, 'missing')}"
        for job, required in expected.items()
        if results.get(job) != ("success" if required else "skipped")
    ]
    if failures:
        raise ValueError("; ".join(failures))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--verify", action="store_true")
    args = parser.parse_args()
    if args.verify:
        needs = json.loads(os.environ["CI_NEEDS"])
        plan = json.loads(needs["scope"]["outputs"]["plan"])
        verify_results(plan, {job: result["result"] for job, result in needs.items()})
        print("Every selected CI job passed.")
        return
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    event_name = os.environ["GITHUB_EVENT_NAME"]
    # A schedule event reaches this workflow only through the nightly full-suite caller.
    full = (
        event_name in {"workflow_dispatch", "schedule"}
        or event.get("pull_request", {}).get("base", {}).get("ref") == "main"
    )
    paths: list[str] = []
    if not full:
        if event_name == "pull_request":
            base = event["pull_request"]["base"]["sha"]
            head = event["pull_request"]["head"]["sha"]
            revision = f"{base}...{head}"
        elif event_name == "push":
            base, head = event["before"], event["after"]
            if set(base) == {"0"}:
                full = True
            revision = f"{base}..{head}"
        else:
            raise ValueError(f"unsupported CI event {event_name!r}")
        if not full:
            changed = subprocess.run(
                ["git", "diff", "--name-only", "--no-renames", "-z", revision],
                check=True,
                capture_output=True,
            )
            paths = [os.fsdecode(path) for path in changed.stdout.split(b"\0") if path]
    plan = scope(paths, full=full)
    focus = ["runtime_smoke", *live_shards(paths)]
    if full:
        focus += [
            "reference_integrity",
            "runtime",
            "archive",
            "reader",
            "client",
            "money_journal",
            "organizer",
            "city_pd_atomic",
            "city_pd_history",
            "city_pd_nonwitness",
            "money_journal_shipped",
        ]
    # A merge has its pull request's tree, which ran every test but the slow ones: here those run too.
    every_rust_test = full or event_name == "push"
    outputs = {
        **plan,
        "every-rust-test": every_rust_test,
        "plan": json.dumps(plan),
        "pg-matrix": json.dumps({"focus": focus}),
    }
    with Path(os.environ["GITHUB_OUTPUT"]).open("a") as output:
        for key, value in outputs.items():
            output.write(f"{key}={json.dumps(value) if isinstance(value, bool) else value}\n")
    print(json.dumps({"plan": plan, "changed_paths": paths, "postgres_focus": focus}, indent=2))


if __name__ == "__main__":
    main()
