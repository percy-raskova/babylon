"""The pin gate refuses each kind of fetch that broke, or would break, an installation."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest
from tools import check_dependency_pins as pins

SHA, OTHER_SHA = "a" * 40, "b" * 40
DIGEST = "sha256:" + "c" * 64
CLEAN = {
    ".github/workflows/ci.yml": f"      - uses: actions/checkout@{SHA} # v7\n",
    ".github/actions/build/action.yml": f"    - uses: actions/checkout@{SHA} # v7\n",
    ".github/dependabot.yml": (
        "updates:\n"
        "  - {package-ecosystem: github-actions, directories: [/, /.github/actions/*]}\n"
        "  - {package-ecosystem: docker, directory: /docker/db}\n"
        "  - {package-ecosystem: cargo, directory: /rust}\n"
        "  - {package-ecosystem: uv, directory: /}\n"
        "  - {package-ecosystem: pre-commit, directory: /}\n"
    ),
    ".pre-commit-config.yaml": (
        "repos:\n  - {repo: https://github.com/rhysd/actionlint, rev: v1.7.12}\n"
    ),
    "uv.lock": '[[package]]\nname = "ruff"\n',
    "docker/db/Dockerfile": (
        f"FROM postgis/postgis:17@{DIGEST} AS build\n"
        f"ADD --checksum={DIGEST} \\\n    https://example.org/a.tar.gz /tmp/\n"
        f"FROM postgis/postgis:17@{DIGEST}\n"
        "COPY --from=build /a /a\n"
        "RUN set -eux; apk upgrade --no-cache; apk add --no-cache su-exec\n"
    ),
    pins.DOWNLOAD_COMPOSE: (
        "services:\n  db:\n    image: '@DATABASE_IMAGE@'\n    pull_policy: never\n"
    ),
}


def tree(root: Path, changes: dict[str, str]) -> Path:
    for name, text in (CLEAN | changes).items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)
    subprocess.run(["git", "init", "--quiet"], cwd=root, check=True)
    return root


def test_the_repository_and_the_clean_example_pass(tmp_path: Path) -> None:
    assert pins.faults(pins.ROOT) == []
    assert pins.faults(tree(tmp_path, {})) == []


@pytest.mark.parametrize(
    ("name", "text", "fault"),
    [
        (".github/workflows/ci.yml", "- uses: actions/checkout@v7\n", "full commit SHA"),
        (
            ".github/actions/build/action.yml",
            f"- uses: actions/checkout@{OTHER_SHA} # v6\n",
            "an update missed one",
        ),
        (".github/workflows/x.yml", "  DEBIAN_IMAGE: debian:trixie\n", "sha256 digest"),
        ("docker-compose.yml", "services: {db: {image: 'postgres:17'}}\n", "sha256 digest"),
        ("docker/db/Dockerfile", "FROM postgis/postgis:17-3.5-alpine\n", "sha256 digest"),
        (
            "docker/db/Dockerfile",
            f"FROM a@{DIGEST}\nADD https://example.org/a.tar.gz /tmp/\n",
            "--checksum",
        ),
        # The first release run of 2026-12-23: Alpine had deleted the exact revision.
        (
            "docker/db/Dockerfile",
            f'FROM a@{DIGEST}\nRUN apk add --no-cache "su-exec=0.3-r0" \\\n  "musl=1.2.6-r2"\n',
            "musl=1.2.6-r2 is an exact system package version",
        ),
        ("tools/setup.sh", "sudo apt-get install -y libpq5=17.2-1\n", "exact system package"),
        (".mise.toml", 'run = "npx markdownlint"\n', "whatever is newest"),
        ("tools/setup.sh", "cargo install --locked cargo-nextest\n", "whatever is newest"),
        # The publisher of City PD's model replaced the file behind this kind of address.
        (
            "tools/fetch.py",
            'URL = "https://huggingface.co/a/b/resolve/main/model.gguf"\n',
            "moves with its publisher",
        ),
        (
            pins.DOWNLOAD_COMPOSE,
            "services:\n  db:\n    build: ../docker/db\n",
            "must not build on the player's computer",
        ),
        (
            pins.DOWNLOAD_COMPOSE,
            "services:\n  db:\n    image: '@DATABASE_IMAGE@'\n",
            "pull_policy: never",
        ),
        (
            ".pre-commit-config.yaml",
            "repos:\n  - {repo: https://github.com/astral-sh/ruff-pre-commit, rev: v0.16.6}\n",
            "pinned in uv.lock too",
        ),
        (
            ".pre-commit-config.yaml",
            "repos:\n  - {repo: https://github.com/rhysd/actionlint, rev: main}\n",
            "must name a release",
        ),
        (
            ".github/actions/new/nested.yml",
            f"- uses: actions/checkout@{SHA}\n",
            None,
        ),
        (
            "tools/image/Dockerfile",
            f"FROM a@{DIGEST}\n",
            "docker updates do not cover /tools/image",
        ),
    ],
)
def test_each_fault_is_named(tmp_path: Path, name: str, text: str, fault: str | None) -> None:
    found = pins.faults(tree(tmp_path, {name: text}))
    if fault is None:
        assert found == []
    else:
        assert any(fault in line and name.split("/")[0] in line for line in found), found


def test_an_action_that_dependabot_cannot_see_is_a_fault(tmp_path: Path) -> None:
    config = CLEAN[".github/dependabot.yml"].replace(
        "directories: [/, /.github/actions/*]", "directory: /"
    )
    assert pins.faults(tree(tmp_path, {".github/dependabot.yml": config})) == [
        ".github/dependabot.yml: the github-actions updates do not cover /.github/actions/build"
    ]


def test_minimum_versions_and_messages_are_not_faults(tmp_path: Path) -> None:
    script = (
        'apk add "zlib>=1.3.2-r1"\n'
        "apt-get install -y -o Dpkg::Use-Pty=0 libpq5\n"
        'echo "Install it with: cargo install tree-sitter-cli"\n'
        "cargo install --locked --version 0.9.143 cargo-nextest\n"
    )
    assert pins.faults(tree(tmp_path, {"tools/setup.sh": script})) == []
