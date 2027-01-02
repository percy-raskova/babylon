#!/usr/bin/env python3
"""Build the Debian package from the qualified native download (ADR390).

The package installs the unpacked download, byte for byte, at one read-only place. It adds a command, a
menu entry and the names of the system packages the game needs, so `apt` brings those in. It changes no
account and starts no service.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.release.package_linux import (  # noqa: E402
    BINARIES,
    DATABASE_IMAGE_PATTERN,
    VERSION_PATTERN,
    copy_file,
    digest,
)

DISTRIBUTION = ROOT / "tools/release/distribution"
INSTALL_ROOT = Path("usr/lib/babylon")
# Debian 13's package names, with the names that Ubuntu 24.04 and Docker's own repository use as
# alternatives. `docker-compose` is Compose 2 on Debian 13; Ubuntu's package of that name is the old one.
DEPENDS = (
    "python3 (>= 3.12)",
    "python3-tk",
    # The optional models download over HTTPS and share a C++ runtime.
    "ca-certificates",
    "libstdc++6",
    "libgcc-s1",
    "libpq5",
    "docker.io | docker-ce",
    # Debian ships the `docker` command apart from docker.io, Ubuntu inside it. apt counts a docker.io
    # that it installs anyway, so an open alternative would leave Debian without the command.
    "docker-cli | docker-ce-cli | docker.io (>= 27)",
    "docker-compose (>= 2) | docker-compose-v2 | docker-compose-plugin",
    "libasound2t64 | libasound2",
    "libudev1",
    "libgomp1",
    "libssl3t64 | libssl3",
    "libwayland-client0",
    "libxkbcommon0",
    "libxkbcommon-x11-0",
    "libx11-6",
    "libxi6",
    "libxrandr2",
    "libxcursor1",
    "libvulkan1",
    "mesa-vulkan-drivers | vulkan-icd",
)


def required_libc(binaries: list[Path]) -> str:
    """The newest C library version that any of the programs names."""
    versions = {(2, 34)}
    for binary in binaries:
        listing = subprocess.run(
            ["readelf", "--version-info", "--wide", str(binary)],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
        versions.update(
            (int(major), int(minor))
            for major, minor in re.findall(r"\bGLIBC_([0-9]+)\.([0-9]+)", listing)
        )
    major, minor = max(versions)
    return f"libc6 (>= {major}.{minor})"


def unpack(archive_path: Path, destination: Path) -> tuple[Path, int]:
    """Check the download against its checksum file and unpack it; its folder and its timestamp."""
    checksum = archive_path.with_name(archive_path.name + ".sha256")
    if checksum.read_text(encoding="ascii") != f"{digest(archive_path)}  {archive_path.name}\n":
        raise ValueError("the download does not match its checksum file")
    with tarfile.open(archive_path) as archive:
        first = archive.next()
        if first is None or not first.isdir() or "/" in first.name:
            raise ValueError("the download must hold one folder")
        timestamp = int(first.mtime)
        archive.extractall(destination, filter="data")
    return destination / first.name, timestamp


def control(version: str, libc: str, installed_kib: int) -> str:
    return "\n".join(
        (
            "Package: babylon",
            f"Version: {version}",
            "Architecture: amd64",
            "Section: games",
            "Priority: optional",
            "Maintainer: Babylon project <percy-raskova@users.noreply.github.com>",
            "Homepage: https://github.com/percy-raskova/babylon",
            f"Installed-Size: {installed_kib}",
            f"Depends: {', '.join((libc, *DEPENDS))}",
            "Recommends: pulseaudio-utils",
            "Description: strategy game of organizing in a working national economy",
            " You lead an organization in Wayne County, Michigan. Each turn is a four-week",
            " period: organize workplaces, call strikes, stand candidates and meet the police.",
            " .",
            " Saves live in a local Docker database. Your account needs access to Docker; the",
            " game says how to allow it when it is missing.",
            "",
        )
    )


def lay_out(tree: Path, staging: Path) -> str:
    """Lay the unpacked download out as the package's files; the package's version."""
    release = json.loads((tree / "release.json").read_text(encoding="utf-8"))
    version, image = release["version"], release["database_image"]
    if not isinstance(image, str) or re.fullmatch(DATABASE_IMAGE_PATTERN, image) is None:
        raise ValueError("the download has no database image")
    if not isinstance(version, str) or re.fullmatch(VERSION_PATTERN, version) is None:
        raise ValueError("the download has no canonical version")
    installed = staging / INSTALL_ROOT
    installed.parent.mkdir(parents=True)
    shutil.copytree(tree, installed)
    command = staging / "usr/bin/babylon"
    command.parent.mkdir(parents=True)
    command.symlink_to("../lib/babylon/babylon")
    copy_file(DISTRIBUTION / "babylon.desktop", staging / "usr/share/applications/babylon.desktop")
    copy_file(
        DISTRIBUTION / "babylon.png",
        staging / "usr/share/icons/hicolor/256x256/apps/babylon.png",
    )
    documents = staging / "usr/share/doc/babylon"
    copy_file(tree / "README.md", documents / "README.md")
    copy_file(tree / "notices/LICENSING.md", documents / "copyright")
    files = sorted(path for path in staging.rglob("*") if path.is_file() and not path.is_symlink())
    debian = staging / "DEBIAN"
    debian.mkdir()
    size = sum(path.stat().st_size for path in files) // 1024 + 1
    libc = required_libc([installed / "bin" / name for name in BINARIES])
    (debian / "control").write_text(control(version, libc, size), encoding="utf-8")
    # Debian's own `dpkg --verify` reads MD5 sums; SHA256SUMS inside the download stays the release check.
    (debian / "md5sums").write_text(
        "".join(
            f"{hashlib.md5(path.read_bytes(), usedforsecurity=False).hexdigest()}  "
            f"{path.relative_to(staging).as_posix()}\n"
            for path in files
        ),
        encoding="utf-8",
    )
    prerm = (DISTRIBUTION / "prerm").read_text(encoding="utf-8")
    (debian / "prerm").write_text(
        prerm.replace("@PROJECT_VERSION@", version.replace(".", "-")).replace(
            "@DATABASE_IMAGE@", image
        ),
        encoding="utf-8",
    )
    for path in staging.rglob("*"):
        if path.is_symlink():
            continue
        executable = path.is_dir() or path.stat().st_mode & 0o100 or path == debian / "prerm"
        path.chmod(0o755 if executable else 0o644)
    return version


def build(archive_path: Path, output: Path) -> Path:
    """Build `babylon_<version>_amd64.deb` and its checksum file beside it."""
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".deb-", dir=output) as temporary:
        work = Path(temporary)
        tree, timestamp = unpack(archive_path, work / "download")
        staging = work / "package"
        staging.mkdir(mode=0o755)
        version = lay_out(tree, staging)
        package = output / f"babylon_{version}_amd64.deb"
        checksum = package.with_name(package.name + ".sha256")
        if package.exists() or checksum.exists():
            raise ValueError("refusing to overwrite an existing package")
        subprocess.run(
            [
                "dpkg-deb",
                "--root-owner-group",
                "--threads-max=4",
                "-Zzstd",
                "-z10",
                "--build",
                str(staging),
                str(package),
            ],
            check=True,
            env={**os.environ, "SOURCE_DATE_EPOCH": str(timestamp)},
            stdout=subprocess.DEVNULL,
        )
        package.chmod(0o644)
        checksum.write_text(f"{digest(package)}  {package.name}\n", encoding="ascii")
    return package


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path, help="the native download, beside its .sha256 file")
    parser.add_argument("--output-dir", type=Path, default=ROOT / "dist/release")
    args = parser.parse_args()
    try:
        print(build(args.archive.resolve(), args.output_dir.resolve()))
        return 0
    except (
        OSError,
        ValueError,
        KeyError,
        tarfile.TarError,
        subprocess.CalledProcessError,
    ) as error:
        print(f"Debian packaging refused: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
