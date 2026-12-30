"""Engraves the head of the empire: the beast of the imperial rent plate, with no figure on it.

The game draws the eyes and the teeth over it from its own numbers. So the head has only their
places: a socket for the one great eye, five small ones on the crown, and an open mouth.

Every place is in plate units, on a plate of 1326 by 634. `SOCKETS`, `MOUTH` and `FRAME` are
repeated in the client, where the eyes and the teeth are laid out.
"""

import numpy as np
from PIL import Image, ImageDraw

PLATE = (1326, 634)
# The part of the plate the picture covers: left, top, right, bottom.
FRAME = (315, 16, 1011, 632)
SCALE = 2
INK = (29, 24, 21)
MIDDLE = 663
SKULL = (MIDDLE, 252, 336, 226)
JAW = (MIDDLE, 408, 296, 214)
EYE = 214
GREAT_EYE = (MIDDLE, EYE)
MOUTH = (MIDDLE, 474, 250, 118)
# Where the crown carries the small eyes, in degrees around the skull.
CROWN = (196, 225, 270, 315, 344)


def socket(degrees: float) -> tuple[float, float]:
    """The middle of a small eye on the crown."""
    turn = np.radians(degrees)
    return SKULL[0] + 308 * np.cos(turn), SKULL[1] + 199 * np.sin(turn)


SOCKETS = tuple(socket(degrees) for degrees in CROWN)


def ellipse(x, y, shape):
    """Under one inside the ellipse, one on it, and over one outside."""
    middle_x, middle_y, wide, high = shape
    return ((x - middle_x) / wide) ** 2 + ((y - middle_y) / high) ** 2


def brow(x, _y):
    """The distance from the great eye's middle, and the line the brow runs along."""
    away = np.abs(x - GREAT_EYE[0])
    line = GREAT_EYE[1] - 80 - np.maximum(away - 30, 0) * 0.42
    return away, line + np.maximum(away - 170, 0) ** 2 * 0.003


def relief(x, y):
    """How high the flesh stands over the paper."""

    def swell(middle_x, middle_y, wide, high, height):
        return height * np.exp(-ellipse(x, y, (middle_x, middle_y, wide, high)))

    skull = 190 * np.sqrt(np.clip(1 - ellipse(x, y, SKULL), 0, None))
    jaw = 165 * np.sqrt(np.clip(1 - ellipse(x, y, JAW), 0, None))
    height = np.maximum(skull, jaw)
    away, line = brow(x, y)
    height += 46 * np.exp(-(((away - 70) / 110) ** 2) - ((y - line) / 19) ** 2)
    height -= 26 * np.exp(-(((away - 60) / 90) ** 2) - ((y - line - 25) / 11) ** 2)
    eye_x, eye_y = GREAT_EYE
    height -= swell(eye_x, eye_y, 98, 92, 100)
    for side in (-1, 1):
        height -= swell(eye_x + side * 225, eye_y + 95, 52, 66, 34)
        height += swell(eye_x + side * 150, eye_y + 118, 92, 24, 40)
    for fold in (-1, 0, 1):
        deep = 46 * (0.6 if fold else 0.9)
        height -= swell(MIDDLE + fold * 62, 92 - abs(fold) * 8, 7, 22, deep)
    height += swell(MIDDLE, 350, 200, 18, 20) + swell(MIDDLE, 612, 180, 18, 22)
    for small_x, small_y in SOCKETS:
        height -= swell(small_x, small_y, 25, 25, 30)
        height += swell(small_x, small_y - 24, 26, 9, 9)
    return height


def shade(x, y, height):
    """How dark each point is under a lamp at the upper left."""
    down, across = np.gradient(height, 1 / SCALE)
    long = np.sqrt(across**2 + down**2 + 1)
    light = np.clip((0.45 * across + 0.62 * down + 0.64) / long, -0.2, 1)
    dark = np.clip(0.78 - 0.80 * light, 0.03, 0.93)
    away, line = brow(x, y)
    under = np.exp(-(((away - 55) / 95) ** 4) - ((y - line - 17) / 11) ** 2)
    pit = 1 - 0.62 * ellipse(x, y, (*GREAT_EYE, 112, 106))
    return np.maximum(np.maximum(dark, 0.9 * under), np.clip(pit, 0, 0.9))


def lines(phase, dark):
    """The engraver's lines: each as wide as its place is dark."""
    edge = np.abs(phase - np.floor(phase) - 0.5) * 2
    return np.clip((dark - edge) * 4 + 0.5, 0, 1)


def engraved():
    """How much of each place on `FRAME` the engraver's lines cover, and where the place is.

    The plate is dark, so the lines are what the light catches. The mouth is left empty.
    """
    left, top, right, bottom = FRAME
    y, x = np.mgrid[top * SCALE : bottom * SCALE, left * SCALE : right * SCALE] / SCALE
    height = relief(x, y)
    dark = shade(x, y, height)
    mouth = ellipse(x, y, MOUTH)
    nose = np.minimum(
        ellipse(x, y, (MIDDLE - 13, 331, 9, 13)), ellipse(x, y, (MIDDLE + 13, 331, 9, 13))
    )
    dark = np.where(nose < 1, 0.98, dark)
    line = lines((y - height * 0.36 + np.sin(x / 90) * 2) / 4.3, dark)
    crossed = lines(
        (x * 0.8 + y * 0.45 + height * 0.22) / 4.6, np.clip((dark - 0.55) * 1.5, 0, 0.9)
    )
    line = np.maximum(line, np.where(dark > 0.5, crossed, 0))
    outline = np.minimum(ellipse(x, y, SKULL), ellipse(x, y, JAW))
    line = line * np.clip((1 - outline) / 0.03, 0, 1)
    line = np.maximum(line, 0.95 * np.exp(-(((np.sqrt(outline) - 1) / 0.006) ** 2)))
    line = np.where(mouth < 1, 0, line)
    lip = np.exp(-(((np.sqrt(mouth) - 1) / 0.018) ** 2))
    line = np.maximum(line, np.where(outline < 1, lip, 0)) * 0.93
    return line, x, y


def white(cover) -> Image.Image:
    """White that covers its place by `cover`, for the plate to colour.

    Sixteen depths are enough for lines this fine, and keep the file small.
    """
    sheet = Image.fromarray(np.rint(np.clip(cover, 0, 1) * 15).astype(np.uint8), "P")
    sheet.putpalette([255] * 48)
    sheet.info["transparency"] = bytes(range(0, 256, 17))
    return sheet


def engraving() -> Image.Image:
    """The lines of the head."""
    return white(engraved()[0])


def firelight() -> Image.Image:
    """The same lines as the fire in the great eye lights them: only those near it."""
    line, x, y = engraved()
    return white(line * np.exp(-((np.hypot(x - MIDDLE, (y - EYE) * 1.1) / 175) ** 1.5)))


def disc() -> Image.Image:
    """A round spot. The game lays an eye out of them: its white, its ring and its pupil."""
    side = 96
    y, x = np.mgrid[0:side, 0:side] + 0.5 - side / 2
    return white(np.clip(side / 2 - np.hypot(x, y), 0, 1))


# One tooth is as wide as its base and 1.75 times as long.
TOOTH = (96, 168)
TEETH = {"home": (200, 50, 47), "work": (239, 226, 196), "got": (238, 180, 60)}


def tooth(colour, hatched) -> Image.Image:
    """One tooth that points down, in ink over a flat colour, with a light along its left side."""
    wide, high = (side * 4 for side in TOOTH)

    def curve(start, first, second, end):
        turn = np.linspace(0, 1, 40)[:, None]
        points = [np.array(point, float) for point in (start, first, second, end)]
        weights = ((1 - turn) ** 3, 3 * turn * (1 - turn) ** 2, 3 * turn**2 * (1 - turn), turn**3)
        return sum(weight * point for weight, point in zip(weights, points, strict=True))

    left = curve((-0.47, 0), (-0.42, 0.45), (-0.12, 0.86), (0.05, 0.985))
    right = curve((0.05, 0.985), (0.2, 0.8), (0.44, 0.42), (0.47, 0))
    outline = [((x + 0.5) * wide, y * high) for x, y in np.vstack([left, right])]
    shape = Image.new("L", (wide, high))
    ImageDraw.Draw(shape).polygon(outline, fill=255)
    body = Image.new("RGB", (wide, high), colour)
    pen = ImageDraw.Draw(body)
    if hatched:
        for at in range(-high, wide, 26):
            pen.line([(at, high), (at + high, 0)], fill=INK, width=4)
    lit = curve((-0.2, 0.08), (-0.18, 0.3), (-0.12, 0.6), (0, 0.78))
    paler = tuple(round(channel + (255 - channel) * 0.45) for channel in colour)
    pen.line([((x + 0.5) * wide, y * high) for x, y in lit], fill=paler, width=22)
    pen.line([*outline, outline[0]], fill=(11, 8, 7), width=16, joint="curve")
    body.putalpha(shape)
    return body.resize(TOOTH, Image.LANCZOS)


def teeth() -> Image.Image:
    """The three kinds of tooth in a row: unpaid work at home, paid work, and what a workplace got."""
    row = Image.new("RGBA", (TOOTH[0] * len(TEETH), TOOTH[1]))
    for place, (kind, colour) in enumerate(TEETH.items()):
        row.paste(tooth(colour, hatched=kind == "home"), (place * TOOTH[0], 0))
    return row
