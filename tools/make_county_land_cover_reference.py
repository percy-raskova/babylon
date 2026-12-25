#!/usr/bin/env python3
"""What each county's land is, counted square by square from the 2024 national land cover map.

The Geological Survey's Annual National Land Cover Database gives every 30-meter square of the lower 48 states one of
sixteen classes. This tool counts the squares once, into each piece where a size 7 hexagon (H3) and a county overlap. A
county is the sum of its pieces and so is a hexagon, so the county page and the living map can never disagree. The
committed table holds the counties; `--pieces` writes the pieces for whoever needs the hexagons.

A square belongs to the county and the hexagon that its middle lies in. County shapes are the Census Bureau's 2024
cartographic boundaries, which stop at the shoreline, so the open Great Lakes and the sea are in no county.
"""

from __future__ import annotations

import argparse
import csv
import gzip
import io
import json
import struct
import zlib
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path
from typing import BinaryIO, Final

import geopandas
import h3.api.basic_int as h3
import numpy as np
from make_national_county_reference import (
    ROOT,
    ReferenceBuildError,
    ensure_output_paths,
    provenance_path,
    sha256,
)
from numpy.typing import NDArray

COUNTIES: Final = ROOT / "src/babylon/data/reference/economy/national_county_reference_2024.csv.gz"
ARTIFACT_OUT: Final = ROOT / "src/babylon/data/reference/economy/county_land_cover_2024.csv.gz"
METADATA_OUT: Final = ARTIFACT_OUT.with_name("county_land_cover_2024.metadata.json")
#: The map's classes, in the order of the table's columns.
CLASSES: Final = {
    11: "open_water",
    12: "ice_and_snow",
    21: "developed_open_space",
    22: "developed_low",
    23: "developed_medium",
    24: "developed_high",
    31: "barren",
    41: "deciduous_forest",
    42: "evergreen_forest",
    43: "mixed_forest",
    52: "shrub",
    71: "grassland",
    81: "pasture_and_hay",
    82: "crops",
    90: "woody_wetland",
    95: "herbaceous_wetland",
}
HEX_SIZE: Final = 7
SQUARE_METERS: Final = 30
#: The rows of squares counted at a time, few enough that the count takes little memory.
STRIP: Final = 64
#: The map's equal-area projection.
PROJECTION: Final = "+proj=aea +lat_1=29.5 +lat_2=45.5 +lat_0=23 +lon_0=-96 +datum=WGS84 +units=m"


@dataclass(frozen=True)
class LandCover:
    """The map: a tiled TIFF of one byte a square, read a tile at a time."""

    path: Path
    width: int
    height: int
    tile: int
    offsets: NDArray[np.uint64]
    lengths: NDArray[np.uint64]
    west: float
    north: float

    @classmethod
    def open(cls, path: Path) -> LandCover:
        """Read the header of a deflated, tiled, one-band TIFF of 30-meter squares."""
        with path.open("rb") as stream:
            tags = _tags(stream)
        scale, tie = tags[33550], tags[33922]
        # One deflated byte a square, with no predictor, in square tiles, on the projection below.
        form = tuple(tags[tag][0] for tag in (258, 259, 277, 317))
        square = tags[322] == tags[323] and scale[:2] == (SQUARE_METERS, SQUARE_METERS)
        if form != (8, 8, 1, 1) or not square or tags[34736][:4] != (29.5, 45.5, 23.0, -96.0):
            raise ReferenceBuildError(f"{path} is not the map this tool reads: {form}, {scale}")
        return cls(
            path=path,
            width=int(tags[256][0]),
            height=int(tags[257][0]),
            tile=int(tags[322][0]),
            offsets=np.asarray(tags[324], dtype=np.uint64),
            lengths=np.asarray(tags[325], dtype=np.uint64),
            west=tie[3] - tie[0] * scale[0],
            north=tie[4] + tie[1] * scale[1],
        )

    def strips(self) -> Iterator[tuple[int, NDArray[np.uint8]]]:
        """The map from north to south in strips of a few rows, each with the number of its first row."""
        across = -(-self.width // self.tile)
        with self.path.open("rb") as stream:
            for down in range(-(-self.height // self.tile)):
                strip = np.zeros((self.tile, across * self.tile), dtype=np.uint8)
                for column in range(across):
                    index = down * across + column
                    if self.lengths[index] == 0:
                        continue
                    stream.seek(int(self.offsets[index]))
                    raw = zlib.decompress(stream.read(int(self.lengths[index])))
                    tile = np.frombuffer(raw, dtype=np.uint8).reshape(self.tile, self.tile)
                    strip[:, column * self.tile : (column + 1) * self.tile] = tile
                first = down * self.tile
                strip = strip[: self.height - first, : self.width]
                for above in range(0, len(strip), STRIP):
                    yield first + above, strip[above : above + STRIP]


def _tags(stream: BinaryIO) -> dict[int, tuple[float, ...]]:
    """The first directory of a TIFF or BigTIFF, each tag with its values."""
    kinds = {1: "B", 2: "s", 3: "H", 4: "I", 5: "II", 11: "f", 12: "d", 13: "I", 16: "Q"}
    head = stream.read(16)
    order = {b"II": "<", b"MM": ">"}[head[:2]]
    big = struct.unpack(order + "H", head[2:4])[0] == 43
    word, entry, count_kind = ("Q", 20, "Q") if big else ("I", 12, "H")
    start = struct.unpack(order + word, head[8:16] if big else head[4:8])[0]
    stream.seek(start)
    (entries,) = struct.unpack(order + count_kind, stream.read(struct.calcsize(count_kind)))
    found: dict[int, tuple[float, ...]] = {}
    for position in range(entries):
        stream.seek(start + struct.calcsize(count_kind) + position * entry)
        row = stream.read(entry)
        tag, kind = struct.unpack(order + "HH", row[:4])
        (many,) = struct.unpack(order + word, row[4 : 4 + struct.calcsize(word)])
        if kind not in kinds or kind in (2, 5):
            continue
        shape = order + str(many) + kinds[kind]
        size = struct.calcsize(shape)
        inline = row[4 + struct.calcsize(word) :]
        if size > len(inline):
            stream.seek(struct.unpack(order + word, inline)[0])
            inline = stream.read(size)
        found[tag] = struct.unpack(shape, inline[:size])
    return found


@dataclass(frozen=True)
class Outlines:
    """The edges of many shapes on the map's own grid, each edge from its upper end to its lower."""

    owner: NDArray[np.int64]
    top: NDArray[np.float64]
    bottom: NDArray[np.float64]
    at_top: NDArray[np.float64]
    slope: NDArray[np.float64]

    @classmethod
    def of(cls, owner: NDArray[np.int64], ends: NDArray[np.float64]) -> Outlines:
        """`ends` holds an edge a row: the column and row of one end, then of the other."""
        flat = ends[:, 1] != ends[:, 3]
        owner, ends = owner[flat], ends[flat]
        turned = ends[:, 1] > ends[:, 3]
        ends[turned] = ends[turned][:, [2, 3, 0, 1]]
        order = np.argsort(ends[:, 1], kind="stable")
        owner, ends = owner[order], ends[order]
        slope = (ends[:, 2] - ends[:, 0]) / (ends[:, 3] - ends[:, 1])
        return cls(owner, ends[:, 1], ends[:, 3], ends[:, 0], slope)

    def paint(self, first: int, rows: int, columns: int) -> NDArray[np.int64]:
        """The shape that the middle of each square lies in, counted from one; zero for none."""
        near = np.searchsorted(self.top, first + rows, side="right")
        live = np.flatnonzero(self.bottom[:near] > first)
        top, bottom = self.top[live], self.bottom[live]
        # The rows whose middle the edge crosses: top <= row + 1/2 < bottom.
        start = np.clip(np.ceil(top - 0.5).astype(np.int64), first, first + rows)
        end = np.clip(np.ceil(bottom - 0.5).astype(np.int64), first, first + rows)
        crossed = end - start
        edge = np.repeat(live, crossed)
        row = np.arange(crossed.sum()) - np.repeat(np.cumsum(crossed) - crossed, crossed)
        row += np.repeat(start, crossed)
        across = self.at_top[edge] + (row + 0.5 - self.top[edge]) * self.slope[edge]
        column = np.clip(np.ceil(across - 0.5).astype(np.int64), 0, columns)
        order = np.lexsort((across, row, self.owner[edge]))
        flat = ((row - first) * columns + column)[order]
        begins, stops, owner = flat[0::2], flat[1::2], self.owner[edge][order][0::2] + 1
        kept = np.argsort(begins, kind="stable")
        begins, stops, owner = begins[kept], stops[kept], owner[kept]
        # Two shapes that share an edge can differ in its last digit; the first one keeps the square.
        before = np.maximum.accumulate(np.concatenate(([0], stops[:-1])))
        begins = np.maximum(begins, before)
        stops = np.maximum(stops, begins)
        ends = np.concatenate(([0], stops[:-1]))
        runs = np.stack((begins - ends, stops - begins), axis=1).ravel()
        names = np.stack((np.zeros_like(owner), owner), axis=1).ravel()
        painted = np.repeat(names, runs)
        size = rows * columns
        return np.concatenate((painted, np.zeros(size - painted.size, dtype=np.int64)))


def county_shapes(path: Path, wanted: set[str]) -> geopandas.GeoDataFrame:
    """The Census Bureau's shapes of the counties the game plays, by code."""
    shapes = geopandas.read_file(f"zip://{path}" if path.suffix == ".zip" else path)
    shapes = shapes[shapes["GEOID"].isin(wanted)].sort_values("GEOID").reset_index(drop=True)
    return shapes[["GEOID", "geometry"]]


def county_outlines(shapes: geopandas.GeoDataFrame, cover: LandCover) -> Outlines:
    """The counties' edges on the map's grid."""
    owner, ends = [], []
    for index, shape in enumerate(shapes.to_crs(PROJECTION).geometry):
        for part in getattr(shape, "geoms", [shape]):
            for ring in (part.exterior, *part.interiors):
                points = np.asarray(ring.coords)[:, :2]
                grid = _grid(points, cover)
                ends.append(np.hstack((grid[:-1], grid[1:])))
                owner.append(np.full(len(grid) - 1, index, dtype=np.int64))
    return Outlines.of(np.concatenate(owner), np.concatenate(ends))


def _grid(points: NDArray[np.float64], cover: LandCover) -> NDArray[np.float64]:
    """Meters on the map as columns and rows of squares."""
    columns = (points[:, 0] - cover.west) / SQUARE_METERS
    return np.stack((columns, (cover.north - points[:, 1]) / SQUARE_METERS), axis=1)


def hexagons(shapes: geopandas.GeoDataFrame) -> NDArray[np.uint64]:
    """Every size 7 hexagon that any of the counties touches, and some that none does."""
    touched: set[int] = set()
    for shape in shapes.to_crs("EPSG:4326").geometry:
        outline = h3.geo_to_h3shape(shape)
        touched.update(h3.h3shape_to_cells_experimental(outline, HEX_SIZE, "overlap"))
    # Lines that are straight on the globe's grid bend a little on the map's, so take the neighbors too.
    around = {near for cell in touched for near in h3.grid_disk(cell, 1)}
    return np.array(sorted(around), dtype=np.uint64)


def hexagon_outlines(cells: NDArray[np.uint64], cover: LandCover) -> Outlines:
    """The hexagons' edges on the map's grid."""
    owners, ends = [], []
    # A part at a time: a corner held as a Python number takes ten times the room.
    for first in range(0, cells.size, 50_000):
        rings = [h3.cell_to_boundary(int(cell)) for cell in cells[first : first + 50_000]]
        owner = np.repeat(np.arange(len(rings)), [len(ring) for ring in rings]) + first
        latlng = np.asarray([corner for ring in rings for corner in ring])
        placed = geopandas.GeoSeries.from_xy(latlng[:, 1], latlng[:, 0], crs="EPSG:4326")
        placed = placed.to_crs(PROJECTION)
        grid = _grid(np.stack((placed.x.to_numpy(), placed.y.to_numpy()), axis=1), cover)
        # Each corner joins the next one of the same hexagon, and the last joins the first.
        following = np.arange(1, len(grid) + 1)
        last = np.flatnonzero(np.append(owner[1:] != owner[:-1], True))
        following[last] = np.concatenate(([0], last[:-1] + 1))
        owners.append(owner)
        ends.append(np.hstack((grid, grid[following])))
    return Outlines.of(np.concatenate(owners), np.concatenate(ends))


def count(
    cover: LandCover, counties: Outlines, hexes: Outlines, many: int
) -> tuple[NDArray[np.int64], NDArray[np.int64]]:
    """The pieces, as county and hexagon numbers from one, and the squares of each class in each."""
    index = np.full(256, len(CLASSES), dtype=np.int64)
    index[list(CLASSES)] = np.arange(len(CLASSES))
    slots = len(CLASSES) + 1
    parts, squares = [], []
    for first, strip in cover.strips():
        rows, columns = strip.shape
        county = counties.paint(first, rows, columns)
        inside = np.flatnonzero(county)
        if not inside.size:
            continue
        piece = county[inside] * many + hexes.paint(first, rows, columns)[inside]
        # A piece's squares lie in runs, so number the runs rather than sort the squares.
        turns = np.flatnonzero(np.diff(piece, prepend=-1))
        run = np.repeat(np.arange(turns.size), np.diff(turns, append=piece.size))
        names, place = np.unique(piece[turns], return_inverse=True)
        kinds = index[strip.reshape(-1)[inside]]
        tally = np.bincount(place[run] * slots + kinds, minlength=names.size * slots)
        parts.append(names)
        squares.append(tally.reshape(names.size, slots))
    names, place = np.unique(np.concatenate(parts), return_inverse=True)
    total = np.zeros((names.size, slots), dtype=np.int64)
    np.add.at(total, place, np.concatenate(squares))
    return names, total


def game_counties() -> set[str]:
    """The codes of the counties the game plays."""
    with gzip.open(COUNTIES, "rt", encoding="utf-8", newline="") as stream:
        return {row["county_geoid"] for row in csv.DictReader(stream)}


def main() -> int:
    """Count the map and write the table, its record and, where asked, the pieces."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cover", type=Path, required=True, help="the map's GeoTIFF")
    parser.add_argument("--shapes", type=Path, required=True, help="cb_2024_us_county_500k.zip")
    parser.add_argument(
        "--pieces", type=Path, help="write the hexagon by county pieces here (.npz)"
    )
    args = parser.parse_args()
    ensure_output_paths((ARTIFACT_OUT, METADATA_OUT), (args.cover, args.shapes, COUNTIES))
    cover = LandCover.open(args.cover)
    wanted = game_counties()
    shapes = county_shapes(args.shapes, wanted)
    if missing := wanted - set(shapes["GEOID"]):
        raise ReferenceBuildError(f"counties with no shape: {sorted(missing)}")
    cells = hexagons(shapes[~shapes["GEOID"].str[:2].isin(["02", "15"])])
    many = cells.size + 1
    names, squares = count(
        cover, county_outlines(shapes, cover), hexagon_outlines(cells, cover), many
    )
    county, cell = names // many - 1, names % many - 1
    if (cell < 0).any():
        raise ReferenceBuildError("a county's square lies in no hexagon")
    totals = np.zeros((len(shapes), len(CLASSES) + 1), dtype=np.int64)
    np.add.at(totals, county, squares)
    if args.pieces:
        codes = shapes["GEOID"].to_numpy(dtype="U5")
        np.savez_compressed(args.pieces, county=codes[county], cell=cells[cell], squares=squares)
    _write(shapes["GEOID"].tolist(), totals, args)
    return 0


def _write(codes: list[str], totals: NDArray[np.int64], args: argparse.Namespace) -> None:
    text = io.StringIO()
    writer = csv.writer(text, lineterminator="\n")
    writer.writerow(("county_geoid", *CLASSES.values()))
    mapped = [
        (code, row) for code, row in zip(codes, totals, strict=True) if row[: len(CLASSES)].any()
    ]
    for code, row in mapped:
        writer.writerow((code, *(int(value) for value in row[: len(CLASSES)])))
    ARTIFACT_OUT.write_bytes(gzip.compress(text.getvalue().encode("utf-8"), mtime=0))
    unmapped = {code: int(row[-1]) for code, row in mapped if row[-1]}
    record = {
        "contract": "CountyLandCover2024V1",
        "evidence_class": "Observed",
        "artifact": {
            "path": provenance_path(ARTIFACT_OUT),
            "sha256": sha256(ARTIFACT_OUT),
            "bytes": ARTIFACT_OUT.stat().st_size,
            "rows": len(mapped),
            "unit": "squares of 30 by 30 meters",
        },
        "coverage": {
            "counties": len(mapped),
            "counties_with_no_figure": sorted(set(codes) - {code for code, _ in mapped}),
            "squares_with_no_class": unmapped,
        },
        "inputs": {
            "land_cover": {
                "title": "Annual National Land Cover Database, Collection 1.1, land cover, 2024",
                "agency": "U.S. Geological Survey, with the Multi-Resolution Land Characteristics Consortium",
                "url": "https://www.mrlc.gov/downloads/sciweb1/shared/mrlc/data-bundles/Annual_NLCD_LndCov_2024_CU_C1V1.zip",
                "retrieved": "2026-12-25",
                "license": "Public domain (a work of the United States government)",
                "sha256": sha256(args.cover),
            },
            "county_shapes": {
                "title": "2024 cartographic boundary file, counties, 1:500,000",
                "agency": "U.S. Census Bureau",
                "url": "https://www2.census.gov/geo/tiger/GENZ2024/shp/cb_2024_us_county_500k.zip",
                "retrieved": "2026-12-25",
                "license": "Public domain (a work of the United States government)",
                "sha256": sha256(args.shapes),
            },
        },
    }
    METADATA_OUT.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n", encoding="utf-8")


if __name__ == "__main__":
    raise SystemExit(main())
