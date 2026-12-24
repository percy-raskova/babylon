"""The pictures of the trial card table (`babylon-client --card-table`), cut as the cards' are.

    uv run --frozen python design/bevy-assets/cards/table_prints.py

It writes `assets/cards/table-prints.png` alone. `make_cards.py` writes it with every other sheet.
"""

from itertools import combinations

import card_prints
from PIL import Image

W, H = 264, 180
COLUMNS = 8
INKS_KEPT = 16
INKS = {  # key ink, spot ink, paper
    "ours": card_prints.INKS["ours"],
    "state": card_prints.INKS["state"],
    "fash": ((28, 21, 14), (120, 60, 20), (212, 172, 84)),
    "news": ((34, 31, 28), (178, 30, 34), (205, 198, 184)),
}
# The picture, the part of it, and whose ink. `card_table/words.rs` names them in this order.
PRINTS = {
    "ask": ("concept-metabolic-rift.webp", (0.55, 0.05, 1.0, 0.42), "ours"),
    "assembly": ("group-neighborhood-contact.webp", (0.0, 0.1, 1.0, 0.8), "ours"),
    "bail": ("concept-carceral-circuit.webp", (0.02, 0.55, 0.42, 0.8), "ours"),
    "blockade": ("banner-collapse.webp", (0.0, 0.0, 0.62, 1.0), "ours"),
    "breakfast": ("group-neighborhood-contact.webp", (0.5, 0.36, 0.86, 0.7), "ours"),
    "childcare": ("group-neighborhood-contact.webp", (0.08, 0.44, 0.55, 0.96), "ours"),
    "church": ("hero-liberty.webp", (0.0, 0.0, 0.35, 0.6), "news"),
    "clinic": ("group-neighborhood-contact.webp", (0.0, 0.2, 0.4, 0.56), "ours"),
    "county": ("hero-empire-anatomized.webp", (0.27, 0.04, 0.52, 0.26), "ours"),
    "curb": ("group-neighborhood-contact.webp", (0.4, 0.0, 0.8, 0.32), "news"),
    "deal": ("hero-empire-anatomized.webp", (0.02, 0.05, 0.28, 0.34), "ours"),
    "doors": ("group-neighborhood-contact.webp", (0.55, 0.02, 0.98, 0.34), "ours"),
    "dossier": ("concept-bunker-oracle.webp", (0.44, 0.12, 0.96, 0.44), "state"),
    "f_burn": ("banner-collapse.webp", (0.0, 0.0, 0.4, 1.0), "fash"),
    "f_jump": ("group-workplace-committee.webp", (0.55, 0.3, 1.0, 0.7), "fash"),
    "f_poison": ("group-neighborhood-contact.webp", (0.0, 0.22, 0.48, 0.6), "fash"),
    "f_recruit": ("group-workplace-committee.webp", (0.0, 0.18, 0.62, 0.62), "fash"),
    "fat": ("group-workplace-committee.webp", (0.05, 0.0, 0.95, 0.4), "news"),
    "favors": ("group-wayne-collective.webp", (0.62, 0.4, 1.0, 0.9), "ours"),
    "flood": ("hero-liberty.webp", (0.25, 0.55, 0.95, 1.0), "news"),
    "general": ("hero-red-apparatus.webp", (0.1, 0.1, 0.75, 1.0), "ours"),
    "grudge": ("concept-carceral-circuit.webp", (0.02, 0.0, 0.45, 0.35), "news"),
    "hat": ("concept-metabolic-rift.webp", (0.0, 0.5, 0.45, 0.95), "ours"),
    "hate": ("group-workplace-committee.webp", (0.3, 0.12, 0.9, 0.6), "news"),
    "informant": ("group-neighborhood-contact.webp", (0.52, 0.38, 1.0, 0.98), "state"),
    "inside": ("group-wayne-collective.webp", (0.62, 0.1, 1.0, 0.5), "ours"),
    "killing": ("banner-carceral.webp", (0.18, 0.2, 0.55, 1.0), "news"),
    "kitchen": ("group-neighborhood-contact.webp", (0.08, 0.22, 0.8, 0.74), "ours"),
    "leak": ("group-wayne-collective.webp", (0.28, 0.5, 0.92, 0.98), "ours"),
    "letter": ("concept-bunker-oracle.webp", (0.44, 0.12, 0.96, 0.44), "news"),
    "march": ("hero-red-apparatus.webp", (0.18, 0.72, 0.52, 1.0), "ours"),
    "narrative": ("hero-empire-anatomized.webp", (0.3, 0.06, 0.51, 0.24), "state"),
    "paper": ("group-workplace-committee.webp", (0.36, 0.58, 0.78, 0.96), "ours"),
    "patrol": ("banner-carceral.webp", (0.18, 0.35, 0.52, 1.0), "state"),
    "qrf": ("banner-carceral.webp", (0.0, 0.0, 0.4, 1.0), "state"),
    "quiet": ("group-neighborhood-contact.webp", (0.62, 0.0, 0.95, 0.3), "ours"),
    "raise": ("group-wayne-collective.webp", (0.3, 0.1, 0.7, 0.52), "ours"),
    "rally": ("hero-red-apparatus.webp", (0.6, 0.05, 1.0, 0.6), "news"),
    "refuse": ("group-workplace-committee.webp", (0.45, 0.18, 1.0, 0.66), "ours"),
    "runoff": ("group-workplace-committee.webp", (0.0, 0.2, 0.55, 0.7), "ours"),
    "scatter": ("banner-counties.webp", (0.4, 0.0, 1.0, 1.0), "ours"),
    "school": ("group-wayne-collective.webp", (0.1, 0.12, 0.95, 0.75), "ours"),
    "send": ("group-neighborhood-contact.webp", (0.62, 0.36, 1.0, 0.98), "ours"),
    "study": ("group-wayne-collective.webp", (0.0, 0.3, 0.6, 0.9), "ours"),
    "teachin": ("group-neighborhood-contact.webp", (0.55, 0.22, 0.86, 0.52), "ours"),
    "truce": ("banner-topology.webp", (0.42, 0.0, 1.0, 1.0), "ours"),
    "walkout": ("group-workplace-committee.webp", (0.0, 0.02, 1.0, 0.62), "ours"),
}


def picture(name: str) -> Image.Image:
    source, box, ink = PRINTS[name]
    state = ink == "state"
    return card_prints.cut(
        card_prints.crop(source, box, (W, H)),
        INKS[ink],
        seed=len(name) + ord(name[0]),
        dark=0.30 if state else 0.36,
        pitch=6.5,
        smooth=1.5,
        spot="none" if state else "red",
    )


def sheet() -> Image.Image:
    rows = -(-len(PRINTS) // COLUMNS)
    page = Image.new("RGB", (W * COLUMNS, H * rows), (29, 24, 21))
    for at, name in enumerate(PRINTS):
        page.paste(picture(name), (at % COLUMNS * W, at // COLUMNS * H))
    fine = page.quantize(48, dither=Image.Dither.NONE)
    return page.quantize(palette=few(fine), dither=Image.Dither.NONE)


def few(fine: Image.Image) -> Image.Image:
    """The inks of `fine`, the two nearest made one until `INKS_KEPT` are left.

    Few inks keep the sheet under the repository's limit for one file. Merging the nearest, and
    not the rarest, keeps the red, which is on few of the points.
    """
    palette = fine.getpalette()
    inks = [
        (count, tuple(float(part) for part in palette[at * 3 : at * 3 + 3]))
        for count, at in fine.getcolors()
    ]
    while len(inks) > INKS_KEPT:
        first, second = min(
            combinations(inks, 2),
            key=lambda pair: sum((a - b) ** 2 for a, b in zip(pair[0][1], pair[1][1], strict=True)),
        )
        count = first[0] + second[0]
        mixed = tuple(
            (a * first[0] + b * second[0]) / count for a, b in zip(first[1], second[1], strict=True)
        )
        inks.remove(first)
        inks.remove(second)
        inks.append((count, mixed))
    flat = [round(part) for _, ink in inks for part in ink]
    kept = Image.new("P", (1, 1))
    kept.putpalette(flat + flat[:3] * (256 - len(inks)))
    return kept


def write() -> None:
    sheet().save(card_prints.REPOSITORY / "assets/cards/table-prints.png", optimize=True)


if __name__ == "__main__":
    write()
