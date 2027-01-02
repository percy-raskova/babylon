"""Private, versioned choices shared by first launch and the Debian setup wizard."""

from __future__ import annotations

import json
import os
import tempfile
from collections.abc import Mapping
from dataclasses import asdict, dataclass
from pathlib import Path


@dataclass(frozen=True)
class Preferences:
    narration: bool
    city_pd: bool
    sound: bool

    def __post_init__(self) -> None:
        if not all(type(field) is bool for field in (self.narration, self.city_pd, self.sound)):
            raise ValueError("Setup choices must be true or false.")


def location(environment: Mapping[str, str]) -> Path:
    base = Path(environment.get("XDG_CONFIG_HOME", ""))
    if not base.is_absolute():
        home = Path(environment["HOME"]) if environment.get("HOME") else Path.home()
        if not home.is_absolute():
            raise ValueError("Setup needs an absolute home directory.")
        base = home / ".config"
    return base / "babylon" / "setup.json"


def _unique(pairs: list[tuple[str, object]]) -> dict[str, object]:
    if len(pairs) != len(dict(pairs)):
        raise ValueError("Duplicate field in Babylon setup.json.")
    return dict(pairs)


def load(environment: Mapping[str, str]) -> Preferences | None:
    """A missing file leaves first-run policy to the caller. Reject all other unknown inputs."""
    path = location(environment)
    try:
        with path.open("rb") as source:
            data = source.read(4097)
    except FileNotFoundError:
        return None
    if len(data) > 4096:
        raise ValueError("Babylon setup.json is too large.")
    try:
        obj = json.loads(data.decode("utf-8"), object_pairs_hook=_unique)
    except (RecursionError, ValueError) as error:
        raise ValueError("Cannot read Babylon setup.json.") from error
    if (
        not isinstance(obj, dict)
        or set(obj) != {"version", "narration", "city_pd", "sound"}
        or type(obj["version"]) is not int
        or obj["version"] != 1
    ):
        raise ValueError("Unsupported Babylon setup.json format.")
    return Preferences(obj["narration"], obj["city_pd"], obj["sound"])


def save(environment: Mapping[str, str], preferences: Preferences) -> None:
    """Replace only this user's settings in a single rename, never a partial JSON file."""
    path = location(environment)
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(
        mode="w", encoding="utf-8", dir=path.parent, prefix=".setup-", delete=False
    ) as temporary:
        staged = Path(temporary.name)
        try:
            json.dump({"version": 1, **asdict(preferences)}, temporary)
            temporary.write("\n")
            temporary.flush()
            os.fsync(temporary.fileno())
            temporary.close()
            staged.replace(path)
        finally:
            staged.unlink(missing_ok=True)
