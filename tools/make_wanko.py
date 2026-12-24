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


def face(c, mood, oy, blink=False):
    """Eyes, brows and mouth. The eye line sits at y = 38 + oy."""
    y = 38 + oy
    lx, rx = 29, 47

    def eye(x, h=8, look=0, big=False):
        if blink:
            c.rect(x, y + 1, x + 5, y + 1, INK), c.dot([(x + 1, y + 2), (x + 4, y + 2)], INK)
            return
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
    elif mood == "content":  # nodding, patted, or glad of a towel
        arc_up(lx), arc_up(rx), mouth("smile")
    elif mood == "peek":  # showing something: eyes on you, small mouth
        eye(lx), eye(rx), mouth("small"), brow(lx, -1), brow(rx, 1)
    # Blush
    if mood not in ("concentrating", "confused"):
        c.rect(25, y + 6, 29, y + 7, PINK), c.rect(52, y + 6, 56, y + 7, PINK)


def head(c, mood, oy, ear, blink=False, ear_r=None):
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
    face(c, mood, y, blink)
    # Headband
    c.part(poly((20, 27 + y), (30, 21 + y), (41, 19 + y), (52, 21 + y), (61, 27 + y), (61, 32 + y), (52, 26 + y), (41, 24 + y), (30, 26 + y), (20, 32 + y)), WHITE, WHITE_S, cut=(0, 1))
    c.part(ell(37, 18 + y, 44, 25 + y), RED, RED_S, None)
    # Floppy ears hang over the band.
    e = ear
    c.part(poly((24, 18 + y), (18, 19 + y), (11, 26 + y - e), (8, 36 + y - 2 * e), (9, 45 + y - 3 * e), (13, 47 + y - 3 * e), (18, 41 + y - 2 * e), (22, 31 + y - e), (28, 21 + y)), BROWN, BROWN_S)
    e = ear if ear_r is None else ear_r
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
        elif pose == "front":  # both paws meet before the belly, holding whatever is drawn there
            c.part(poly((X(9), 57 + y), (X(14), 58 + y), (X(20), 67 + y), (X(16), 74 + y), (X(9), 69 + y)), RED, RED_S if s > 0 else None)
        elif pose == "wipe":  # paw at the brow
            c.part(poly((X(9), 57 + y), (X(14), 64 + y), (X(27), 54 + y), (X(29), 42 + y), (X(23), 41 + y), (X(20), 50 + y)), RED, RED_S if s > 0 else None)
        elif pose == "hit":
            stick(c, X(15), 70 + y, X(3), 80 + y)
            c.part(poly((X(9), 57 + y), (X(14), 58 + y), (X(19), 66 + y), (X(15), 73 + y), (X(9), 68 + y)), RED, RED_S if s > 0 else None)
            c.part(ell(min(X(12), X(18)), 67 + y, max(X(12), X(18)), 73 + y), CREAM, CREAM_S, cut=(1, 1))

    for side, pose in zip("lr", arms):
        if (pose in ("up", "wipe")) == front:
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
    "content": (("down", "down"), 1, 0, 1),
    "peek": (("front", "front"), 0, 0, 2),
}


def paws(c, spots):
    for x, y in spots:
        c.part(ell(x - 3, y - 3, x + 3, y + 3), CREAM, CREAM_S, cut=(1, 1))


def fan(c, spread):
    """A cream sensu held open before him. The app paints the notes of a real run on it, so the
    leaf stays blank here: a half disc round (40, 84), radius 31 (see FAN in src/ui/mascot.rs)."""
    import math
    cx, cy, r = 40, 84, 31
    a = math.pi * spread / 2
    n = max(2, round(12 * spread))
    at = lambda k, q: (round(cx + q * math.sin(-a + 2 * a * k / n)), round(cy - q * math.cos(-a + 2 * a * k / n)))
    leaf = [at(k, r) for k in range(n + 1)] + [at(k, 12) for k in range(n, -1, -1)]
    c.part(poly(*leaf), CREAM, CREAM_S, cut=(1, 1))
    for k in range(n + 1):  # folds, faint enough to read notes over, then the bare ribs
        c.line((*at(k, r - 2), *at(k, 13)), (246, 226, 190))
        c.line((*at(k, 11), cx, cy), WOOD_S)
    rim = [at(k, r - 1) for k in range(n + 1)]
    for p, q in zip(rim, rim[1:]):
        c.line((*p, *q), RED, 2)
    paws(c, [(36, 83), (45, 83)])


def towel(c, y, worn):
    if worn:  # round the neck, ends hanging over the coat
        c.part(poly((27, 53 + y), (33, 56 + y), (40, 58 + y), (47, 56 + y), (54, 53 + y), (55, 58 + y), (47, 62 + y), (40, 63 + y), (34, 62 + y), (26, 58 + y)), INDIGO, INDIGO_S, cut=(1, 1))
        for x in (28, 46):
            c.part(poly((x, 58 + y), (x + 7, 60 + y), (x + 7, 74 + y), (x, 74 + y)), INDIGO, INDIGO_S, cut=(1, 1))
            c.dot([(x + 2, 64 + y), (x + 5, 66 + y), (x + 2, 68 + y), (x + 5, 70 + y)], WHITE)
            c.rect(x, 72 + y, x + 7, 72 + y, WHITE)
    else:  # pressed to the forehead
        c.part(poly((46, 24 + y), (62, 24 + y), (66, 36 + y), (62, 46 + y), (56, 40 + y), (47, 36 + y)), INDIGO, INDIGO_S, cut=(1, 1))
        c.dot([(51, 29 + y), (56, 31 + y), (60, 35 + y), (52, 34 + y)], WHITE)
        paws(c, [(63, 37 + y)])


def card(c, y):
    """A folded pattern card, blank: the app fills in the notes (CARD in src/ui/mascot.rs)."""
    c.part(poly((15, 60 + y), (66, 60 + y), (66, 77 + y), (15, 77 + y)), WHITE, WHITE_S, cut=(1, 1))
    c.line((40, 61 + y, 40, 76 + y), WHITE_S)
    c.rect(16, 61 + y, 65, 61 + y, RED), c.rect(16, 75 + y, 65, 75 + y, RED)
    paws(c, [(15, 71 + y), (66, 71 + y)])


def draw(mood, arms=None, tail=None, blink=False, dip=0, ears=None, prop=None):
    a, t, oy, ear = POSES[mood]
    c = Canvas()
    body(c, arms or a, t if tail is None else tail, oy)
    if prop == "towel":
        towel(c, oy, True)
    knot(c, oy + dip)
    head(c, mood, oy + dip, *((ears[0], blink, ears[1]) if ears else (ear, blink)))
    limbs(c, arms or a, oy, True)
    if prop == "wipe":
        towel(c, oy, False)
    elif prop == "card":
        card(c, oy)
    elif prop:
        if prop != "towel":
            fan(c, prop)
    return c.im


def season(which):
    """Something small to wear, drawn on its own so that it fits every pose."""
    c = Canvas()
    if which == "scarf":
        c.part(poly((24, 52), (32, 56), (40, 57), (49, 56), (57, 52), (58, 57), (50, 61), (40, 62), (31, 61), (23, 57)), GOLD, (196, 140, 44), cut=(1, 1))
        c.part(poly((47, 59), (54, 58), (56, 71), (49, 72)), GOLD, (196, 140, 44), cut=(1, 1))
        for x in (29, 36, 44, 51):
            c.line((x, 56, x + 1, 60), WHITE)
        c.rect(49, 67, 54, 67, WHITE)
    elif which == "mikan":
        c.part(ell(34, 0, 46, 10), (244, 150, 48), (214, 116, 34), cut=(1, 1))
        c.dot([(37, 3), (38, 2)], (255, 206, 140))
        c.part(poly((40, 0), (45, -3), (47, 0), (42, 2)), (84, 148, 80), None)
    elif which in ("sakura", "asagao"):
        leaf, mid = ((250, 188, 200), (222, 104, 128)) if which == "sakura" else ((120, 116, 208), WHITE)
        for dx, dy in ((0, -4), (4, -1), (2, 4), (-3, 4), (-4, -1)):
            c.part(ell(60 + dx - 3, 22 + dy - 3, 60 + dx + 2, 22 + dy + 2), leaf, None, (150, 74, 96) if which == "sakura" else INDIGO_S)
        for dx, dy in ((0, -3), (3, -1), (1, 3), (-2, 3), (-3, -1), (0, 0)):
            c.rect(59 + dx - 1, 21 + dy - 1, 60 + dx, 22 + dy, leaf)
        c.rect(59, 21, 60, 22, mid)
    elif which == "momiji":
        c.part(poly((58, 28), (55, 23), (50, 22), (54, 19), (53, 14), (58, 16), (61, 11), (63, 17), (68, 15), (66, 20), (70, 24), (64, 24)), (226, 98, 44), (184, 64, 34), cut=(1, 1))
        c.line((59, 25, 61, 14), (184, 64, 34)), c.line((60, 21, 66, 17), (184, 64, 34)), c.line((60, 21, 54, 18), (184, 64, 34))
    return c.im


def paw_stamp():
    """Red seal for a passed exercise, a little worn like a real one."""
    im = Image.new("RGBA", (44, 44), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    ink = RED + (255,)
    d.ellipse((1, 1, 42, 42), outline=ink, width=3)
    d.ellipse((13, 21, 30, 35), fill=ink)
    for x, y in ((8, 16), (15, 9), (23, 9), (30, 16)):
        d.ellipse((x, y, x + 6, y + 8), fill=ink)
    for x, y in ((5, 9), (38, 30), (20, 27), (26, 31), (34, 6), (12, 38), (17, 12), (41, 20), (16, 24)):
        im.putpixel((x, y), (0, 0, 0, 0))
    return im.rotate(12, Image.NEAREST)


def main():
    out = Path(__file__).resolve().parent.parent / "assets" / "wanko"
    out.mkdir(parents=True, exist_ok=True)
    frames = {}
    for m in POSES:
        if m == "peek":
            continue  # only ever seen holding the card
        frames[m] = draw(m)
        frames[m + "_wag"] = draw(m, tail=(POSES[m][1] + 1) % 2 if POSES[m][1] != 2 else 0)
    # Drumming frames for the beat-synced idle: right stroke, left stroke, ready.
    frames["drum_ready"] = draw("neutral", ("up", "up"), 0)
    frames["drum_r"] = draw("neutral", ("up", "hit"), 1)
    frames["drum_l"] = draw("neutral", ("hit", "up"), 0)
    for m in ("neutral", "excited", "encouraging"):
        frames[m + "_blink"] = draw(m, blink=True)
    # Things that only happen for a reason. See docs/DEVELOPMENT.md.
    for i, spread in enumerate((0.16, 0.55, 1.0), 1):
        frames[f"fan_{i}"] = draw("celebrating" if i == 3 else "excited", ("front", "front"), prop=spread)
    frames["towel_1"] = draw("content", ("hip", "wipe"), prop="wipe", ears=(-2, -2))
    frames["towel_2"] = draw("content", ("hip", "hip"), 2, prop="towel", ears=(-1, -1))
    frames["card"] = draw("peek", prop="card")
    frames["nod_1"] = draw("content", ("hip", "down"), ears=(1, 5))
    frames["nod_2"] = draw("content", ("hip", "down"), dip=2, ears=(1, 5))
    for w in ("scarf", "mikan", "sakura", "asagao", "momiji"):
        frames[f"season_{w}"] = season(w)
    frames["stamp"] = paw_stamp()
    for n, im in frames.items():
        im.save(out / f"{n}.png", optimize=True)
    if "--sheet" in sys.argv:
        k = 4
        names = list(frames)
        cols = 6
        rows = -(-len(names) // cols)
        sh = Image.new("RGBA", (cols * W * k, rows * H * k), (248, 239, 217, 255))
        for i, n in enumerate(names):
            f = frames[n].resize((frames[n].width * k, frames[n].height * k), Image.NEAREST)
            if n.startswith("season_"):  # shown worn
                g = frames["neutral"].resize((W * k, H * k), Image.NEAREST)
                g.alpha_composite(f)
                f = g
            sh.paste(f, (i % cols * W * k, i // cols * H * k), f)
        sh.save(sys.argv[sys.argv.index("--sheet") + 1])


main()
