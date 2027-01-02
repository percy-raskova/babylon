#!/usr/bin/env -S python3 -I -B
"""Prepare local narration in an optional Linux launcher child, never on the game's main path.

Exit 0 when both files are ready, 2 when skipped, and 1 if provisioning failed.
The game can always continue with factual reports.
"""

from __future__ import annotations

import os
import shutil
import signal
import sys
import tarfile
import tempfile
import time
import urllib.error
import urllib.request
from collections.abc import Callable, Mapping
from http.client import HTTPException, HTTPMessage, HTTPResponse
from pathlib import Path
from types import FrameType
from typing import IO, TYPE_CHECKING, BinaryIO, Final, cast
from urllib.parse import urlsplit

if TYPE_CHECKING or __package__:
    from tools import decision_model
else:
    # Isolated Python does not add the script's directory to its import path.
    here = Path(__file__).resolve().parent
    sys.path.insert(0, str(here))
    if here.name == "release":
        sys.path.insert(1, str(here.parent))
    import decision_model

WEIGHTS: Final = decision_model.Download(
    label="Liquid AI LFM3 narrator",
    url="https://huggingface.co/LiquidAI/LFM3-1.7B-GGUF/resolve/"
    "cd0c74c575b5c416f3011b5b4c298077f26ca8c2/LFM3-1.7B-Q4_K_M.gguf",
    size=1_099_627_808,
    sha256="3793e1e6e2266919d6e015287221b41100175a98eddaba92e111aed3b05c93c4",
)
FILENAME: Final = WEIGHTS.url.rsplit("/", 1)[1]
ATTEMPTS: Final = 3
RETRY_SECONDS: Final = 1
STALL_SECONDS: Final = 10
DEADLINE_SECONDS: Final = 1800


class _Skipped(Exception):
    """The player disabled narration or another launcher is preparing it."""


def _check_url(address: str) -> None:
    # The two pinned publishers and their signed HTTPS asset redirects.
    url = urlsplit(address)
    if url.scheme != "https" or not (
        url.netloc
        in {
            "huggingface.co",
            "cas-bridge.xethub.hf.co",
            "cdn-lfs.hf.co",
            "github.com",
            "release-assets.githubusercontent.com",
            "objects.githubusercontent.com",
        }
        or (url.netloc == url.hostname and url.netloc.endswith(".cdn.hf.co"))
    ):
        raise ValueError("Unexpected model download location.")


class _Redirect(urllib.request.HTTPRedirectHandler):
    max_redirections = 4

    def redirect_request(
        self,
        req: urllib.request.Request,
        fp: IO[bytes],
        code: int,
        msg: str,
        headers: HTTPMessage,
        newurl: str,
    ) -> urllib.request.Request | None:
        _check_url(newurl)
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def _open(request: urllib.request.Request, *, timeout: float) -> HTTPResponse:
    _check_url(request.full_url)
    return cast(
        HTTPResponse,
        urllib.request.build_opener(_Redirect()).open(request, timeout=min(timeout, STALL_SECONDS)),
    )


def _folder(environment: Mapping[str, str]) -> Path:
    base = (
        Path(environment["XDG_DATA_HOME"])
        if environment.get("XDG_DATA_HOME")
        else (Path(environment["HOME"]) if environment.get("HOME") else Path.home())
        / ".local/share"
    )
    return base / "babylon/models"


def _install_server(folder: Path, wanted: Callable[[], bool]) -> None:
    # Use City PD's pinned archive, mirror, digest and extractor. Only extract into a
    # private directory so incomplete files cannot become visible to a running game.
    with tempfile.TemporaryDirectory(dir=folder, prefix=".narrator-") as temp:
        work = Path(temp)
        archive = work / "server.tar.gz"
        decision_model.fetch(decision_model.SERVER, archive, sys.stderr, opener=_open)
        decision_model.unpack_server(archive, work)
        if not decision_model.server_present(work) or not wanted():
            raise _Skipped
        if not decision_model.server_present(folder):
            (work / decision_model.SERVER_FOLDER).rename(folder / decision_model.SERVER_FOLDER)


def _receive(file: BinaryIO, wanted: Callable[[], bool], address: str) -> None:
    have = file.seek(0, os.SEEK_END)
    headers = {"User-Agent": "babylon", "Accept-Encoding": "identity"}
    if have:
        headers["Range"] = f"bytes={have}-"
    request = urllib.request.Request(address, headers=headers)  # noqa: S310
    with _open(request, timeout=STALL_SECONDS) as reply:
        if reply.status == 200:
            have = 0
        elif (
            reply.status != 206
            or not have
            or reply.headers.get("Content-Range")
            != (f"bytes {have}-{WEIGHTS.size - 1}/{WEIGHTS.size}")
        ):
            raise ValueError("Wrong range for the narrator model.")
        length = reply.headers.get("Content-Length")
        if length is not None and length != str(WEIGHTS.size - have):
            raise ValueError("Wrong length for the narrator model.")
        if not have:
            file.seek(0)
            file.truncate()
        while block := reply.read(min(decision_model.CHUNK, WEIGHTS.size - have + 1)):
            if not wanted():
                raise _Skipped
            have += len(block)
            if have > WEIGHTS.size:
                raise ValueError("Narrator model exceeds its published size.")
            file.write(block)
        file.flush()
        if have < WEIGHTS.size:
            raise ConnectionError("Incomplete narrator download.")


def _download(file: BinaryIO, wanted: Callable[[], bool]) -> None:
    address = WEIGHTS.url
    for attempt in range(ATTEMPTS):
        if not wanted():
            raise _Skipped
        try:
            _receive(file, wanted, address)
            return
        except urllib.error.HTTPError as error:
            # ADR402. Only a missing pinned file at the publisher permits a mirror.
            # An expired signed redirect, failed integrity check or outage never does.
            if address == WEIGHTS.url and error.url == address and error.code in {404, 410}:
                address = WEIGHTS.copy(decision_model.COPIES)
                continue
            if error.code < 500 and error.code not in decision_model.PASSING_REFUSALS:
                raise
        except (ConnectionError, TimeoutError, urllib.error.URLError, HTTPException):
            pass
        if attempt + 1 < ATTEMPTS:
            time.sleep(RETRY_SECONDS * (attempt + 1))
    raise ConnectionError("Narrator download paused.")


def _ensure_space(folder: Path, need: int) -> None:
    if shutil.disk_usage(folder).free < need + decision_model.SPARE_BYTES:
        raise ValueError("Insufficient free space for local narration.")


def _install(directory: int, wanted: Callable[[], bool]) -> None:
    folder = Path(f"/proc/self/fd/{directory}")
    final = folder / FILENAME
    partial = folder / (FILENAME + ".part")
    server = decision_model.server_present(folder)
    try:
        installed = decision_model.private_file(final, staging=False)
    except FileNotFoundError:
        installed = None
    if installed is not None:
        with installed:
            if not decision_model.verified(installed, WEIGHTS.size, WEIGHTS.sha256):
                raise ValueError("The installed narrator file does not match its digest.")
        if not server:
            _ensure_space(folder, decision_model.SERVER.size)
            if not wanted():
                raise _Skipped
            _install_server(folder, wanted)
        return
    with decision_model.private_file(partial, staging=True) as file:
        have = file.seek(0, os.SEEK_END)
        if have > WEIGHTS.size:
            file.truncate(0)
            have = 0
        _ensure_space(folder, WEIGHTS.size - have + (0 if server else decision_model.SERVER.size))
        if not wanted():
            raise _Skipped
        if not server:
            _install_server(folder, wanted)
        if have < WEIGHTS.size:
            _download(file, wanted)
        if not decision_model.verified(file, WEIGHTS.size, WEIGHTS.sha256):
            file.truncate(0)
            raise ValueError("The narrator download failed verification.")
        os.fsync(file.fileno())
        if not wanted():
            raise _Skipped
        # Publish precisely the verified descriptor. linkat refuses an existing
        # destination, so a concurrent file is never overwritten or followed.
        os.link(f"/proc/self/fd/{file.fileno()}", FILENAME, dst_dir_fd=directory)
        if os.path.samestat(partial.lstat(), os.fstat(file.fileno())):
            partial.unlink()
        os.fsync(directory)


def prepare(environment: Mapping[str, str], wanted: Callable[[], bool]) -> int:
    """Provision only user-selected narration. Never make the game depend on this result."""
    try:
        if (
            environment.get("BABYLON_NO_MODELS") == "1"
            or decision_model.offline(environment)
            or not wanted()
        ):
            return 2
        with decision_model.locked_folder(_folder(environment)) as directory:
            _install(directory, wanted)
    except (_Skipped, decision_model.ModelsBusy):
        return 2
    except (
        OSError,
        ValueError,
        HTTPException,
        tarfile.TarError,
        decision_model.DecisionModelError,
    ) as error:
        # Never print a publisher's signed redirect or the player's file names.
        why = str(error) if type(error) is ValueError else type(error).__name__
        print(
            f"Local narration unavailable ({why}). Factual reports remain available.",
            file=sys.stderr,
        )
        return 1
    return 0


def main() -> int:
    """Run in a dedicated child so a blocked connection cannot stall the game."""
    if TYPE_CHECKING or __package__:
        from tools.release import setup_preferences
    else:
        import setup_preferences

    parent = os.environ.get("BABYLON_DOWNLOAD_PARENT", str(os.getppid()))

    def wanted() -> bool:
        if str(os.getppid()) != parent:
            return False
        choices = setup_preferences.load(os.environ)
        return choices is not None and choices.narration

    deadline = time.monotonic() + DEADLINE_SECONDS

    def interrupt(signum: int, _frame: FrameType | None) -> None:
        if signum == signal.SIGTERM or time.monotonic() >= deadline or not wanted():
            raise _Skipped
        signal.setitimer(signal.ITIMER_REAL, 0.5)

    signal.signal(signal.SIGTERM, interrupt)
    signal.signal(signal.SIGALRM, interrupt)
    signal.setitimer(signal.ITIMER_REAL, 0.5)
    try:
        return prepare(os.environ, wanted)
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)


if __name__ == "__main__":
    raise SystemExit(main())
