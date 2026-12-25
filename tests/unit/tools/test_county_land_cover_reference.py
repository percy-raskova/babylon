"""Each square of the land cover map is counted once, for the county and the hexagon its middle lies in."""

from __future__ import annotations

import csv
import gzip
import json
import sys
import zlib
from pathlib import Path

import numpy as np
import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

import make_county_land_cover_reference as cover  # noqa: E402

pytestmark = pytest.mark.unit


def outlines(*shapes: list[tuple[float, float]]) -> cover.Outlines:
    owner, ends = [], []
    for index, corners in enumerate(shapes):
        for one, other in zip(corners, [*corners[1:], corners[0]], strict=True):
            owner.append(index)
            ends.append((*one, *other))
    return cover.Outlines.of(np.array(owner), np.array(ends, dtype=float))


def test_shapes_that_share_a_slanted_border_leave_no_square_out_and_take_none_twice() -> None:
    # A field of 6 by 4 squares, cut from its top middle to its lower right corner.
    left = [(0.0, 0.0), (3.0, 0.0), (6.0, 4.0), (0.0, 4.0)]
    right = [(3.0, 0.0), (6.0, 0.0), (6.0, 4.0)]
    painted = outlines(left, right).paint(0, 4, 6).reshape(4, 6)
    assert painted.tolist() == [
        [1, 1, 1, 2, 2, 2],
        [1, 1, 1, 1, 2, 2],
        [1, 1, 1, 1, 1, 2],
        [1, 1, 1, 1, 1, 1],
    ]


def test_a_shape_keeps_out_of_its_hole_and_of_what_lies_beyond_the_map() -> None:
    ring = [(-2.0, 0.0), (5.0, 0.0), (5.0, 3.0), (-2.0, 3.0)]
    owner = np.zeros(8, dtype=np.int64)
    hole = [(1.0, 1.0), (1.0, 2.0), (3.0, 2.0), (3.0, 1.0)]
    ends = [
        (*one, *other)
        for part in (ring, hole)
        for one, other in zip(part, [*part[1:], part[0]], strict=True)
    ]
    painted = cover.Outlines.of(owner, np.array(ends)).paint(0, 4, 5).reshape(4, 5)
    assert painted.tolist() == [[1] * 5, [1, 0, 0, 1, 1], [1] * 5, [0] * 5]


def test_a_county_is_the_sum_of_its_pieces(tmp_path: Path) -> None:
    # Two tiles of 4 by 4 squares, side by side: crops on the left, water on the right, one square with no class.
    tiles = [np.full((4, 4), 82, dtype=np.uint8), np.full((4, 4), 11, dtype=np.uint8)]
    tiles[1][0, 3] = 250
    packed = [zlib.compress(tile.tobytes()) for tile in tiles]
    path = tmp_path / "map.bin"
    path.write_bytes(b"".join(packed))
    lengths = np.array([len(part) for part in packed], dtype=np.uint64)
    offsets = np.array([0, len(packed[0])], dtype=np.uint64)
    land = cover.LandCover(path, 8, 4, 4, offsets, lengths, 0.0, 0.0)
    county = outlines([(0.0, 0.0), (8.0, 0.0), (8.0, 4.0), (0.0, 4.0)])
    hexes = outlines(
        [(0.0, 0.0), (6.0, 0.0), (6.0, 4.0), (0.0, 4.0)],
        [(6.0, 0.0), (8.0, 0.0), (8.0, 4.0), (6.0, 4.0)],
    )
    names, squares = cover.count(land, county, hexes, 3)
    assert names.tolist() == [4, 5]
    kinds = [*cover.CLASSES.values(), "no class"]
    crops, water, none = (kinds.index(kind) for kind in ("crops", "open_water", "no class"))
    assert squares[:, [crops, water, none]].tolist() == [[16, 8, 0], [0, 7, 1]]
    assert squares.sum() == 32


def test_the_committed_table_is_the_record_s() -> None:
    record = json.loads(cover.METADATA_OUT.read_text(encoding="utf-8"))
    assert cover.sha256(cover.ARTIFACT_OUT) == record["artifact"]["sha256"]
    with gzip.open(cover.ARTIFACT_OUT, "rt", encoding="utf-8", newline="") as stream:
        rows = {row.pop("county_geoid"): row for row in csv.DictReader(stream)}
    assert len(rows) == record["artifact"]["rows"]
    assert set(rows) | set(record["coverage"]["counties_with_no_figure"]) == cover.game_counties()
    # The lower 48 and the District of Columbia hold 2.95 million square miles of land, and lakes and rivers besides.
    squares = sum(int(count) for row in rows.values() for count in row.values())
    assert 2.96e6 < squares * 900 / 2_589_988.11 < 3.05e6
