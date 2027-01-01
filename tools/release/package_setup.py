#!/usr/bin/env python3
"""Build the optional standalone wizard beside a qualified Babylon Debian package."""

from __future__ import annotations

import argparse
import re
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tools.release.babylon_setup import CUES, Package, check_package, digest  # noqa: E402
from tools.release.package_linux import VERSION_PATTERN  # noqa: E402


def build(deb: Path, assets: Path = ROOT / "assets/setup") -> Path:
    """Bind an immutable version and digest into the app, leaving apt and the package unchanged."""
    deb = deb.absolute()
    match = re.fullmatch(rf"babylon_({VERSION_PATTERN})_amd64\.deb", deb.name)
    if not match:
        raise ValueError("Expected babylon_<version>_amd64.deb.")
    version = match[1]
    output = deb.with_name(f"babylon-setup-{version}.pyz")
    checksum = output.with_suffix(".pyz.sha256")
    if output.exists() or checksum.exists():
        raise ValueError("Refusing to overwrite a setup download.")
    receipt = deb.with_suffix(".deb.sha256").read_text(encoding="ascii")
    expected = receipt[:64]
    if receipt != f"{expected}  {deb.name}\n":
        raise ValueError("Invalid package checksum file.")
    check_package(Package(deb, version, expected))
    entry = f"from babylon_setup import main\nraise SystemExit(main(({version!r}, {expected!r})))\n"
    # Fixed ZIP metadata keeps this companion byte-identical for identical inputs.
    with tempfile.TemporaryDirectory(dir=deb.parent) as directory:
        path = Path(directory) / output.name
        path.write_bytes(b"#!/usr/bin/python3 -I\n")
        with zipfile.ZipFile(path, "a") as archive:
            archive.writestr(zipfile.ZipInfo("__main__.py"), entry)
            for name in ("babylon_setup.py", "setup_preferences.py"):
                archive.writestr(zipfile.ZipInfo(name), Path(__file__).with_name(name).read_bytes())
            for notice in (
                "LICENSE",
                "LICENSE-ASSETS",
                "LICENSING.md",
                "assets/licenses/FluidR3-GM.txt",
                "assets/licenses/d1-2B-LFM-Open-License-1.0.txt",
            ):
                archive.writestr(zipfile.ZipInfo(f"notices/{notice}"), (ROOT / notice).read_bytes())
            for cue in CUES:
                data = (assets / f"{cue}.ogg").read_bytes()
                if not data.startswith(b"OggS"):
                    raise ValueError(f"Invalid setup sound {cue}.")
                archive.writestr(zipfile.ZipInfo(f"assets/setup/{cue}.ogg"), data)
        path.chmod(0o755)
        output.hardlink_to(path)
        with checksum.open("x", encoding="ascii") as target:
            target.write(f"{digest(output)}  {output.name}\n")
    return output


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path, help="the .deb beside its .sha256 file")
    args = parser.parse_args()
    try:
        print(build(args.package.absolute()))
        return 0
    except (OSError, ValueError) as error:
        print(f"Cannot build Babylon Setup. {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
