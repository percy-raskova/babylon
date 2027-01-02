"""The Debian package installs the qualified download and leaves accounts and saves alone."""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path

import pytest
from tools.release import package_deb as package
from tools.release import package_linux

IMAGE = "babylon-postgres:0123456789abcdef"


def field(deb: Path, name: str) -> str:
    return subprocess.run(
        ["dpkg-deb", "--field", str(deb), name], check=True, capture_output=True, text=True
    ).stdout.strip()


@pytest.fixture
def download(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    monkeypatch.setattr(package, "required_libc", lambda _binaries: "libc6 (>= 2.39)")
    tree = tmp_path / "source" / "babylon-0.4.0-linux-x86_64"
    (tree / "bin").mkdir(parents=True)
    (tree / "notices").mkdir()
    for name in package_linux.BINARIES:
        (tree / "bin" / name).write_bytes(b"fixture executable")
        (tree / "bin" / name).chmod(0o755)
    (tree / "babylon").write_text("#!/usr/bin/env python3\n")
    (tree / "babylon").chmod(0o755)
    (tree / "README.md").write_text("the guide\n")
    (tree / "notices/LICENSING.md").write_text("the licences\n")
    release = {"version": "0.4.0", "database_image": IMAGE}
    (tree / "release.json").write_text(json.dumps(release))
    archive = tmp_path / "babylon-0.4.0-linux-x86_64.tar.gz"
    package_linux.archive_tree(tree, archive, 1_700_000_000)
    return archive


def test_the_package_holds_the_download_at_one_read_only_place(
    tmp_path: Path, download: Path
) -> None:
    deb = package.build(download, tmp_path / "out")

    assert deb.name == "babylon_0.4.0_amd64.deb"
    assert (deb.parent / (deb.name + ".sha256")).read_text() == (
        f"{package_linux.digest(deb)}  {deb.name}\n"
    )
    assert (field(deb, "Version"), field(deb, "Architecture")) == ("0.4.0", "amd64")
    installed = tmp_path / "installed"
    subprocess.run(["dpkg-deb", "--extract", str(deb), str(installed)], check=True)
    assert os.readlink(installed / "usr/bin/babylon") == "../lib/babylon/babylon"
    assert (installed / "usr/bin/babylon").read_text() == "#!/usr/bin/env python3\n"
    assert (installed / "usr/lib/babylon/bin/babylon-client").stat().st_mode & 0o777 == 0o755
    assert (installed / "usr/lib/babylon/README.md").stat().st_mode & 0o777 == 0o644
    entry = (installed / "usr/share/applications/babylon.desktop").read_text()
    assert "Exec=/usr/bin/babylon --from-menu\n" in entry
    # A first launch downloads for minutes, so the menu entry keeps a window that shows it.
    assert "Terminal=true\n" in entry
    assert (installed / "usr/share/icons/hicolor/256x256/apps/babylon.png").is_file()
    assert (installed / "usr/share/doc/babylon/copyright").read_text() == "the licences\n"
    listing = subprocess.run(
        ["dpkg-deb", "--contents", str(deb)], check=True, capture_output=True, text=True
    ).stdout
    assert all(" root/root " in line for line in listing.splitlines())


def test_the_same_download_builds_the_same_package(tmp_path: Path, download: Path) -> None:
    first = package.build(download, tmp_path / "first")
    second = package.build(download, tmp_path / "second")
    assert first.read_bytes() == second.read_bytes()
    with pytest.raises(ValueError, match="refusing to overwrite"):
        package.build(download, tmp_path / "first")


def test_the_package_asks_apt_for_docker_and_the_desktop_libraries(
    tmp_path: Path, download: Path
) -> None:
    deb = package.build(download, tmp_path / "out")
    depends = field(deb, "Depends").split(", ")
    assert depends[0] == "libc6 (>= 2.39)"
    # The first name of each is Debian 13's: apt takes it where it exists.
    assert "python3-tk" in depends
    assert field(deb, "Recommends") == "pulseaudio-utils"
    names = {dependency.split(" ")[0] for dependency in depends}
    assert {"docker.io", "docker-cli", "docker-compose", "python3", "libpq5"} <= names
    # Debian 13's docker.io 26 has no `docker` command, so it must not stand in for docker-cli.
    assert "docker-cli | docker-ce-cli | docker.io (>= 27)" in depends
    # A bare Debian has no certificates. Optional downloads use HTTPS.
    assert {"ca-certificates", "libstdc++6", "libgcc-s1", "libgomp1", "libvulkan1"} <= names
    assert {"libasound2t64", "libvulkan1", "mesa-vulkan-drivers"} <= names


def test_a_changed_download_is_refused(tmp_path: Path, download: Path) -> None:
    download.write_bytes(download.read_bytes() + b"x")
    with pytest.raises(ValueError, match="checksum"):
        package.build(download, tmp_path / "out")


def test_the_package_changes_no_account_and_removing_it_keeps_saves(
    tmp_path: Path, download: Path
) -> None:
    deb = package.build(download, tmp_path / "out")
    scripts = tmp_path / "control"
    subprocess.run(["dpkg-deb", "--control", str(deb), str(scripts)], check=True)
    assert {path.name for path in scripts.iterdir()} == {"control", "md5sums", "prerm"}

    # A stand-in for Docker records what removal does to this version's containers and another's.
    commands = tmp_path / "commands"
    docker = tmp_path / "bin/docker"
    docker.parent.mkdir()
    docker.write_text(
        "#!/bin/sh\n"
        f'echo "$*" >> {commands}\n'
        'if [ "$1" = ps ]; then\n'
        "    echo 'aaa babylon-preview-v2-1000-0-4-0'\n"
        "    echo 'bbb babylon-preview-v2-1000-0-5-0'\n"
        "    echo 'ddd babylon-preview-1000-0-4-0'\n"
        "    echo 'ccc someone-elses-project'\n"
        "fi\n"
    )
    docker.chmod(0o755)
    environment = {"PATH": f"{docker.parent}:/usr/bin:/bin"}
    subprocess.run([str(scripts / "prerm"), "remove"], check=True, env=environment)
    assert commands.read_text().splitlines()[1:] == [
        "stop --time 60 aaa",
        "rm aaa",
        f"image rm {IMAGE}",
    ]
    assert "volume" not in commands.read_text()
    commands.unlink()
    subprocess.run([str(scripts / "prerm"), "failed-upgrade"], check=True, env=environment)
    assert not commands.exists()


def test_the_c_library_requirement_is_read_from_the_programs(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def listing(command: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
        newest = "GLIBC_2.39" if command[-1].endswith("client") else "GLIBC_2.4"
        return subprocess.CompletedProcess(command, 0, f"Name: GLIBC_2.34\n  Name: {newest}\n", "")

    monkeypatch.setattr(subprocess, "run", listing)
    assert (
        package.required_libc([tmp_path / "babylon-client", tmp_path / "babylon-runtime"])
        == "libc6 (>= 2.39)"
    )
