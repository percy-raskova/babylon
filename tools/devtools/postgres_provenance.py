"""Read the exact database profile measured for the runtime's admitted fresh census."""

import re
from pathlib import Path

_FRESH = (
    Path(__file__).resolve().parents[2]
    / "rust/crates/babylon-persistence/src/fixtures/fresh_schema_census.txt"
).read_text(encoding="utf-8")


def _observed(field: str, pattern: str) -> str:
    marker = f"# provenance|{field}|"
    values = [line.removeprefix(marker) for line in _FRESH.splitlines() if line.startswith(marker)]
    if len(values) != 1 or not re.fullmatch(pattern, values[0]):
        raise ValueError(f"expected one valid {field} in the fresh PostgreSQL census")
    return values[0]


IMAGE = _observed("postgres_image", r"postgis/postgis:17-3[.][0-9]+-alpine@sha256:[0-9a-f]{64}")
SERVER = _observed("postgres_server_version_num", r"17[0-9]{4}")
POSTGIS = _observed("postgis_version", r"3[.][0-9]+[.][0-9]+")
VECTOR = _observed("pgvector_version", r"[0-9]+[.][0-9]+[.][0-9]+")
H3 = _observed("h3_version", r"[0-9]+[.][0-9]+[.][0-9]+")
