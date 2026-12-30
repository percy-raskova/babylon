"""Makes the sheets the cards are printed on, their glyphs, their pictures and their sounds.

Run it from the repository, with `rsvg-convert` and `ffmpeg` on the path:

    uv run --frozen python design/bevy-assets/cards/make_cards.py

It writes `assets/cards`. `cards.toml` beside it records what each file is made from.
"""

import hashlib
import io
import subprocess

import card_glyphs
import card_head
import card_prints
import card_sheets
import card_sounds
import numpy as np
from PIL import Image

RUNTIME = card_prints.REPOSITORY / "assets" / "cards"
# A card is shown 152 by 220 pixels: its sheet is drawn at twice that.
CARD = (304, 440)
INDEX = (440, 288)
PRINT = (256, 176)
PRINT_COLUMNS = 5
PRINTS = (
    "organizer",
    "cadre",
    "supporter",
    "workplace",
    "investigation",
    "readiness",
    "captured",
    "sanctuary",
    "patrol",
    "investigator",
    "dossier",
    "narrative",
    "qrf",
    "informant",
)
RED = (178, 30, 34)


def ramp(first, last, steps):
    share = np.linspace(0, 1, steps)[:, None]
    return np.rint(np.array(first) * (1 - share) + np.array(last) * share).astype(int).tolist()


def inks() -> Image.Image:
    """Every ink on every paper, and nothing between two sides."""
    ours, _, bone = card_prints.INKS["ours"]
    state, _, form = card_prints.INKS["state"]
    colours = ramp(ours, bone, 9) + ramp(ours, RED, 5) + ramp(RED, bone, 5) + ramp(state, form, 9)
    palette = Image.new("P", (1, 1))
    flat = [channel for colour in colours for channel in colour]
    palette.putpalette(flat + [0] * (768 - len(flat)))
    return palette


def write(image: Image.Image, name: str, colours: int) -> None:
    small = image.convert("RGBA").quantize(colours, method=Image.Quantize.FASTOCTREE)
    small.save(RUNTIME / name, optimize=True)


def prints() -> Image.Image:
    rows = -(-len(PRINTS) // PRINT_COLUMNS)
    sheet = Image.new("RGB", (PRINT[0] * PRINT_COLUMNS, PRINT[1] * rows), (29, 24, 21))
    for at, name in enumerate(PRINTS):
        picture = card_prints.print_card(name)
        height = picture.width * PRINT[1] // PRINT[0]
        top = (picture.height - height) // 2
        picture = picture.crop((0, top, picture.width, top + height))
        place = (at % PRINT_COLUMNS * PRINT[0], at // PRINT_COLUMNS * PRINT[1])
        sheet.paste(picture.resize(PRINT, Image.LANCZOS), place)
    return sheet.quantize(palette=inks(), dither=Image.Dither.NONE)


def strikes() -> Image.Image:
    """The two ends of a strike, one under the other."""
    width, height = card_prints.STRIKE
    sheet = Image.new("RGB", (width, height * len(card_prints.STRIKES)))
    for at, name in enumerate(card_prints.STRIKES):
        sheet.paste(card_prints.strike_print(name), (0, at * height))
    return sheet.quantize(palette=inks(), dither=Image.Dither.NONE)


def votes() -> Image.Image:
    """The ends of a count and of a bill, one under the other."""
    width, height = card_prints.VOTE
    sheet = Image.new("RGB", (width, height * len(card_prints.VOTES)))
    for at, name in enumerate(card_prints.VOTES):
        sheet.paste(card_prints.vote_print(name), (0, at * height))
    return sheet.quantize(palette=inks(), dither=Image.Dither.NONE)


def glyphs() -> Image.Image:
    png = subprocess.run(  # noqa: S603
        ["rsvg-convert", "--width", "576", "--height", "480"],  # noqa: S607
        input=card_glyphs.atlas_svg().encode(),
        capture_output=True,
        check=True,
    ).stdout
    return Image.open(io.BytesIO(png)).convert("RGBA")


MADE_FROM = {
    "disc.png": "design/bevy-assets/cards/card_head.py",
    "glyphs.png": "design/bevy-assets/cards/card_glyphs.py",
    "head.png": "design/bevy-assets/cards/card_head.py",
    "head-lit.png": "design/bevy-assets/cards/card_head.py",
    "prints.png": "design/bevy-assets/cards/card_prints.py",
    "strikes.png": "design/bevy-assets/cards/card_prints.py",
    "votes.png": "design/bevy-assets/cards/card_prints.py",
    "teeth.png": "design/bevy-assets/cards/card_head.py",
}


def record() -> str:
    """What each file is made from, and its digest: `cards.toml`."""
    lines = ["# Written by make_cards.py. Run that to change it.", 'license = "AGPL-3.0-or-later"']
    for path in sorted(RUNTIME.glob("*.png")):
        size = Image.open(path).size
        source = MADE_FROM.get(path.name, "design/bevy-assets/cards/card_sheets.py")
        lines += [
            "",
            "[[sheet]]",
            f'runtime = "assets/cards/{path.name}"',
            f'source = "{source}"',
            f"width = {size[0]}",
            f"height = {size[1]}",
            f'sha256 = "{hashlib.sha256(path.read_bytes()).hexdigest()}"',
        ]
    for path in sorted(RUNTIME.glob("*.ogg")):
        lines += [
            "",
            "[[sound]]",
            f'runtime = "assets/cards/{path.name}"',
            'source = "design/bevy-assets/cards/card_sounds.py"',
            f'sha256 = "{hashlib.sha256(path.read_bytes()).hexdigest()}"',
        ]
    for at, name in enumerate(PRINTS):
        lines += [
            "",
            "[[print]]",
            f'card = "{name}"',
            f"place = {at}",
            f'cut_from = "assets/visual/{card_prints.CARDS[name][0]}"',
        ]
    for at, name in enumerate(card_prints.STRIKES):
        lines += [
            "",
            "[[strike]]",
            f'ended = "{name}"',
            f"place = {at}",
            f'cut_from = "assets/visual/{card_prints.STRIKES[name][0]}"',
        ]
    for at, name in enumerate(card_prints.VOTES):
        lines += [
            "",
            "[[vote]]",
            f'ended = "{name}"',
            f"place = {at}",
            f'cut_from = "assets/visual/{card_prints.VOTES[name][0]}"',
        ]
    return "\n".join(lines) + "\n"


def main() -> None:
    RUNTIME.mkdir(parents=True, exist_ok=True)
    atlas = glyphs()
    write(atlas, "glyphs.png", 16)
    prints().save(RUNTIME / "prints.png", optimize=True)
    strikes().save(RUNTIME / "strikes.png", optimize=True)
    votes().save(RUNTIME / "votes.png", optimize=True)
    bodies = {
        "handbill": card_sheets.handbill(),
        "form": card_sheets.form(),
        "ticket": card_sheets.ticket(),
        "clipping": card_sheets.clipping(),
        "bill": card_sheets.bill(),
    }
    people = atlas.crop((288, 0, 384, 96))
    bodies["back-state"] = card_sheets.back(
        bodies["form"], people, (58, 74, 84), (28, 38, 46), "state"
    )
    bodies["back-ours"] = card_sheets.back(
        bodies["handbill"], people, (150, 28, 32), (112, 18, 24), "ours"
    )
    for name, body in bodies.items():
        write(body.resize(CARD, Image.LANCZOS), f"{name}.png", 192)
    write(card_sheets.index().resize(INDEX, Image.LANCZOS), "index.png", 192)
    write(card_sheets.pamphlet().resize(INDEX, Image.LANCZOS), "pamphlet.png", 192)
    card_sheets.table().quantize(64, dither=Image.Dither.NONE).save(
        RUNTIME / "table.png", optimize=True
    )
    card_sheets.plate().quantize(48, dither=Image.Dither.NONE).save(
        RUNTIME / "plate.png", optimize=True
    )
    card_head.disc().save(RUNTIME / "disc.png", optimize=True)
    card_head.engraving().save(RUNTIME / "head.png", optimize=True)
    card_head.firelight().save(RUNTIME / "head-lit.png", optimize=True)
    write(card_head.teeth(), "teeth.png", 64)
    card_sounds.main()
    (card_prints.REPOSITORY / "design/bevy-assets/cards/cards.toml").write_text(record())


if __name__ == "__main__":
    main()
