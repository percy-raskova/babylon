"""The action glyphs: one white cut on a transparent cell each, tinted by the game."""

import math


def P(d, **k):
    return f'<path d="{d}"' + "".join(f' {a.replace("_", "-")}="{v}"' for a, v in k.items()) + "/>"


def person(x, y, s=1):
    return f'<g transform="translate({x} {y}) scale({s})"><path d="M-6-10 L0-14 L7-11 L7-3 L2 2 L-4 1 L-7-4Z"/><path d="M-13 22 L-12 8 L-5 4 L6 4 L13 9 L14 22Z"/></g>'


def gear(cx, cy, r, n=8):
    pts = []
    for i in range(n):
        a = i * 2 * math.pi / n
        for da, rr in ((-0.24, r * 0.76), (-0.17, r), (0.17, r), (0.24, r * 0.76)):
            pts.append(f"{cx + rr * math.cos(a + da):.1f} {cy + rr * math.sin(a + da):.1f}")
    return "M" + " L".join(pts) + "Z"


def hole(cx, cy, r):
    return f"M{cx - r} {cy} A{r} {r} 0 1 0 {cx + r} {cy} A{r} {r} 0 1 0 {cx - r} {cy}Z"


G = {}
G["street"] = (
    P("M5 42 L23 40 L24 53 L6 55Z")
    + P("M27 40 L45 42 L44 54 L28 53Z")
    + P("M48 42 L60 41 L59 54 L48 54Z")
    + P("M13 25 L32 24 L33 37 L14 37Z")
    + P("M36 24 L54 26 L53 38 L37 37Z")
    + P("M24 9 L43 10 L42 21 L25 21Z")
)
G["word"] = P(
    "M6 9 L58 7 L57 42 L34 43 L20 57 L21 43 L7 44Z M14 17 L14 21 L50 19 L50 15Z M14 26 L14 30 L43 29 L43 25Z M14 34 L14 37 L34 36 L34 33Z",
    fill_rule="evenodd",
)
G["eyes"] = (
    P(
        "M3 33 L16 19 L32 13 L48 19 L61 32 L47 46 L32 51 L16 46Z M12 33 L20 41 L32 45 L44 41 L52 32 L44 24 L32 19 L20 24Z",
        fill_rule="evenodd",
    )
    + P(hole(32, 32, 9.5) + hole(35, 29, 3), fill_rule="evenodd")
    + P("M8 14 L13 10 L19 17 L15 20Z M30 3 L35 3 L34 10 L30 10Z M51 10 L56 14 L50 20 L46 17Z")
)
G["organize"] = (
    person(16, 32, 0.86)
    + person(49, 32, 0.86)
    + f'<g stroke="#000" stroke-width="0">{person(32, 34, 1.2)}</g>'
    + P("M3 60 L4 55 L60 54 L61 60Z")
)
G["workplace"] = P(
    "M5 57 L6 30 L20 21 L20 31 L34 21 L34 31 L43 25 L44 6 L53 5 L55 57Z M12 40 L12 47 L19 47 L19 40Z M25 40 L25 47 L32 47 L32 40Z M38 40 L38 57 L46 57 L46 40Z",
    fill_rule="evenodd",
)
G["agitate"] = (
    P("M6 25 L18 23 L46 8 L48 50 L19 39 L7 39Z")
    + P("M13 42 L23 43 L27 58 L18 59Z")
    + P("M52 22 L60 18 L61 22 L53 26Z M52 29 L62 29 L62 33 L52 33Z M52 36 L60 41 L58 44 L51 40Z")
)
G["hold"] = P(
    "M12 4 L52 5 L52 12 L47 13 L45 24 L36 32 L46 42 L47 52 L53 53 L52 60 L11 59 L12 52 L17 51 L19 41 L28 32 L19 23 L17 13 L12 12Z M23 13 L25 21 L32 27 L39 21 L41 13Z M32 38 L25 45 L23 51 L41 51 L39 45Z",
    fill_rule="evenodd",
)
G["collect"] = P(
    "M9 25 L55 24 L52 59 L13 60Z M23 30 L23 35 L42 34 L42 29Z", fill_rule="evenodd"
) + P(hole(32, 12, 9.5) + "M30 7 L34 7 L34 17 L30 17Z", fill_rule="evenodd")
G["aid"] = P("M4 33 L60 32 L55 46 L44 55 L44 60 L20 60 L20 55 L9 46Z") + P(
    "M18 28 L15 21 L20 15 L17 7 L22 5 L25 14 L20 21 L23 28Z M31 28 L28 20 L33 13 L30 5 L35 3 L38 12 L33 20 L36 28Z M44 28 L41 21 L46 15 L43 7 L48 5 L51 14 L46 21 L49 28Z"
)
G["ship"] = P(
    "M4 26 L22 18 L40 25 L40 50 L22 59 L4 51Z M20 30 L9 27 L9 48 L20 53Z M24 30 L24 53 L36 47 L36 28Z",
    fill_rule="evenodd",
) + P("M38 9 L49 9 L49 3 L62 13 L50 23 L50 17 L38 17Z")
G["inquiry"] = P(
    "M24 4 L40 7 L47 20 L43 34 L62 53 L54 61 L35 43 L22 46 L8 39 L3 25 L9 10Z M24 12 L14 16 L11 25 L15 34 L24 38 L34 34 L39 24 L35 14Z",
    fill_rule="evenodd",
) + P("M16 25 L18 19 L25 17 L25 21 L21 22 L20 26Z")
G["march"] = P("M13 3 L20 3 L21 61 L14 61Z") + P(
    "M23 6 L38 10 L47 6 L61 9 L53 21 L60 33 L46 31 L36 35 L23 31Z"
)
G["strike"] = (
    P(gear(29, 34, 27) + hole(29, 34, 10), fill_rule="evenodd")
    + P("M46 2 L62 5 L60 13 L14 62 L5 57Z", fill="#000")
    + P("M50 5 L59 7 L58 12 L15 57 L9 54Z")
)
G["withdraw"] = P(
    "M27 7 L28 19 L47 20 L59 31 L59 47 L49 58 L22 59 L22 50 L45 49 L50 44 L50 34 L43 29 L28 29 L28 41 L5 24Z"
)
G["doctrine"] = P(
    "M4 12 L17 8 L30 14 L30 54 L17 48 L4 52Z M34 14 L47 8 L60 12 L60 52 L47 48 L34 54Z M47 17 L49 24 L56 24 L51 29 L53 36 L47 32 L41 36 L43 29 L38 24 L45 24Z M10 19 L10 23 L24 25 L24 21Z M10 28 L10 32 L24 34 L24 30Z M10 37 L10 41 L24 43 L24 39Z",
    fill_rule="evenodd",
)
G["ballot"] = P("M5 32 L59 31 L57 60 L7 60Z M17 38 L17 43 L48 42 L48 37Z", fill_rule="evenodd") + P(
    "M20 4 L45 6 L43 28 L19 28Z M25 15 L30 23 L40 12 L37 9 L30 17 L28 12Z", fill_rule="evenodd"
)
G["canvass"] = (
    P(
        "M12 4 L46 3 L47 61 L11 61Z M18 10 L18 28 L40 28 L40 10Z M18 34 L18 55 L40 55 L40 34Z",
        fill_rule="evenodd",
    )
    + P(hole(43, 32, 2.6), fill="#000")
    + P("M51 17 L58 12 L61 16 L53 21Z M52 27 L62 27 L62 31 L52 31Z M51 37 L60 42 L57 46 L50 41Z")
)
G["bill"] = P(
    "M12 4 L52 4 L51 14 L52 46 L42 46 L42 60 L36 55 L30 60 L30 46 L12 47Z M19 11 L19 15 L45 14 L45 10Z M19 20 L19 24 L45 23 L45 19Z M19 29 L19 33 L34 32 L34 28Z",
    fill_rule="evenodd",
) + P(hole(36, 41, 9) + hole(36, 41, 4), fill_rule="evenodd")
G["hearing"] = P(
    "M24 5 L39 4 L42 11 L41 27 L36 33 L27 33 L22 27 L22 11Z M26 11 L26 14 L38 13 L38 10Z M26 18 L26 21 L38 20 L38 17Z",
    fill_rule="evenodd",
) + P(
    "M13 23 L18 23 L20 34 L28 40 L36 40 L44 34 L46 23 L51 23 L49 37 L39 45 L35 46 L35 54 L49 55 L49 61 L15 61 L15 55 L29 54 L29 46 L24 45 L15 37Z"
)
G["contact"] = (
    P("M6 6 L58 5 L58 58 L7 59Z M12 12 L12 52 L52 52 L52 11Z", fill_rule="evenodd")
    + person(27, 32, 0.8)
    + P("M41 20 L49 20 L49 24 L41 24Z M41 29 L49 29 L49 33 L41 33Z M41 38 L49 38 L49 42 L41 42Z")
)
G["pause"] = P("M12 8 L27 7 L26 57 L13 56Z M37 7 L52 8 L51 56 L38 57Z")
G["resume"] = P("M14 5 L56 31 L15 59Z")
G["send"] = (
    person(17, 34, 0.95)
    + person(33, 30, 0.72)
    + P("M36 40 L49 40 L49 32 L62 46 L49 60 L49 52 L36 52Z")
)
G["cash"] = P(hole(32, 32, 28) + hole(32, 32, 22), fill_rule="evenodd") + P(
    "M29 14 L35 14 L35 18 L43 21 L41 27 L33 24 L27 26 L29 30 L39 32 L44 38 L42 45 L35 48 L35 52 L29 52 L29 48 L20 44 L23 38 L31 42 L36 41 L35 37 L25 35 L20 29 L22 21 L29 18Z"
)
G["hours"] = P(hole(32, 32, 28) + hole(32, 32, 21), fill_rule="evenodd") + P(
    "M29 15 L35 15 L35 30 L46 38 L42 43 L29 34Z"
)
G["home"] = P(
    "M3 32 L31 6 L43 16 L43 9 L51 9 L51 23 L61 32 L54 37 L54 59 L38 59 L38 42 L26 42 L26 59 L10 59 L10 37Z"
)
G["news"] = P(
    "M5 9 L49 7 L50 17 L60 17 L59 54 L54 59 L9 58 L5 53Z M12 14 L12 21 L43 20 L43 13Z M12 26 L12 42 L27 42 L27 26Z M31 26 L31 30 L43 30 L43 26Z M31 34 L31 38 L43 38 L43 34Z M12 47 L12 51 L43 51 L43 47Z M50 23 L50 50 L54 50 L54 23Z",
    fill_rule="evenodd",
)
G["cell"] = P(
    "M7 4 L58 5 L57 60 L6 59Z M14 11 L14 53 L18 53 L18 11Z M25 11 L25 53 L29 53 L29 11Z M36 11 L36 53 L40 53 L40 11Z M47 11 L47 53 L51 53 L51 11Z",
    fill_rule="evenodd",
)
G["shield"] = P(
    "M32 3 L58 11 L56 37 L45 53 L32 62 L19 53 L8 37 L6 11Z M32 11 L13 17 L15 35 L24 47 L32 53 L40 47 L49 35 L51 17Z",
    fill_rule="evenodd",
) + P("M19 27 L45 26 L45 32 L19 33Z M23 37 L41 36 L39 42 L25 42Z")
G["withheld"] = P(
    "M17 27 L17 17 L24 6 L40 6 L47 17 L47 27 L54 27 L53 60 L10 60 L10 27Z M24 27 L40 27 L40 18 L36 13 L28 13 L24 18Z M29 37 L29 51 L35 51 L35 37Z",
    fill_rule="evenodd",
)
ORDER = list(G)


def atlas_svg() -> str:
    """The atlas as one SVG: thirty cells, six wide, white on nothing."""
    # Black strokes cut through a glyph: a luminance mask turns them into holes.
    cells = [
        f'<g id="{name}" transform="translate({i % 6 * 64 + 4} {i // 6 * 64 + 4}) scale(.875)">{G[name]}</g>'
        for i, name in enumerate(ORDER)
    ]
    return "\n".join(
        [
            '<svg xmlns="http://www.w3.org/2000/svg" width="576" height="480" viewBox="0 0 384 320" fill="#fff">',
            '<defs><mask id="cut" maskUnits="userSpaceOnUse" x="0" y="0" width="384" height="320">',
            *cells,
            '</mask></defs><rect width="384" height="320" fill="#fff" mask="url(#cut)"/></svg>',
        ]
    )
