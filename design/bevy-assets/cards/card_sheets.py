"""The bodies of the card families: paper, outline and printed rules. No words, no figures."""

import numpy as np
from PIL import Image, ImageDraw, ImageFilter
from scipy import ndimage as nd

W, H = 464, 672
S = 2


def noise(rng, s, shape=(H * S, W * S)):
    n = nd.gaussian_filter(rng.normal(size=shape), s * S, mode="wrap")
    return n / n.std()


def paper(base, rng, shape=(H * S, W * S), fibre=1.0, stain=1.0):
    n = (
        noise(rng, 0.6, shape) * 2.6 * fibre
        + noise(rng, 2.2, shape) * 1.8
        + noise(rng, 40, shape) * 3.2 * stain
    )
    f = nd.gaussian_filter(rng.normal(size=shape), (0.5, 9))
    f /= f.std()
    n += f * 1.6 * fibre
    a = np.array(base, float) + n[..., None] * np.array([1, 1, 0.92])
    return a


def edge_shade(alpha, amount=34, width=16):
    d = nd.distance_transform_edt(alpha > 127)
    return -amount * np.exp(-d / (width * S))


def finish(rgb, alpha, size=(W, H), shade=34, width=16):
    rgb = rgb + edge_shade(alpha, shade, width)[..., None] * np.array([0.8, 1, 1.2])
    a = Image.fromarray(alpha.astype("uint8")).filter(ImageFilter.GaussianBlur(0.7))
    im = Image.fromarray(np.clip(rgb, 0, 255).astype("uint8")).convert("RGB")
    im.putalpha(a)
    im = im.resize(size, Image.LANCZOS)
    return im


def poly(points, size=(W, H)):
    m = Image.new("L", (size[0] * S, size[1] * S), 0)
    ImageDraw.Draw(m).polygon([(x * S, y * S) for x, y in points], fill=255)
    return np.asarray(m).astype(float)


def rough(rng, a, b, amp, step=7):
    (x0, y0), (x1, y1) = a, b
    L = np.hypot(x1 - x0, y1 - y0)
    n = max(2, int(L / step))
    t = np.linspace(0, 1, n, endpoint=False)
    j = np.cumsum(rng.normal(size=n))
    j -= np.linspace(j[0], j[-1], n)
    j = j / (abs(j).max() + 1e-6) * amp * 0.6 + rng.normal(size=n) * amp * 0.35
    j[0] = 0
    nx, ny = -(y1 - y0) / L, (x1 - x0) / L
    return [
        (x0 + (x1 - x0) * q + nx * k, y0 + (y1 - y0) * q + ny * k)
        for q, k in zip(t, j, strict=True)
    ]


def draw(rgb, fn):
    "Prints onto the paper: ink sits in the grain."
    h, w = rgb.shape[:2]
    lay = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(lay)
    fn(d)
    ink = np.asarray(lay).astype(float)
    a = ink[..., 3:] / 255
    g = nd.gaussian_filter(np.random.default_rng(5).normal(size=(h, w)), 1.1)
    g /= g.std()
    a = a * np.clip(1.03 - 0.10 * np.maximum(g - 1.1, 0)[..., None] * 4, 0, 1)
    return rgb * (1 - a) + ink[..., :3] * a


def R(d, x0, y0, x1, y1, c, wd=None):
    box = [x0 * S, y0 * S, x1 * S, y1 * S]
    if wd:
        d.rectangle(box, outline=c, width=int(wd * S))
    else:
        d.rectangle(box, fill=c)


INK = (29, 24, 21, 255)
RED = (166, 27, 31, 255)


def handbill():
    rng = np.random.default_rng(3)
    m = 10
    pts = (
        rough(rng, (m, m), (W - m, m + 2), 2.5)
        + rough(rng, (W - m, m + 2), (W - m - 2, H - 30), 2.5)
        + rough(rng, (W - m - 2, H - 30), (m + 2, H - 22), 11, 5)
        + rough(rng, (m + 2, H - 22), (m, m), 2.5)
    )
    a = poly(pts)
    p = paper((232, 219, 190), rng)

    def ink(d):
        R(d, 24, 26, W - 24, 104, INK)
        R(d, 24, 112, W - 24, 117, RED)
        for x in (60, W - 60):
            d.ellipse([(x - 7) * S, (15 - 3) * S, (x + 7) * S, (15 + 4) * S], fill=(70, 60, 50, 90))

    p = draw(p, ink)
    # the torn foot shows the paper's lighter core
    d = nd.distance_transform_edt(a > 127)
    yy = np.arange(H * S)[:, None]
    core = (d < 9 * S + 3 * noise(rng, 2)) & (yy > (H - 60) * S)
    p[core] = p[core] * 0.35 + np.array([250, 243, 224]) * 0.65
    return finish(p, a, shade=26)


def form():
    rng = np.random.default_rng(4)
    m = 10
    pts = [(m, m), (W - 70, m), (W - m, 70), (W - m, H - m), (m, H - m)]
    a = poly(pts)
    im = Image.fromarray(a.astype("uint8"))
    d = ImageDraw.Draw(im)
    for y in (60, H - 60):
        d.ellipse([(30 - 9) * S, (y - 9) * S, (30 + 9) * S, (y + 9) * S], fill=0)
    a = np.asarray(im).astype(float)
    p = paper((186, 195, 183), rng, fibre=0.7, stain=0.7)
    B = (26, 37, 46, 255)

    def ink(d):
        R(d, 56, 28, W - 84, 31, B)
        R(d, 56, 98, W - 26, 100, B)
        R(d, 56, 28, 58, H - 28, B)
        R(d, W - 28, 98, W - 26, H - 28, B)
        R(d, 56, H - 30, W - 26, H - 28, B)
        for i in range(11):
            R(d, 66 + i * 7, H - 22, 66 + i * 7 + (2 if i % 3 else 4), H - 15, B)

    return finish(draw(p, ink), a, shade=30, width=10)


def ticket():
    rng = np.random.default_rng(6)
    m = 10
    r = 34
    im = Image.new("L", (W * S, H * S), 0)
    d = ImageDraw.Draw(im)
    d.rectangle([m * S, m * S, (W - m) * S, (H - m) * S], fill=255)
    for x in (m, W - m):
        for y in (m, H - m):
            d.ellipse([(x - r) * S, (y - r) * S, (x + r) * S, (y + r) * S], fill=0)
    a = np.asarray(im).astype(float)
    p = paper((224, 205, 166), rng)

    def ink(d):
        for off, wd in ((12, 5), (22, 1.5)):
            x0, y0, x1, y1 = m + off, m + off, W - m - off, H - m - off
            rr = r + off * 0.35
            d.line([((x0 + rr) * S, y0 * S), ((x1 - rr) * S, y0 * S)], fill=INK, width=int(wd * S))
            d.line([((x0 + rr) * S, y1 * S), ((x1 - rr) * S, y1 * S)], fill=INK, width=int(wd * S))
            d.line([(x0 * S, (y0 + rr) * S), (x0 * S, (y1 - rr) * S)], fill=INK, width=int(wd * S))
            d.line([(x1 * S, (y0 + rr) * S), (x1 * S, (y1 - rr) * S)], fill=INK, width=int(wd * S))
            for cx, cy, s0 in ((x0, y0, 0), (x1, y0, 90), (x1, y1, 180), (x0, y1, 270)):
                d.arc(
                    [(cx - rr) * S, (cy - rr) * S, (cx + rr) * S, (cy + rr) * S],
                    s0,
                    s0 + 90,
                    fill=INK,
                    width=int(wd * S),
                )

    return finish(draw(p, ink), a, shade=30)


def clipping():
    rng = np.random.default_rng(8)
    pts = [
        (14, 22),
        (150, 10),
        (300, 16),
        (W - 12, 8),
        (W - 16, 190),
        (W - 8, 400),
        (W - 18, H - 20),
        (300, H - 10),
        (130, H - 18),
        (10, H - 12),
        (18, 430),
        (8, 230),
    ]
    a = poly(pts)
    p = paper((206, 200, 184), rng, fibre=1.5, stain=1.4)
    G = (36, 34, 32, 255)

    def ink(d):
        R(d, 30, 40, W - 34, 43, G)
        R(d, 30, 47, W - 34, 48.5, G)
        R(d, 30, 100, W - 34, 101.5, G)

    q = draw(p, ink)
    # show-through from the back of the sheet
    q += (np.sin(np.arange(H * S)[:, None] / (7.5 * S) * 2 * np.pi) > 0.3)[..., None] * (-3.5)
    return finish(q, a, shade=30)


def bill():
    rng = np.random.default_rng(9)
    m = 10
    pts = [(m, m), (W - m, m), (W - m, H - m), (W / 2, H - 54), (m, H - m)]
    a = poly(pts)
    p = paper((226, 222, 205), rng, fibre=0.8, stain=0.8)
    N = (34, 58, 66, 255)

    def ink(d):
        for i in range(0, int(W - 44), 6):
            h = 8 + 6 * np.sin(i / 11)
            for way in (-1, 1):
                ends = [((22 + i) * S, (31 + way * h * 0.6) * S)]
                ends.append(((22 + i + 6) * S, (31 - way * h * 0.6) * S))
                d.line(ends, fill=N, width=S)
        for x in (22, W - 24):
            R(d, x, 48, x + 2, H - 60, N)
        R(d, 22, 46, W - 22, 48, N)
        R(d, 22, 116, W - 22, 117.5, N)

    return finish(draw(p, ink), a, shade=30)


def index():
    rng = np.random.default_rng(10)
    w, h = 672, 440
    m = 8
    pts = [(m, 46), (26, m), (230, m), (248, 46), (w - m, 46), (w - m, h - m), (m, h - m)]
    a = poly(pts, (w, h))
    p = paper((233, 226, 206), rng, shape=(h * S, w * S), fibre=0.6, stain=0.6)

    def ink(d):
        R(d, m, 98, w - m, 100, (176, 44, 44, 220))
        for y in range(130, h - 14, 30):
            R(d, m, y, w - m, y + 1, (84, 116, 140, 110))

    return finish(draw(p, ink), a, (w, h), shade=22)


def pamphlet():
    """A stapled booklet lying closed: a red spine on the left, the edges of its pages at the right and the foot."""
    rng = np.random.default_rng(14)
    w, h = 672, 440
    m = 8
    shape = (h * S, w * S)
    a = poly([(m, m), (w - m, m), (w - m, h - m), (m, h - m)], (w, h))
    im = Image.fromarray(a.astype("uint8"))
    d = ImageDraw.Draw(im)
    # Each page is a little shorter than the one under it, so the lower right corner steps.
    for step in range(3):
        far = (3 - step) * 6
        d.rectangle(
            [(w - m - far) * S, m * S, (w - m - far + 6) * S, (m + 5 + 3 * far / 6) * S], fill=0
        )
        d.rectangle(
            [m * S, (h - m - far) * S, (m + 5 + 3 * far / 6) * S, (h - m - far + 6) * S], fill=0
        )
    a = np.asarray(im).astype(float)
    p = paper((229, 214, 184), rng, shape=shape, fibre=0.9, stain=0.9)
    page = (120, 100, 78, 255)

    def ink(d):
        R(d, m, m, 52, h - m, RED)
        R(d, 56, m, 58, h - m, INK)
        for step in range(1, 4):
            R(d, w - m - step * 6, m, w - m - step * 6 + 1.2, h - m - step * 6, page)
            R(d, m, h - m - step * 6, w - m - step * 6, h - m - step * 6 + 1.2, page)

    p = draw(p, ink)
    # Two staples through the spine, and the light on them.
    lay = Image.new("L", (w * S, h * S), 0)
    d = ImageDraw.Draw(lay)
    for y in (62, h - 62 - 34):
        d.rounded_rectangle([27 * S, y * S, 32 * S, (y + 34) * S], 2 * S, fill=255)
    staple = np.asarray(lay)[..., None] / 255
    p = p * (1 - staple) + np.array([206, 204, 198]) * staple
    return finish(p, a, (w, h), shade=24)


def plate(size=(1280, 720)) -> Image.Image:
    """The sheet of an anatomy plate: bone paper under a lamp, a printed frame, and foxing at its edges."""
    rng = np.random.default_rng(23)
    w, h = size
    p = paper((226, 212, 183), rng, shape=(h * S, w * S), fibre=1.1, stain=1.5)
    away = np.hypot(np.linspace(-1, 1, h * S)[:, None], np.linspace(-1, 1, w * S)[None, :])
    p *= (1.04 - 0.20 * np.clip(away - 0.35, 0, 1) ** 1.5)[..., None]
    spots = np.clip(noise(rng, 9, (h * S, w * S)) - 2.1, 0, 0.45)
    foxed = spots * np.clip(away - 0.5, 0, 0.6)
    p -= foxed[..., None] * np.array([60, 80, 95])

    def ink(d):
        R(d, 14, 14, w - 14, h - 14, INK, 3)
        R(d, 21, 21, w - 21, h - 21, INK, 1)
        # Marks at the middle of each side, as a surveyor's sheet has.
        R(d, w / 2 - 0.6, 21, w / 2 + 0.6, 33, INK)
        R(d, w / 2 - 0.6, h - 33, w / 2 + 0.6, h - 21, INK)
        R(d, 21, h / 2 - 0.6, 33, h / 2 + 0.6, INK)
        R(d, w - 33, h / 2 - 0.6, w - 21, h / 2 + 0.6, INK)

    sheet = Image.fromarray(np.clip(draw(p, ink), 0, 255).astype("uint8"))
    return sheet.resize(size, Image.LANCZOS)


def back(body, people, base, ink, kind):
    rng = np.random.default_rng(12)
    a = np.asarray(body.resize((W * S, H * S)))[..., 3].astype(float)
    p = paper(base, rng)
    yy, xx = np.mgrid[0 : H * S, 0 : W * S] / S
    cx, cy = W / 2, H / 2
    r = np.hypot(xx - cx, yy - cy)
    if kind == "state":
        pat = (np.sin(r / 4.2) > 0.1) & (r < 150) | (
            (np.abs(xx - cx) + np.abs(yy - cy)) % 22 < 3.5
        ) & (r > 158)
        eye = (np.abs(xx - cx) / 92) ** 1.6 + (np.abs(yy - cy) / 46) ** 1.4 < 1
        iris = (r < 30) & (r > 12)
        pat = (pat & ~eye) | (
            eye & (((np.abs(xx - cx) / 84) ** 1.6 + (np.abs(yy - cy) / 39) ** 1.4 > 1) | iris)
        )
    else:
        # The grain of the block the sheet was printed from. The organized people stand at its centre.
        grain = yy + 6 * np.sin(xx / 31 + yy / 57) + 3 * np.sin(xx / 11.0 - yy / 83)
        pat = grain % 9 < 3.2
        ic = people.resize((150 * S, 150 * S), Image.LANCZOS)
        g3 = np.zeros((H * S, W * S))
        x0, y0 = int((cx - 75) * S), int((cy - 86) * S)
        g3[y0 : y0 + 150 * S, x0 : x0 + 150 * S] = np.asarray(ic)[..., 3]
        d = np.maximum(np.abs(xx - cx), np.abs(yy - cy) * 0.86) + 0.45 * np.minimum(
            np.abs(xx - cx), np.abs(yy - cy)
        )
        pat = (pat & (d > 124)) | ((d < 118) & (d > 110)) | (g3 > 127)
    inside = (xx > 30) & (xx < W - 30) & (yy > 34) & (yy < H - 46)
    fr = inside & ~((xx > 37) & (xx < W - 37) & (yy > 41) & (yy < H - 53))
    pat = (pat & inside) | fr
    g = noise(rng, 0.8)
    p = np.where((pat & (g < 2.1))[..., None], np.array(ink, float), p)
    return finish(p, a, shade=40)


def table(side: int = 1024, planks: int = 7) -> Image.Image:
    """The organizers' table: dark boards under one lamp, gone into the dark at the edges."""
    rng = np.random.default_rng(41)
    high = side // planks + 1
    wood = np.zeros((side, side))
    row, column = np.mgrid[0:side, 0:side] / side
    for plank in range(planks):
        top = plank * high
        grain = rng.standard_normal((min(high, side - top), 40))
        across = Image.fromarray(grain.astype(np.float32)).resize(
            (side, grain.shape[0]), Image.BICUBIC
        )
        fine = rng.standard_normal((grain.shape[0], 9))
        fine = np.asarray(
            Image.fromarray(fine.astype(np.float32)).resize((side, grain.shape[0]), Image.BICUBIC)
        )
        board = 0.5 + 0.07 * np.asarray(across) + 0.09 * fine + rng.uniform(-0.1, 0.1)
        edge = np.minimum(np.arange(grain.shape[0]), np.arange(grain.shape[0])[::-1])
        board *= np.clip(edge / 3, 0.25, 1)[:, None]
        wood[top : top + grain.shape[0]] = board
    for _ in range(70):  # scratches and cup rings from years of meetings
        y, x, long = rng.integers(0, side), rng.integers(0, side - 90), rng.integers(12, 90)
        wood[y, x : x + long] += rng.uniform(0.04, 0.14)
    away = np.hypot(row - 0.47, column - 0.5)
    for ring in range(5):
        far = np.hypot(row - rng.uniform(0.15, 0.85), column - rng.uniform(0.15, 0.85))
        wood -= 0.12 * np.exp(-(((far - 0.028 - 0.002 * ring) / 0.0016) ** 2))
    lamp = np.clip(1.15 - 1.9 * away, 0, 1) ** 1.4
    shade = (np.clip(wood, 0, 1) * lamp)[..., None]
    dark, lit = np.array((20, 16, 14.0)), np.array((132, 92, 60.0))
    return Image.fromarray(np.rint(dark * (1 - shade) + lit * shade).astype(np.uint8))
