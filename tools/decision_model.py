#!/usr/bin/env python3
"""Fetch City PD's decision model and the program that runs it, each pinned by digest.

The model file is ten times the size of the game, so no download of the game carries it: the first launch
fetches it from its publisher, checks it and keeps it for every later version. When the publisher no longer
has the pinned file, the launch takes Babylon's own copy, held to the same digest. A fetch that is skipped, cut
off or refused never stops the game. City PD keeps its rotation until the files are complete, and the next
launch goes on from where the last one stopped.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import sys
import tarfile
import tempfile
import tomllib
import urllib.error
import urllib.request
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Final, TextIO

CHUNK: Final = 1 << 20
# Without one byte in this time the connection counts as lost.
STALL_SECONDS: Final = 60
# Room to leave on the player's disk beyond the files themselves.
SPARE_BYTES: Final = 1 << 30


# Where Babylon keeps its own copy of both files (ADR393): the one place that names it. The digest is part of
# each name there, so a new pin never replaces an old one.
COPIES: Final = "https://github.com/percy-raskova/babylon/releases/download/model-copies"
# The server says so for now, and the same address can work later.
PASSING_REFUSALS: Final = frozenset({408, 425, 429})


class DecisionModelError(RuntimeError):
    """The model could not be prepared, in words for the player."""


class PinnedFileGoneError(DecisionModelError):
    """An address answers, and no longer with the file that the game was tested with."""


@dataclass(frozen=True)
class Download:
    """One published file, by the digest that the game was measured with."""

    label: str
    url: str
    size: int
    sha256: str

    def copy(self, copies: str) -> str:
        """The address of Babylon's own copy."""
        return f"{copies}/{self.copy_name}"

    @property
    def copy_name(self) -> str:
        """What the file is called there."""
        return f"{self.sha256[:16]}-{self.url.rpartition('/')[2]}"


# The game's odds were measured on this build and these weights (rust/crates/babylon-decision). A change to
# either is a new pin: measure the odds again with `cargo test -p babylon-decision -- --ignored`.
SERVER: Final = Download(
    label="the program that runs it, llama.cpp b13171",
    url="https://github.com/ggml-org/llama.cpp/releases/download/b13171/"
    "llama-b13171-bin-ubuntu-vulkan-x64.tar.gz",
    size=36_947_787,
    sha256="40233e459624654c2d05cc4e43df51c3072be4ac255e3d83e69380fe1a2708b0",
)
SERVER_FOLDER: Final = "llama-b13171"
WEIGHTS: Final = Download(
    label="the model, d1-2B by Liquid AI",
    # The publisher's revision of 4 November. On 17 December it replaced the file with a new conversion.
    url="https://huggingface.co/LiquidAI/d1-2B-GGUF/resolve/"
    "4a181094d1b6addfaa3a0956f78e7ab2aa406a0c/d1-2B-Q8_0.gguf",
    size=1_846_240_576,
    sha256="073313d92b53b0ac8193db6e906cb3c78a98183d244b15b7b8f5426115c6738c",
)
WEIGHTS_FILE: Final = "d1-2B-Q8_0.gguf"


@dataclass(frozen=True)
class DecisionModel:
    """Where the program and the model stand once both are complete."""

    server: Path
    weights: Path

    @classmethod
    def under(cls, folder: Path) -> DecisionModel:
        """The files' places in the player's models folder."""
        return cls(folder / SERVER_FOLDER / "llama-server", folder / WEIGHTS_FILE)

    def installed(self) -> bool:
        """Whether both files are here. A file takes its name only after its digest matched."""
        return self.server.is_file() and self.weights.is_file()


def wanted(environment: Mapping[str, str]) -> bool:
    """Whether the player's settings leave the model on, which is the default (settings.toml, PER-414)."""
    base = Path(environment.get("XDG_CONFIG_HOME") or Path.home() / ".config")
    try:
        settings = tomllib.loads((base / "babylon" / "settings.toml").read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError):
        return True
    section = settings.get("decision_model")
    return not (isinstance(section, dict) and section.get("enabled") is False)


def digest(path: Path) -> str:
    """The SHA-256 of a file, read in pieces."""
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


class Progress:
    """How much has arrived: one line that a terminal rewrites, or a line for each tenth in a log."""

    def __init__(self, label: str, size: int, out: TextIO) -> None:
        self.label, self.size, self.out = label, size, out
        self.shown = -1

    def at(self, done: int) -> None:
        """Say that `done` bytes are here."""
        percent = done * 100 // self.size
        step = percent if self.out.isatty() else percent // 10 * 10
        if step == self.shown:
            return
        self.shown = step
        line = f"  {self.label}: {done // 10**6:,} of {self.size // 10**6:,} MB ({step}%)"
        if self.out.isatty():
            print(f"\r{line}", end="" if percent < 100 else "\n", file=self.out, flush=True)
        else:
            print(line, file=self.out, flush=True)


def fetch(
    download: Download,
    destination: Path,
    out: TextIO,
    *,
    opener: Callable[..., object] = urllib.request.urlopen,
    copies: str = COPIES,
) -> None:
    """Bring one file to `destination`: from its publisher, or from our copy once the publisher has it no more.

    A lost connection is no reason to change the source, since the next launch goes on where this one
    stopped.

    :raises DecisionModelError: when the file does not arrive whole or is not the pinned one.
    """
    try:
        fetch_from(download.url, download, destination, out, opener=opener)
    except PinnedFileGoneError as gone:
        print(f"  {gone}. Taking Babylon's own copy.", file=out, flush=True)
        fetch_from(download.copy(copies), download, destination, out, opener=opener)


def fetch_from(
    address: str,
    download: Download,
    destination: Path,
    out: TextIO,
    *,
    opener: Callable[..., object] = urllib.request.urlopen,
) -> None:
    """Bring one file from one address, going on from what an earlier fetch left.

    :raises PinnedFileGoneError: when the address has no such file, or another one.
    :raises DecisionModelError: when the file does not arrive whole.
    """
    partial = destination.with_name(destination.name + ".part")
    have = partial.stat().st_size if partial.exists() else 0
    if have > download.size:
        partial.unlink()
        have = 0
    if have < download.size:
        # Every pinned address is https.
        request = urllib.request.Request(  # noqa: S310
            address, headers={"User-Agent": "babylon"}
        )
        if have:
            request.add_header("Range", f"bytes={have}-")
        progress = Progress(download.label, download.size, out)
        try:
            with opener(request, timeout=STALL_SECONDS) as reply:  # type: ignore[attr-defined]
                # A server that ignores the range sends the file from its start.
                resumed = have > 0 and reply.status == 206
                have = have if resumed else 0
                with partial.open("ab" if resumed else "wb") as file:
                    while piece := reply.read(CHUNK):
                        have += len(piece)
                        if have > download.size:
                            break
                        file.write(piece)
                        progress.at(have)
        except urllib.error.HTTPError as error:
            if not 400 <= error.code < 500 or error.code in PASSING_REFUSALS:
                raise DecisionModelError(f"{download.label} did not arrive: {error}") from error
            # What already arrived stays: our copy goes on from there, and the digest judges the whole.
            raise PinnedFileGoneError(
                f"{download.label} is no longer published: {error}"
            ) from error
        except (OSError, urllib.error.URLError) as error:
            raise DecisionModelError(f"{download.label} did not arrive: {error}") from error
        if have < download.size:
            raise DecisionModelError(f"{download.label} stopped at {have:,} bytes")
    if have > download.size or digest(partial) != download.sha256:
        partial.unlink()
        raise PinnedFileGoneError(f"{download.label} is not the file that the game was tested with")
    partial.replace(destination)


def unpack_server(archive: Path, folder: Path) -> None:
    """Put the server, its libraries and its licence in their folder, all or nothing."""
    target = folder / SERVER_FOLDER
    with tempfile.TemporaryDirectory(dir=folder, prefix=".unpack-") as work:
        with tarfile.open(archive, "r:gz") as tar:
            members = [
                member
                for member in tar.getmembers()
                if (name := Path(member.name).name) in {"llama-server", "LICENSE"}
                or (name.startswith("lib") and ".so" in name)
            ]
            tar.extractall(work, members=members, filter="data")
        unpacked = Path(work) / SERVER_FOLDER
        if not (unpacked / "llama-server").is_file():
            raise DecisionModelError("the program's archive has no llama-server")
        shutil.rmtree(target, ignore_errors=True)
        unpacked.replace(target)


def install(folder: Path, out: TextIO) -> DecisionModel:
    """Fetch whatever is missing from the player's models folder and say where it stands.

    :raises DecisionModelError: when the files cannot be completed; what arrived stays for the next try.
    """
    model = DecisionModel.under(folder)
    if model.installed():
        return model
    try:
        folder.mkdir(parents=True, exist_ok=True)
        free = shutil.disk_usage(folder).free
        partial = folder / f"{WEIGHTS_FILE}.part"
        here = partial.stat().st_size if partial.exists() else 0
        need = 0 if model.weights.is_file() else WEIGHTS.size - here
        if free < need + SPARE_BYTES:
            raise DecisionModelError(
                f"it needs {(need + SPARE_BYTES) / 10**9:.1f} GB of free disk,"
                f" and {folder} has {free / 10**9:.1f} GB"
            )
        if not model.server.is_file():
            archive = folder / f"{SERVER_FOLDER}.tar.gz"
            fetch(SERVER, archive, out)
            unpack_server(archive, folder)
            archive.unlink()
        if not model.weights.is_file():
            fetch(WEIGHTS, model.weights, out)
    except (OSError, tarfile.TarError) as error:
        raise DecisionModelError(str(error)) from error
    return model


def prepare(folder: Path, environment: Mapping[str, str], out: TextIO) -> bool:
    """Before a game opens, bring the model unless the player turned it off. Never stops the game."""
    if DecisionModel.under(folder).installed():
        return True
    if not wanted(environment):
        return False
    print(
        "City PD weighs its acts with a small decision model that runs on this computer.\n"
        f"Fetching it once, {(SERVER.size + WEIGHTS.size) / 10**9:.1f} GB, into {folder}.\n"
        "The model is Liquid AI's d1-2B, under the LFM Open License v1.0: a company that takes in\n"
        "$10 million a year or more may not use it commercially. See README.md.\n"
        "Press Ctrl+C to play without it for now. The next launch goes on from there.",
        file=out,
        flush=True,
    )
    try:
        install(folder, out)
    except KeyboardInterrupt:
        why = "you skipped it"
    except DecisionModelError as error:
        why = str(error)
    else:
        print("City PD's decision model is ready.", file=out, flush=True)
        return True
    print(
        f"\nPlaying without City PD's decision model: {why}.\n"
        "City PD goes through its acts in turn. The next launch tries again.",
        file=out,
        flush=True,
    )
    return False


def main(argv: list[str] | None = None) -> int:
    """Fetch the pinned files into a folder, for a checkout or a check."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "folder",
        type=Path,
        nargs="?",
        default=Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share")
        / "babylon/models",
    )
    args = parser.parse_args(argv)
    try:
        model = install(args.folder.expanduser().resolve(), sys.stderr)
    except DecisionModelError as error:
        print(f"City PD's decision model is not ready: {error}", file=sys.stderr)
        return 1
    print(f"BABYLON_LLAMA_SERVER={model.server}\nBABYLON_D1_WEIGHTS={model.weights}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
