#!/usr/bin/env python3
"""Prepare missing copies of the two optional models and their shared server (ADR402).

The game takes a file from the copy only when its publisher no longer has the pinned one. This fetches
each file from the copy as a player's computer would, and holds it to its digest. A file that is missing
or wrong there comes from its publisher into the folder, under the name that the copy gives it, with both
licences and a notice of where the files come from. `.github/workflows/model-copies.yml` uploads them.
"""

from __future__ import annotations

import argparse
import shutil
import sys
import tempfile
from pathlib import Path
from typing import Final

ROOT: Final = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools import decision_model  # noqa: E402
from tools.decision_model import (  # noqa: E402
    DecisionModelError,
    Download,
    PinnedFileGoneError,
)
from tools.release import narrator_model  # noqa: E402

NOTICE: Final = ROOT / "tools/release/distribution/model-copies-NOTICE.md"
PAPERS: Final[tuple[Path, ...]] = (
    ROOT / "assets/licenses/d1-2B-LFM-Open-License-1.0.txt",
    ROOT / "assets/licenses/llama.cpp-MIT.txt",
    NOTICE,
)
FILES: Final[tuple[Download, ...]] = (
    decision_model.WEIGHTS,
    narrator_model.WEIGHTS,
    decision_model.SERVER,
)


def lay_out_missing(folder: Path) -> list[Download]:
    """Put what the copy lacks into `folder`, from the publishers, and return it.

    :raises DecisionModelError: when the line fails, or neither the copy nor the publisher has a file.
    """
    missing = []
    for download in FILES:
        with tempfile.TemporaryDirectory() as work:
            try:
                decision_model.fetch_from(
                    download.copy(decision_model.COPIES), download, Path(work) / "file", sys.stderr
                )
            except PinnedFileGoneError as gone:
                print(f"The copy: {gone}", file=sys.stderr)
                missing.append(download)
    if missing:
        folder.mkdir(parents=True, exist_ok=True)
        for download in missing:
            decision_model.fetch_from(
                download.url, download, folder / download.copy_name, sys.stderr
            )
        for paper in PAPERS:
            shutil.copy(paper, folder)
    return missing


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    try:
        missing = lay_out_missing(parser.parse_args().folder)
    except DecisionModelError as error:
        print(f"model_copies: {error}", file=sys.stderr)
        return 1
    print(f"missing={len(missing)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
