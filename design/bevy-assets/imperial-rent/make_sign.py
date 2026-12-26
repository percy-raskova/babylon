"""Forges Φ, the sign of imperial rent, and writes what its shader lights.

Run it from the repository:

    uv run --frozen python design/bevy-assets/imperial-rent/make_sign.py

The iron is a solid: a ring and a horned stem, cut with a chisel. It is seen once, from a little to one side and
above, and what light needs to know of it is kept in pictures: how it takes the light behind it, where it cracks and
in which order. `assets/imperial-rent/sign.wesl` burns the light and lays it on the iron while the game runs.

`sign.toml` beside this file records what each picture is made from.
"""

import hashlib
from pathlib import Path
from typing import Any

import numpy as np
from numpy.typing import NDArray
from PIL import Image
from scipy.ndimage import distance_transform_edt, map_coordinates

Field = NDArray[np.floating[Any]]

HERE = Path(__file__).resolve().parent
REPOSITORY = HERE.parents[2]
RUNTIME = REPOSITORY / "assets" / "imperial-rent"

# The camera, which `sign.wesl` repeats to know where each point of the picture looks at the light.
HALF_VIEW = 2.55
DISTANCE = 9.0
YAW, PITCH = np.radians(-19.0), np.radians(8.0)

# The cuts: the picture's side in pixels, and whether the iron is cut heavier to be read small.
CUTS = ((512, False), (256, False), (128, True), (64, True))
STEPS = 110
GRAIN = 64


def turned(ray: Field) -> Field:
    """Turns a ray of the camera to the side the iron is seen from."""
    x, y, z = ray
    x, z = np.cos(YAW) * x + np.sin(YAW) * z, -np.sin(YAW) * x + np.cos(YAW) * z
    y, z = np.cos(PITCH) * y - np.sin(PITCH) * z, np.sin(PITCH) * y + np.cos(PITCH) * z
    return np.stack([x, y, z]).astype(np.float32)


def eased(low: float, high: float, value: Field) -> Field:
    along = np.clip((value - low) / (high - low), 0, 1)
    return along * along * (3 - 2 * along)


def ellipse(x: Field, y: Field, wide: float, high: float) -> Field:
    near = np.sqrt((x / wide) ** 2 + (y / high) ** 2) + 1e-6
    far = np.sqrt((x / wide**2) ** 2 + (y / high**2) ** 2) + 1e-6
    return near * (near - 1) / far


def chiselled(outline: Field, z: Field, height: float, slope: float) -> Field:
    """The metal rises from its outline to a ridge down the middle."""
    roof = (np.abs(z) - height + slope * outline) / np.sqrt(1 + slope * slope)
    return np.maximum(outline, roof)


def iron(point: Field, heavy: bool) -> Field:
    """How far a point is from the iron."""
    x, y, z = point
    hole = (0.50, 0.68) if heavy else (0.64, 0.82)
    ring = np.maximum(np.sqrt(x * x + y * y) - 1.0, -ellipse(x, y, *hole))
    across, along = np.abs(x), np.abs(y)
    half = (0.205 if heavy else 0.125) + 0.47 * eased(1.38, 2.02, along) ** 1.9
    end = along - (1.78 + 0.95 * across**1.7)
    stem = np.maximum((across - half) * 0.86, end * 0.8)
    ring = chiselled(ring, z, 0.09, 0.95)
    stem = chiselled(stem, z, 0.15, 1.25)
    joint = 0.012
    share = np.clip(0.5 + 0.5 * (stem - ring) / joint, 0, 1)
    return stem * (1 - share) + ring * share - joint * share * (1 - share)


def lattices() -> list[Field]:
    return [
        np.random.default_rng(seed).random((32, 32, 32)).astype(np.float32) for seed in range(6)
    ]


def cloud(grids: list[Field], point: Field, scale: float, octaves: int) -> Field:
    total = np.zeros(point.shape[1:], np.float32)
    weight = 0.5
    for octave in range(octaves):
        at = [(point[axis] * scale) % 32 for axis in range(3)]
        total += weight * map_coordinates(grids[octave % 6], at, order=1, mode="grid-wrap")
        weight *= 0.5
        scale *= 2.03
    return total


def forge(side: int, heavy: bool) -> tuple[Field, Field]:
    """Looks at the iron once, `side` pixels wide, and says what light needs to know of it."""
    row, column = np.mgrid[0:side, 0:side].astype(np.float32)
    right, up = (column + 0.5) / side * 2 - 1, 1 - (row + 0.5) / side * 2
    ones = np.ones_like(right)
    eye = turned(np.stack([0 * ones, 0 * ones, DISTANCE * ones]))
    ray = np.stack([right * HALF_VIEW / DISTANCE, up * HALF_VIEW / DISTANCE, -ones])
    ray = turned(ray / np.linalg.norm(ray, axis=0))
    gone = np.full((side, side), DISTANCE - 3.0, np.float32)
    live, struck = np.ones((side, side), bool), np.zeros((side, side), bool)
    for _ in range(STEPS):
        at = np.nonzero(live)
        if at[0].size == 0:
            break
        gap = iron(eye[:, *at] + ray[:, *at] * gone[at], heavy)
        gone[at] += np.maximum(gap, 0.0006) * 0.72
        struck[at] |= gap < 0.0012
        live[at] = (gap >= 0.0012) & (gone[at] < DISTANCE + 3)
    point = (eye + ray * gone)[:, struck]
    seen = ray[:, struck]

    slope = []
    for axis in range(3):
        step = np.zeros((3, 1), np.float32)
        step[axis] = 0.004
        slope.append(iron(point + step, heavy) - iron(point - step, heavy))
    normal = np.stack(slope)
    normal /= np.linalg.norm(normal, axis=0) + 1e-9

    grids = lattices()
    order = cloud(grids, point, 3.1, 5)
    crack = 1 - np.abs(cloud(grids, point + order * 0.35, 2.2, 4) / 0.47 - 1) * 13
    finer = 1 - np.abs(cloud(grids, point + 3.3 + order * 0.25, 4.6, 4) / 0.47 - 1) * 17
    crack = np.clip(np.maximum(crack, finer * 0.8), 0, 1) ** 1.6
    rough = 0.55 + 0.9 * cloud(grids, point, 14, 3)
    open_sky = np.ones(point.shape[1], np.float32)
    for reach in (0.05, 0.12, 0.24):
        open_sky -= np.clip(reach - iron(point + normal * reach, heavy), 0, None) / reach * 0.28
    open_sky = np.clip(open_sky, 0, 1)

    lamp = np.array([-0.55, 0.62, 0.56], np.float32)
    lamp /= np.linalg.norm(lamp)
    facing = np.clip(lamp @ normal, 0, 1)
    between = lamp[:, None] - seen
    between /= np.linalg.norm(between, axis=0) + 1e-6
    shine = np.clip((between * normal).sum(0), 0, 1) ** 38
    rim = np.clip(1 + (normal * seen).sum(0), 0, 1) ** 2.2
    cold = 0.0098 * (0.35 + 1.5 * facing * rough) * open_sky + shine * 0.1144 * rough + rim * 0.033
    lit = np.clip(-normal[2] * 0.55 + 0.62 * (1 - np.abs(normal[2])), 0, 1)
    lit *= (0.6 + 0.6 * rough) * open_sky

    told = np.zeros((7, side, side), np.float32)
    told[:, struck] = np.stack(
        [np.clip(cold, 0, 0.25), lit, rim, ones[struck], crack, order, np.hypot(point[0], point[1])]
    )
    return told[:4], told[4:]


def shrunk(channel: Field, side: int) -> Field:
    return np.asarray(Image.fromarray(channel).resize((side, side), Image.Resampling.LANCZOS))


def pressed(channel: Field, struck: Field, side: int) -> Field:
    """A channel shrunk within the iron, and carried a little past its edge, so that the edge blends with iron."""
    share = np.clip(shrunk(struck, side), 0, 1)
    within = np.clip(shrunk(channel * struck, side) / np.maximum(share, 1e-3), 0, None)
    row, column = distance_transform_edt(share < 0.5, return_distances=False, return_indices=True)
    return within[row, column]


def bytes_of(*channels: Field) -> NDArray[np.uint8]:
    return (np.clip(np.stack(channels, -1), 0, 1) * 255 + 0.5).astype(np.uint8)


def save(name: str, pixels: NDArray[np.uint8]) -> tuple[str, int]:
    Image.fromarray(pixels).save(RUNTIME / name, optimize=True)
    return name, pixels.shape[0]


def main() -> None:
    RUNTIME.mkdir(parents=True, exist_ok=True)
    made = []
    forged = {heavy: forge(2048 if not heavy else 1024, heavy) for heavy in (False, True)}
    for side, heavy in CUTS:
        (cold, lit, rim, struck), (crack, order, out) = forged[heavy]
        body = [pressed(channel, struck, side) for channel in (cold, lit, rim, crack, order, out)]
        cold, lit, rim, crack, order, out = body
        mask = np.clip(shrunk(struck, side), 0, 1)
        made.append(
            save(f"iron-{side}.png", bytes_of(np.sqrt(cold) * 2, lit / 1.35, np.sqrt(rim), mask))
        )
        made.append(save(f"heat-{side}.png", bytes_of(np.sqrt(crack), order, out / 3)))
    grain = [
        np.random.default_rng(seed).random((GRAIN, GRAIN)).astype(np.float32) for seed in range(4)
    ]
    made.append(save("grain.png", bytes_of(*grain)))

    lines = ["# Written by make_sign.py. Run that to change it.", 'license = "AGPL-3.0-or-later"']
    for name, side in sorted(made):
        digest = hashlib.sha256((RUNTIME / name).read_bytes()).hexdigest()
        lines += [
            "",
            "[[picture]]",
            f'runtime = "assets/imperial-rent/{name}"',
            'source = "design/bevy-assets/imperial-rent/make_sign.py"',
            f"side = {side}",
            f'sha256 = "{digest}"',
        ]
    (HERE / "sign.toml").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
