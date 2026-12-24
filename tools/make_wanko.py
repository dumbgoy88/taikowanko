#!/usr/bin/env python3
"""Draws Wanko, the Taikowanko mascot, as pixel art. Output: assets/wanko/*.png

Everything is plotted on a 100x92 canvas with hard edges: parts are masks that get a flat colour, a
one-pixel dark outline and a lower-right shade. Run: python3 tools/make_wanko.py [--sheet out.png]
"""
import sys
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw, ImageFilter

W, H = 100, 92
OX, OY = 10, 4  # parts are written on an 80x88 body and shifted, leaving room for raised sticks
LINE = (74, 40, 34)
CREAM, CREAM_S = (255, 239, 208), (240, 210, 168)
BROWN, BROWN_S = (196, 124, 72), (160, 92, 54)
RED, RED_S = (222, 68, 48), (178, 44, 38)
INDIGO, INDIGO_S = (52, 66, 122), (36, 46, 92)
WHITE, WHITE_S = (255, 252, 244), (222, 216, 214)
WOOD, WOOD_S = (236, 196, 128), (200, 150, 88)
GOLD = (232, 178, 64)
PINK = (255, 170, 160)
INK = (58, 34, 40)


class Canvas:
    def __init__(self):
        self.im = Image.new("RGBA", (W, H), (0, 0, 0, 0))

    def part(self, draw_fn, fill, shade=None, outline=LINE, cut=(2, 2)):
        m = Image.new("1", (W, H), 0)
        draw_fn(ImageDraw.Draw(m))
        m = m.convert("L")
        if outline:
            ring = m.filter(ImageFilter.MaxFilter(3))
            # Diagonal pixels of the dilation are dropped so the line stays one pixel wide.
            cross = m
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                cross = ImageChops.lighter(cross, ImageChops.offset(m, dx, dy))
            ring = ImageChops.darker(ring, cross)
            self.im.paste(outline + (255,), (0, 0), ring)
        self.im.paste(fill + (255,), (0, 0), m)
        if shade:
            inner = ImageChops.offset(m, -cut[0], -cut[1])
            sh = ImageChops.subtract(m, inner)
            self.im.paste(shade + (255,), (0, 0), sh)
        return m

    def dot(self, pts, c):
        for x, y in pts:
            x, y = x + OX, y + OY
            if 0 <= x < W and 0 <= y < H:
                self.im.putpixel((x, y), c + (255,))

    def rect(self, x0, y0, x1, y1, c):
        ImageDraw.Draw(self.im).rectangle((x0 + OX, y0 + OY, x1 + OX, y1 + OY), fill=c + (255,))

    def line(self, pts, c, w=1):
        pts = [(pts[i] + OX, pts[i + 1] + OY) for i in range(0, len(pts), 2)]
        ImageDraw.Draw(self.im).line(pts, fill=c + (255,), width=w)


def poly(*pts):
    return lambda d: d.polygon([(x + OX, y + OY) for x, y in pts], fill=1)


def ell(x0, y0, x1, y1):
    return lambda d: d.ellipse((x0 + OX, y0 + OY, x1 + OX, y1 + OY), fill=1)


def many(*fns):
    def f(d):
        for g in fns:
            g(d)
    return f


def stick(c, x0, y0, x1, y1):
    """A bachi: thick wooden stick with a gold band near the grip."""
    def f(d):
        d.line((x0 + OX, y0 + OY, x1 + OX, y1 + OY), fill=1, width=3)
    c.part(f, WOOD, WOOD_S, cut=(1, 1))
    mx, my = x0 + (x1 - x0) * 0.3, y0 + (y1 - y0) * 0.3
    c.dot([(round(mx), round(my)), (round(mx) + 1, round(my))], GOLD)


def face(c, mood, oy):
    """Eyes, brows and mouth. The eye line sits at y = 38 + oy."""
    y = 38 + oy
    lx, rx = 29, 47

    def eye(x, h=8, look=0, big=False):
        c.rect(x + 1, y - h // 2, x + 4, y + h // 2 - 1, INK)
        c.rect(x, y - h // 2 + 1, x + 5, y + h // 2 - 2, INK)
        if h >= 6:
            c.rect(x + 1 + look, y - h // 2 + 1, x + 2 + look, y - h // 2 + 3, WHITE)
            c.dot([(x + 4, y + h // 2 - 2)], (150, 96, 80))
            c.rect(x + 1, y + h // 2 - 2, x + 3, y + h // 2 - 2, (120, 70, 62))
        if big:
            c.dot([(x + 4, y - 2), (x + 4, y - 1)], WHITE)

    def arc_up(x):  # ^ happy closed eye
        c.dot([(x, y + 1), (x, y), (x + 1, y - 1), (x + 2, y - 2), (x + 3, y - 2), (x + 4, y - 1), (x + 5, y), (x + 5, y + 1)], INK)
        c.dot([(x + 1, y), (x + 2, y - 1), (x + 3, y - 1), (x + 4, y)], INK)

    def arc_down(x):  # sleepy
        c.dot([(x, y), (x + 1, y + 1), (x + 2, y + 2), (x + 3, y + 2), (x + 4, y + 1), (x + 5, y)], INK)

    def mouth(kind):
        m = y + 11
        if kind == "smile":  # a little lopsided: the mischievous corner goes up on one side
            c.dot([(36, m), (37, m + 1), (38, m + 1), (39, m), (40, m), (41, m), (42, m + 1), (43, m + 1), (44, m), (45, m - 1), (46, m - 2)], INK)
            c.dot([(44, m + 1), (44, m + 2)], WHITE)  # fang
        elif kind == "open":
            c.part(poly((36, m), (45, m), (44, m + 4), (41, m + 6), (38, m + 5)), (150, 40, 44), None, INK)
            c.rect(39, m + 3, 42, m + 4, (246, 130, 124))
            c.dot([(37, m), (44, m)], WHITE)
        elif kind == "flat":
            c.rect(37, m + 1, 43, m + 1, INK)
        elif kind == "wavy":
            c.dot([(36, m + 1), (37, m), (38, m), (39, m + 1), (40, m + 2), (41, m + 1), (42, m), (43, m), (44, m + 1)], INK)
        elif kind == "small":
            c.dot([(39, m + 1), (40, m + 2), (41, m + 1), (42, m + 1), (38, m + 1)], INK)
        elif kind == "tongue":
            c.dot([(36, m), (37, m + 1), (38, m + 1), (39, m + 1), (40, m + 1), (41, m + 1), (42, m + 1), (43, m), (44, m - 1)], INK)
            c.rect(40, m + 2, 42, m + 4, (246, 130, 124))
            c.dot([(41, m + 5)], (246, 130, 124))

    def brow(x, d):
        c.dot([(x + i, y - 8 + (d * i) // 5) for i in range(6)], BROWN_S)

    if mood == "neutral":
        eye(lx), eye(rx), mouth("smile"), brow(lx, 0), brow(rx, 0)
    elif mood == "excited":
        eye(lx, 10, 0, True), eye(rx, 10, 0, True), mouth("open"), brow(lx, 0), brow(rx, 0)
    elif mood == "proud":
        arc_up(lx), eye(rx, 8), mouth("smile"), brow(rx, -2)
    elif mood == "concentrating":
        eye(lx, 6), eye(rx, 6), mouth("tongue"), brow(lx, 3), brow(rx, -3)
    elif mood == "confused":
        eye(lx, 8, 1), eye(rx, 6, 1), mouth("wavy"), brow(lx, -3), brow(rx, 2)
        c.dot([(x + dx, yy + dy) for x, yy in ((74, 6), (75, 5), (76, 5), (77, 5), (78, 6), (78, 7), (77, 8), (76, 9), (76, 12)) for dx in (0, 1) for dy in (0, 1)], INDIGO)
    elif mood == "encouraging":
        eye(lx, 8), eye(rx, 8), mouth("open"), brow(lx, -2), brow(rx, 2)
    elif mood == "sleepy":
        arc_down(lx), arc_down(rx), mouth("small")
        for i, (x, yy, s) in enumerate(((74, 12, 3), (79, 4, 5))):
            c.line((x, yy, x + s, yy), INDIGO), c.line((x + s, yy, x, yy + s), INDIGO), c.line((x, yy + s, x + s, yy + s), INDIGO)
    elif mood == "celebrating":
        arc_up(lx), arc_up(rx), mouth("open")
    # Blush
    if mood not in ("concentrating", "confused"):
        c.rect(25, y + 6, 29, y + 7, PINK), c.rect(52, y + 6, 56, y + 7, PINK)


def head(c, mood, oy, ear):
    # Far hair/ears behind the head. `ear` lifts the floppy tips when he is lively.
    y = oy
    c.part(ell(20, 17 + y, 61, 57 + y), CREAM, CREAM_S)
    # Brown cap of fur with a cream blaze down the middle.
    cap = many(poly((21, 35 + y), (22, 26 + y), (28, 19 + y), (37, 17 + y), (39, 24 + y), (35, 31 + y), (28, 34 + y)),
               poly((60, 35 + y), (59, 26 + y), (53, 19 + y), (44, 17 + y), (43, 24 + y), (46, 31 + y), (53, 34 + y)))
    c.part(cap, BROWN, None, None)
    # Muzzle and nose
    c.part(ell(32, 42 + y, 49, 55 + y), WHITE, None, None)
    c.part(poly((38, 44 + y), (43, 44 + y), (42, 46 + y), (39, 46 + y)), INK, None, None)
    c.dot([(39, 44 + y)], (140, 100, 104))
    c.dot([(40, 47 + y), (41, 47 + y)], INK)
    face(c, mood, y)
    # Headband
    c.part(poly((20, 27 + y), (30, 21 + y), (41, 19 + y), (52, 21 + y), (61, 27 + y), (61, 32 + y), (52, 26 + y), (41, 24 + y), (30, 26 + y), (20, 32 + y)), WHITE, WHITE_S, cut=(0, 1))
    c.part(ell(37, 18 + y, 44, 25 + y), RED, RED_S, None)
    # Floppy ears hang over the band.
    e = ear
    c.part(poly((24, 18 + y), (18, 19 + y), (11, 26 + y - e), (8, 36 + y - 2 * e), (9, 45 + y - 3 * e), (13, 47 + y - 3 * e), (18, 41 + y - 2 * e), (22, 31 + y - e), (28, 21 + y)), BROWN, BROWN_S)
    c.part(poly((57, 18 + y), (63, 19 + y), (70, 26 + y - e), (73, 36 + y - 2 * e), (72, 45 + y - 3 * e), (68, 47 + y - 3 * e), (63, 41 + y - 2 * e), (59, 31 + y - e), (53, 21 + y)), BROWN, BROWN_S)
    # Tuft
    c.part(poly((35, 18 + y), (35, 13 + y), (39, 9 + y), (45, 8 + y), (50, 11 + y), (46, 11 + y), (45, 13 + y), (49, 15 + y), (46, 18 + y)), BROWN, BROWN_S, cut=(1, 1))


def knot(c, y):
    c.part(poly((58, 23 + y), (66, 16 + y), (68, 20 + y), (62, 26 + y)), WHITE, WHITE_S, cut=(1, 1))
    c.part(poly((59, 26 + y), (69, 25 + y), (68, 30 + y), (61, 29 + y)), WHITE, WHITE_S, cut=(1, 1))


def body(c, arms, tail, oy):
    y = oy
    # Tail behind everything
    t = {0: ((52, 72), (61, 70), (67, 63), (66, 57), (72, 58), (74, 66), (68, 75), (57, 79)),
         1: ((52, 72), (60, 67), (63, 59), (60, 53), (66, 52), (71, 60), (68, 72), (57, 79)),
         2: ((52, 74), (62, 74), (70, 70), (73, 65), (77, 69), (74, 77), (64, 81), (54, 80))}[tail]
    c.part(poly(*[(px, py + y) for px, py in t]), BROWN, BROWN_S)
    c.dot([(t[4][0] - 1, t[4][1] + 2 + y), (t[4][0], t[4][1] + 3 + y)], CREAM)
    # Legs and feet
    c.part(poly((29, 72), (39, 72), (39, 82), (28, 82)), INDIGO, INDIGO_S)
    c.part(poly((42, 72), (52, 72), (53, 82), (42, 82)), INDIGO, INDIGO_S)
    c.part(ell(25, 79, 39, 86), CREAM, CREAM_S, cut=(1, 1))
    c.part(ell(42, 79, 56, 86), CREAM, CREAM_S, cut=(1, 1))
    c.dot([(30, 85), (34, 85), (47, 85), (51, 85)], LINE)
    # Happi coat
    c.part(poly((31, 54 + y), (50, 54 + y), (56, 62 + y), (57, 76 + y), (24, 76 + y), (25, 62 + y)), RED, RED_S)
    c.rect(25, 73 + y, 56, 75 + y, INDIGO)
    c.dot([(x, 74 + y) for x in range(26, 56, 3)], WHITE)
    c.part(poly((36, 54 + y), (45, 54 + y), (42, 66 + y), (39, 66 + y)), CREAM, None, None)
    c.part(poly((33, 53 + y), (36, 53 + y), (42, 76 + y), (38, 76 + y)), INDIGO, None, None)
    c.part(poly((48, 53 + y), (45, 53 + y), (39, 66 + y), (41, 72 + y)), INDIGO, None, None)
    c.rect(25, 67 + y, 56, 69 + y, WHITE)  # sash
    c.rect(25, 69 + y, 56, 69 + y, WHITE_S)

    limbs(c, arms, oy, False)


def limbs(c, arms, oy, front):
    y = oy

    def arm(side, pose):
        s = 1 if side == "r" else -1
        X = lambda v: round(40.5 + s * v)
        if pose == "down":
            stick(c, X(17), 70 + y, X(27), 56 + y)
            c.part(poly((X(9), 56 + y), (X(14), 57 + y), (X(20), 66 + y), (X(15), 72 + y), (X(9), 67 + y)), RED, RED_S if s > 0 else None)
            c.part(ell(min(X(14), X(20)), 66 + y, max(X(14), X(20)), 72 + y), CREAM, CREAM_S, cut=(1, 1))
        elif pose == "up":
            stick(c, X(31), 50 + y, X(43), 24 + y)
            c.part(poly((X(9), 57 + y), (X(13), 65 + y), (X(29), 57 + y), (X(26), 49 + y)), RED, RED_S if s > 0 else None)
            c.part(ell(min(X(26), X(33)), 47 + y, max(X(26), X(33)), 54 + y), CREAM, CREAM_S, cut=(1, 1))
        elif pose == "hip":
            c.part(poly((X(9), 56 + y), (X(14), 57 + y), (X(23), 64 + y), (X(17), 72 + y), (X(12), 68 + y), (X(16), 64 + y)), RED, RED_S if s > 0 else None)
            c.part(ell(min(X(11), X(17)), 67 + y, max(X(11), X(17)), 73 + y), CREAM, CREAM_S, cut=(1, 1))
        elif pose == "hit":
            stick(c, X(15), 70 + y, X(3), 80 + y)
            c.part(poly((X(9), 57 + y), (X(14), 58 + y), (X(19), 66 + y), (X(15), 73 + y), (X(9), 68 + y)), RED, RED_S if s > 0 else None)
            c.part(ell(min(X(12), X(18)), 67 + y, max(X(12), X(18)), 73 + y), CREAM, CREAM_S, cut=(1, 1))

    for side, pose in zip("lr", arms):
        if (pose == "up") == front:
            arm(side, pose)


POSES = {
    "neutral": (("down", "down"), 0, 0, 0),
    "excited": (("up", "up"), 1, -2, 3),
    "proud": (("hip", "down"), 1, 0, 1),
    "concentrating": (("down", "up"), 0, 0, 0),
    "confused": (("down", "hip"), 2, 0, -1),
    "encouraging": (("hip", "up"), 1, 0, 2),
    "sleepy": (("down", "down"), 2, 2, -1),
    "celebrating": (("up", "up"), 1, -3, 4),
}


def draw(mood, arms=None, tail=None):
    a, t, oy, ear = POSES[mood]
    c = Canvas()
    body(c, arms or a, t if tail is None else tail, oy)
    knot(c, oy)
    head(c, mood, oy, ear)
    limbs(c, arms or a, oy, True)
    return c.im


def main():
    out = Path(__file__).resolve().parent.parent / "assets" / "wanko"
    out.mkdir(parents=True, exist_ok=True)
    frames = {}
    for m in POSES:
        frames[m] = draw(m)
        frames[m + "_wag"] = draw(m, tail=(POSES[m][1] + 1) % 2 if POSES[m][1] != 2 else 0)
    # Drumming frames for the beat-synced idle: right stroke, left stroke, ready.
    frames["drum_ready"] = draw("neutral", ("up", "up"), 0)
    frames["drum_r"] = draw("neutral", ("up", "hit"), 1)
    frames["drum_l"] = draw("neutral", ("hit", "up"), 0)
    for n, im in frames.items():
        im.save(out / f"{n}.png", optimize=True)
    if "--sheet" in sys.argv:
        k = 4
        names = list(frames)
        cols = 6
        rows = -(-len(names) // cols)
        sh = Image.new("RGBA", (cols * W * k, rows * H * k), (248, 239, 217, 255))
        for i, n in enumerate(names):
            f = frames[n].resize((W * k, H * k), Image.NEAREST)
            sh.paste(f, (i % cols * W * k, i // cols * H * k), f)
        sh.save(sys.argv[sys.argv.index("--sheet") + 1])


main()
