"""Block prints for the cards, cut from Babylon's own illustrations."""

from pathlib import Path

import numpy as np
from PIL import Image
from scipy import ndimage as nd

REPOSITORY = Path(__file__).resolve().parents[3]
ILLUSTRATIONS = REPOSITORY / "assets" / "visual"
W, H = 440, 300
INKS = {  # key ink, spot ink, paper
    "ours": ((29, 24, 21), (178, 30, 34), (236, 224, 198)),
    "state": ((24, 33, 40), (84, 110, 120), (196, 203, 192)),
}


def crop(src, box, size=(W, H), flip=False):
    im = Image.open(ILLUSTRATIONS / src).convert("RGB")
    w, h = im.size
    x0, y0, x1, y1 = [int(round(v)) for v in (box[0] * w, box[1] * h, box[2] * w, box[3] * h)]
    # match the aspect by growing about the centre
    cw, ch = x1 - x0, y1 - y0
    want = size[0] / size[1]
    if cw / ch < want:
        d = ch * want - cw
        x0 -= d / 2
        x1 += d / 2
    else:
        d = cw / want - ch
        y0 -= d / 2
        y1 += d / 2
    dx = max(0, -x0) - max(0, x1 - w)
    dy = max(0, -y0) - max(0, y1 - h)
    x0 += dx
    x1 += dx
    y0 += dy
    y1 += dy
    im = im.crop((int(x0), int(y0), int(x1), int(y1))).resize(
        (size[0] * 2, size[1] * 2), Image.LANCZOS
    )
    return im.transpose(Image.FLIP_LEFT_RIGHT) if flip else im


def eq(L, tiles=(4, 6), clip=2.6):
    h, w = L.shape
    ty, tx = tiles
    # contrast-limited equalisation on a coarse grid, blended
    maps = np.zeros((ty, tx, 256))
    for i in range(ty):
        for j in range(tx):
            t = L[i * h // ty : (i + 1) * h // ty, j * w // tx : (j + 1) * w // tx]
            hist = np.histogram(t, 256, (0, 1))[0].astype(float)
            lim = clip * hist.mean()
            ex = np.maximum(hist - lim, 0).sum()
            hist = np.minimum(hist, lim) + ex / 256
            c = hist.cumsum()
            maps[i, j] = c / c[-1]
    yy = np.clip((np.arange(h) + 0.5) * ty / h - 0.5, 0, ty - 1)
    xx = np.clip((np.arange(w) + 0.5) * tx / w - 0.5, 0, tx - 1)
    y0 = np.floor(yy).astype(int)
    x0 = np.floor(xx).astype(int)
    y1 = np.minimum(y0 + 1, ty - 1)
    x1 = np.minimum(x0 + 1, tx - 1)
    fy = (yy - y0)[:, None]
    fx = (xx - x0)[None, :]
    b = np.clip((L * 255).astype(int), 0, 255)

    def g(a, c):
        return maps[a[:, None], c[None, :], b]

    return (
        g(y0, x0) * (1 - fy) * (1 - fx)
        + g(y0, x1) * (1 - fy) * fx
        + g(y1, x0) * fy * (1 - fx)
        + g(y1, x1) * fy * fx
    )


def cut(im, inks, dark=0.36, light=0.66, angle=28, pitch=9.0, spot="red", seed=1, smooth=2.0):
    a = np.asarray(im).astype(float) / 255
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    L = 0.3 * r + 0.59 * g + 0.11 * b
    L = nd.gaussian_filter(L, smooth)
    L = eq(L)
    L = np.clip(L + 1.1 * (L - nd.gaussian_filter(L, 9)), 0, 1)
    h, w = L.shape
    yy, xx = np.mgrid[0:h, 0:w]
    rng = np.random.default_rng(seed)
    wob = nd.gaussian_filter(rng.normal(size=(h, w)), 22)
    wob /= wob.std()
    th = np.deg2rad(angle)
    ph = (xx * np.sin(th) + yy * np.cos(th) + 5 * wob + 18 * (L - 0.5)) / pitch * 2 * np.pi
    tone = np.clip((L - dark) / (light - dark), 0, 1)  # 0 = solid ink, 1 = bare paper
    line = np.cos(ph) * 0.5 + 0.5  # the gouge
    ink = line > tone * 1.02
    ink = np.where(dark > L, True, np.where(light < L, False, ink))
    ink = nd.gaussian_filter(ink.astype(float), 1.0) > 0.5
    grain = nd.gaussian_filter(rng.normal(size=(h, w)), 1.3)
    grain /= grain.std()
    worn = nd.gaussian_filter(rng.normal(size=(h, w)), 14)
    worn /= worn.std()
    key = ink & ~(grain > 1.9 - 0.35 * np.clip(worn, 0, 3))
    sat = np.clip((r - np.maximum(g, b)) / (np.maximum(r, 0.05)), 0, 1)
    red = nd.gaussian_filter(((sat > 0.42) & (r > 0.16)).astype(float), 3) > 0.5
    if spot == "sky":
        red = nd.gaussian_filter((L > 0.80).astype(float), 3) > 0.5
    if spot == "none":
        red[:] = False
    k, s, p = [np.array(c, float) for c in inks]
    out = np.broadcast_to(p, (h, w, 3)).copy()
    miss = (3, -2)
    red = np.roll(red, miss, (0, 1))
    out[red & (grain < 2.0)] = s
    out[key] = k * 1.0
    out += grain[..., None] * 2.2
    return Image.fromarray(np.clip(out, 0, 255).astype("uint8")).resize(
        (w // 2, h // 2), Image.LANCZOS
    )


G = "group-wayne-collective.webp"
N = "group-neighborhood-contact.webp"
K = "group-workplace-committee.webp"
B = "concept-bunker-oracle.webp"
C = "concept-carceral-circuit.webp"
M = "concept-metabolic-rift.webp"
E = "hero-empire-anatomized.webp"
R = "hero-red-apparatus.webp"
BC = "banner-carceral.webp"
BX = "banner-collapse.webp"
LM = "concept-living-map.webp"
CARDS = {
    "organizer": (G, (0.30, 0.12, 0.68, 0.55), "ours", {}),
    "cadre": (G, (0.62, 0.12, 1.0, 0.52), "ours", {}),
    "supporter": (N, (0.0, 0.20, 0.92, 0.66), "ours", {}),
    "workplace": (K, (0.0, 0.0, 1.0, 0.62), "ours", {}),
    "investigation": (G, (0.26, 0.46, 0.94, 0.96), "ours", {}),
    "readiness": (K, (0.38, 0.60, 0.76, 0.94), "ours", {"spot": "none"}),
    "captured": (C, (0.62, 0.62, 0.96, 0.94), "ours", {}),
    "sanctuary": (N, (0.40, 0.0, 1.0, 0.34), "ours", {}),
    "patrol": (BC, (0.18, 0.35, 0.52, 1.0), "state", {"spot": "red"}),
    "investigator": (B, (0.10, 0.0, 0.95, 0.75), "state", {"dark": 0.30}),
    "dossier": (B, (0.44, 0.12, 0.96, 0.44), "state", {"dark": 0.30}),
    "narrative": (E, (0.30, 0.06, 0.51, 0.24), "state", {"spot": "none"}),
    "qrf": (BC, (0.30, 0.08, 0.56, 0.9), "state", {}),
    "informant": (N, (0.52, 0.38, 1.0, 0.98), "state", {"spot": "none"}),
}

# How a strike ended, across the top of its page: a crowd in the street under the red beam for a win, and people going
# back through the gate, in the State's ink, for a loss.
STRIKE = (1410, 300)
STRIKES = {
    "won": (R, (0.0, 0.615, 1.0, 0.993), "ours", {"pitch": 7.0, "seed": 3}),
    "lost": (K, (0.0, 0.24, 1.0, 0.4528), "state", {"spot": "none", "seed": 4}),
}

# How the county voted, and how its commission did: the people round the county's map, and the courthouse, for a count;
# a meeting under the window that looks out on the homes, and the chamber, for a bill. They are lower than a strike's,
# because the seats of the commission stand under them.
VOTE = (1410, 220)
VOTES = {
    "seats-won": (G, (0.0, 0.195, 1.0, 0.351), "ours", {"pitch": 7.0, "seed": 5}),
    "seats-lost": (C, (0.02, 0.03, 0.60, 0.1205), "state", {"spot": "none", "seed": 10}),
    "bill-won": (N, (0.0, 0.25, 1.0, 0.406), "ours", {"pitch": 7.0, "seed": 6}),
    "bill-lost": (E, (0.27, 0.115, 0.55, 0.1927), "state", {"spot": "none", "seed": 9}),
}


def vote_print(name: str) -> Image.Image:
    """The picture of a vote that ended so, 1410 by 220 pixels."""
    source, box, inks, options = VOTES[name]
    return cut(crop(source, box, VOTE), INKS[inks], **options)


def strike_print(name: str) -> Image.Image:
    """The picture of a strike that ended so, 1410 by 300 pixels."""
    source, box, inks, options = STRIKES[name]
    return cut(crop(source, box, STRIKE), INKS[inks], **options)


def print_card(name: str) -> Image.Image:
    """The picture of the card `name`, 440 by 300 pixels."""
    source, box, inks, options = CARDS[name]
    return cut(crop(source, box), INKS[inks], seed=len(name), **options)
