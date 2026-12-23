#!/usr/bin/env python3
"""Hold everything that Babylon fetches to the rules in ``docs/agents/dependencies.md``.

Lock files hold the libraries, and ``tools/check_release_pins.sh`` holds the toolchain. This check covers
the rest: GitHub Actions, container images, system packages, tools that a script installs, the files that
a player's computer fetches, and whether Dependabot can see each file that holds a pin.

``mise run check:pins`` runs both, in ``mise run check`` and in CI's Repository Checks. Exit 0 is clean and
1 lists each fault with its fix.
"""

from __future__ import annotations

import re
import subprocess
import sys
import tomllib
from collections import defaultdict
from collections.abc import Iterator
from fnmatch import fnmatch
from pathlib import Path
from typing import Any, Final

import yaml

ROOT: Final = Path(__file__).resolve().parents[1]
DOWNLOAD_COMPOSE: Final = "tools/release/distribution/compose.yaml"
DATABASE_IMAGE: Final = "@DATABASE_IMAGE@"
USES: Final = re.compile(r"^\s*(?:-\s+)?uses:\s+([^\s#]+)", re.MULTILINE)
COMMIT: Final = re.compile(r"[0-9a-f]{40}")
PINNED_IMAGE: Final = re.compile(r"(?P<name>[a-z0-9./_-]+)(?::[\w.-]+)?@sha256:[0-9a-f]{64}")
WORKFLOW_IMAGE: Final = re.compile(
    r"^[ \t]*(?:\w*_IMAGE|image):[ \t]+['\"]?([^\s'\"#]+)", re.MULTILINE
)
SYSTEM_INSTALL: Final = re.compile(r"\b(?:apk\s+add|apt(?:-get)?\s+install)\b[^;&|]*")
EXACT_SYSTEM_PACKAGE: Final = re.compile(r"(?<![\w$-])[a-z0-9][\w.+-]*=[\w.:~+-]+")
TOOL_INSTALL: Final = re.compile(
    r"^(?!\s*(?:#|echo\b)).*?\b(npx|uvx|cargo install|pip3? install|npm install)\b(.*)$",
    re.MULTILINE,
)
VERSIONED: Final = re.compile(r"(?:@|==|--version[ =])v?\d+(?:\.\d+)+")
MOVING_ADDRESS: Final = re.compile(
    r"https?://[^\s\"'<>)]*(?:/resolve/(?:main|master)/|/releases/latest/|"
    r"githubusercontent\.com/[^/\s]+/[^/\s]+/(?:main|master|dev|HEAD)/)[^\s\"'<>)]*"
)


def tracked(root: Path) -> list[str]:
    """Every file that git would keep, tracked or new."""
    listed = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard"],
        cwd=root,
        check=True,
        capture_output=True,
        text=True,
    ).stdout.splitlines()
    return [name for name in listed if (root / name).is_file()]


def read(root: Path, name: str) -> str:
    return (root / name).read_text(encoding="utf-8")


def is_automation(name: str) -> bool:
    return fnmatch(name, ".github/*.yml") or fnmatch(name, ".github/*.yaml")


def is_dockerfile(name: str) -> bool:
    return Path(name).name.startswith("Dockerfile") or name.endswith(".Dockerfile")


def is_script(name: str) -> bool:
    return (
        is_automation(name)
        or is_dockerfile(name)
        or name == ".mise.toml"
        or name.startswith(".mise/")
        or (name.startswith("tools/") and name.endswith(".sh"))
    )


def action_faults(files: dict[str, str]) -> Iterator[str]:
    """Each action runs from one full commit, the same commit wherever it is used."""
    commits: dict[str, dict[str, set[str]]] = defaultdict(lambda: defaultdict(set))
    for name, text in files.items():
        if not is_automation(name):
            continue
        for reference in USES.findall(text):
            action, _, commit = reference.partition("@")
            if action.startswith("./"):
                continue
            if COMMIT.fullmatch(commit) is None:
                yield f"{name}: {reference} must name a full commit SHA"
                continue
            commits["/".join(action.split("/")[:2])][commit].add(name)
    for action, uses in sorted(commits.items()):
        if len(uses) > 1:
            places = "; ".join(f"{sha[:9]} in {', '.join(sorted(at))}" for sha, at in uses.items())
            yield f"{action} has {len(uses)} pins, so an update missed one: {places}"


def image_faults(files: dict[str, str]) -> Iterator[str]:
    """Each container image is named by digest, the same digest wherever it is used."""
    digests: dict[str, set[str]] = defaultdict(set)

    def check(name: str, image: str) -> Iterator[str]:
        match = PINNED_IMAGE.fullmatch(image)
        if match is None:
            yield f"{name}: image {image} must name its sha256 digest"
        else:
            digests[match["name"]].add(image.rpartition("@")[2])

    for name, text in files.items():
        if is_dockerfile(name):
            stages = set(
                re.findall(r"^FROM\s+\S+\s+AS\s+(\S+)", text, re.MULTILINE | re.IGNORECASE)
            )
            for image in re.findall(r"^FROM\s+(\S+)", text, re.MULTILINE):
                if image != "scratch" and image not in stages:
                    yield from check(name, image)
            for fetch in re.findall(r"^ADD\s+((?:.*\\\n)*.*)", text, re.MULTILINE):
                if "://" in fetch and "--checksum=sha256:" not in fetch:
                    yield f"{name}: an ADD from the web must carry --checksum=sha256:"
        elif is_automation(name):
            for image in WORKFLOW_IMAGE.findall(text):
                if "${{" not in image:
                    yield from check(name, image)
        elif re.search(r"compose[\w.-]*\.ya?ml$", name):
            for service in (yaml.safe_load(text).get("services") or {}).values():
                image = service.get("image")
                if image is not None and image != DATABASE_IMAGE:
                    yield from check(name, image)
    for image, found in sorted(digests.items()):
        if len(found) > 1:
            yield f"image {image} has {len(found)} digests; use one"


def install_faults(files: dict[str, str]) -> Iterator[str]:
    """System packages carry no exact version; a tool that a script installs always does."""
    for name, text in files.items():
        if not is_script(name):
            continue
        joined = text.replace("\\\n", " ")
        for install in SYSTEM_INSTALL.findall(joined):
            for package in EXACT_SYSTEM_PACKAGE.findall(install):
                yield (
                    f"{name}: {package} is an exact system package version, which its publisher will"
                    " delete; take the release's current one, and ship the result finished"
                )
        for tool, rest in TOOL_INSTALL.findall(joined):
            if VERSIONED.search(rest) is None:
                yield f"{name}: `{tool}{rest.rstrip()}` installs whatever is newest; name a version"


def address_faults(files: dict[str, str]) -> Iterator[str]:
    """No script or program fetches from an address whose content its publisher moves."""
    for name, text in files.items():
        if is_script(name) or (
            name.startswith(("tools/", "rust/crates/")) and name.endswith(".py")
        ):
            for match in MOVING_ADDRESS.finditer(text):
                yield f"{name}: {match[0]} moves with its publisher; name one revision and its digest"


def player_faults(files: dict[str, str]) -> Iterator[str]:
    """A player's computer runs the finished database image and neither builds nor fetches one."""
    services = yaml.safe_load(files[DOWNLOAD_COMPOSE])["services"]
    for name, service in services.items():
        if "build" in service:
            yield f"{DOWNLOAD_COMPOSE}: {name} must not build on the player's computer"
        if service.get("image") != DATABASE_IMAGE or service.get("pull_policy") != "never":
            yield f"{DOWNLOAD_COMPOSE}: {name} must run {DATABASE_IMAGE} with pull_policy: never"


def hook_faults(files: dict[str, str]) -> Iterator[str]:
    """A commit hook names a release, and never pins a tool that uv.lock already pins."""
    name = ".pre-commit-config.yaml"
    locked = {package["name"] for package in tomllib.loads(files["uv.lock"])["package"]}
    for source in yaml.safe_load(files[name])["repos"]:
        address = source["repo"]
        if address in {"local", "meta"}:
            continue
        if re.fullmatch(r"v?\d+(?:\.\d+)+(?:-\d+)?", str(source["rev"])) is None:
            yield f"{name}: {address} must name a release, not {source['rev']}"
        tool = address.rstrip("/").rpartition("/")[2].removesuffix("-pre-commit")
        if tool in locked:
            yield f"{name}: {tool} is pinned in uv.lock too; run it with `uv run --frozen {tool}`"


def dependabot_faults(files: dict[str, str]) -> Iterator[str]:
    """Dependabot sees each file that holds a pin, or updates pass it by without a word."""
    name = ".github/dependabot.yml"
    watched: dict[str, list[str]] = defaultdict(list)
    for update in yaml.safe_load(files[name])["updates"]:
        folders: list[str] = update.get("directories") or [update["directory"]]
        watched[update["package-ecosystem"]] += [folder.strip("/") for folder in folders]
    needs: dict[str, set[str]] = {
        "github-actions": {
            str(Path(file).parent)
            for file, text in files.items()
            if fnmatch(file, ".github/actions/*/action.y*ml")
            and any(not action.startswith("./") for action in USES.findall(text))
        }
        | {""},
        "docker": {str(Path(file).parent) for file in files if is_dockerfile(file)},
        "cargo": {"rust"},
        "uv": {""},
        "pre-commit": {""},
    }
    for ecosystem, folders in needs.items():
        for folder in sorted(folders):
            if not any(fnmatch(folder, pattern) for pattern in watched[ecosystem]):
                yield f"{name}: the {ecosystem} updates do not cover /{folder}"


def faults(root: Path) -> list[str]:
    """Every fault in one tree."""
    names = [
        name
        for name in tracked(root)
        if is_script(name)
        or name.endswith((".py", ".yml", ".yaml"))
        and name.startswith((".github/", "tools/", "rust/crates/", "docker", ".pre-commit-config"))
        or name == "uv.lock"
    ]
    files = {name: read(root, name) for name in names}
    checks: Any = (
        action_faults,
        image_faults,
        install_faults,
        address_faults,
        player_faults,
        hook_faults,
        dependabot_faults,
    )
    return [fault for check in checks for fault in check(files)]


def main() -> int:
    found = faults(ROOT)
    for fault in found:
        print(f"check_dependency_pins: {fault}", file=sys.stderr)
    if found:
        print("The rules and the reasons: docs/agents/dependencies.md", file=sys.stderr)
        return 1
    print("check_dependency_pins: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
