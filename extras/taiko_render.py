"""Render a perfect (autoplay) osu!taiko run of a beatmap to MP4.

Standard (Mode 0) maps are converted with osu!'s standard->taiko rules (sliders become
drumrolls or split hits, whistle/clap -> kat, finish -> big note), matching what lazer
plays when you pick the taiko ruleset. Native taiko maps (Mode 1) use the same rules.
Drum hitsounds are synthesized and mixed over the song.

Usage: python3 taiko_render.py map.osu out.mp4 [--fps 60] [--start S] [--end S]
Needs: pycairo, numpy, Pillow, ffmpeg.
"""
import argparse
import math
import subprocess
import sys
from pathlib import Path

import cairo
import numpy as np
from PIL import Image, ImageFilter

W, H = 1920, 1080
SR = 44100

# ---------------------------------------------------------------- parsing / conversion


def parse_osu(path):
    sec, d = None, {"General": {}, "Metadata": {}, "Difficulty": {}, "timing": [], "objects": [], "bg": None}
    for raw in Path(path).read_text(encoding="utf8").splitlines():
        line = raw.strip()
        if not line or line.startswith("//"):
            continue
        if line.startswith("[") and line.endswith("]"):
            sec = line[1:-1]
            continue
        if sec in ("General", "Metadata", "Difficulty") and ":" in line:
            k, v = line.split(":", 1)
            d[sec][k.strip()] = v.strip()
        elif sec == "Events" and line.startswith("0,0,"):
            d["bg"] = line.split(",")[2].strip('"')
        elif sec == "TimingPoints":
            p = line.split(",")
            t, bl = float(p[0]), float(p[1])
            unin = len(p) < 7 or p[6] == "1"
            d["timing"].append((t, bl, unin))
        elif sec == "HitObjects":
            d["objects"].append(line.split(","))
    return d


class Timing:
    def __init__(self, pts):
        self.unin = [(t, bl) for t, bl, u in pts if u]
        self.sv = [(t, min(10.0, max(0.1, -100.0 / bl)) if bl < 0 else 1.0) for t, bl, u in pts]
        self.sv.sort(key=lambda x: x[0])

    def beat(self, t):
        b = self.unin[0][1]
        for tt, bl in self.unin:
            if tt <= t + 1:
                b = bl
        return b

    def svm(self, t):
        s = 1.0
        for tt, v in self.sv:
            if tt <= t + 1:
                s = v
            else:
                break
        return s


def convert(d):
    """Return taiko objects: dicts with kind in hit/roll/swell."""
    sm = float(d["Difficulty"].get("SliderMultiplier", 1.4))
    tr = float(d["Difficulty"].get("SliderTickRate", 1))
    od = float(d["Difficulty"].get("OverallDifficulty", 5))
    tm = Timing(d["timing"])
    native = d["General"].get("Mode", "0") == "1"  # native taiko: sliders are always drumrolls
    out = []

    def flags(hs):
        hs = int(hs)
        return bool(hs & (2 | 8)), bool(hs & 4)

    for p in d["objects"]:
        x, y, t, typ, hs = int(p[0]), int(p[1]), float(p[2]), int(p[3]), int(p[4])
        if typ & 1:
            rim, strong = flags(hs)
            out.append(dict(kind="hit", t=t, rim=rim, strong=strong))
        elif typ & 2:
            spans, length = int(p[6]), float(p[7])
            edges = [int(e) for e in p[8].split("|")] if len(p) > 8 and p[8] else [hs] * (spans + 1)
            B, sv = tm.beat(t), tm.svm(t)
            dur = int(length * spans / (100 * sm) * (B / sv))
            tick = min(B / tr, dur / spans) if spans else 0
            if not native and tick > 0 and dur < 2 * B:  # short slider -> split into hits on node samples
                j, i = t, 0
                while j <= t + dur + tick / 8:
                    rim, strong = flags(edges[i])
                    out.append(dict(kind="hit", t=j, rim=rim, strong=strong))
                    i = (i + 1) % len(edges)
                    j += tick
            else:
                rate = 3 if tr == 3 else 4
                ticks = []
                step = B / rate
                k = t
                while k <= t + dur + 1:
                    ticks.append(k)
                    k += step
                out.append(dict(kind="roll", t=t, end=t + dur, strong=flags(hs)[1], ticks=ticks))
        elif typ & 8:
            end = float(p[5])
            mult = (5 - 2 * (5 - od) / 5 if od < 5 else 5 + 2.5 * (od - 5) / 5) * 1.65
            need = max(1, int((end - t) / 1000 * mult))
            hits = [t + (end - t) * (k + 0.5) / need for k in range(need)]
            out.append(dict(kind="swell", t=t, end=end, need=need, hits=hits))
    out.sort(key=lambda o: o["t"])
    # scroll speed per object: SV x BPM relative to the dominant BPM (lazer "overlapping" scroll)
    beats = [bl for _, bl in tm.unin]
    ref = max(set(beats), key=beats.count)
    for o in out:
        o["speed"] = tm.svm(o["t"]) * ref / tm.beat(o["t"])
    return out, ref


# ---------------------------------------------------------------- audio


def synth():
    def env(n, k):
        return np.exp(-np.arange(n) / SR * k)

    n = int(0.28 * SR)
    tt = np.arange(n) / SR
    f = 65 + 110 * np.exp(-tt * 28)
    don = np.sin(2 * np.pi * np.cumsum(f) / SR) * env(n, 13)
    rng = np.random.default_rng(1)
    click = np.convolve(rng.standard_normal(n), np.ones(12) / 12, "same") * env(n, 120) * 0.35
    don = don + click
    m = int(0.14 * SR)
    noise = rng.standard_normal(m)
    hp = noise - np.convolve(noise, np.ones(6) / 6, "same")
    kat = hp * env(m, 45) * 0.55 + np.sin(2 * np.pi * 1450 * np.arange(m) / SR) * env(m, 60) * 0.5
    return don / np.abs(don).max(), kat / np.abs(kat).max()


def build_audio(song, objs, out_wav, t0, t1):
    pcm = subprocess.run(["ffmpeg", "-v", "error", "-i", str(song), "-f", "f32le", "-ac", "2", "-ar", str(SR), "-"],
                         capture_output=True, check=True).stdout
    music = np.frombuffer(pcm, np.float32).reshape(-1, 2).copy() * 0.75
    n_total = int((t1 - t0) * SR)
    mix = np.zeros((n_total, 2), np.float32)
    s0 = int(t0 * SR)
    seg = music[s0:s0 + n_total]
    mix[:len(seg)] = seg
    don, kat = synth()

    def add(ms, smp, gain, pan=0.0):
        i = int((ms / 1000 - t0) * SR)
        if i < 0 or i >= n_total:
            return
        s = smp[: n_total - i] * gain
        mix[i:i + len(s), 0] += s * (1 - pan)
        mix[i:i + len(s), 1] += s * (1 + pan)

    for o in objs:
        if o["kind"] == "hit":
            g = 0.5 if o["strong"] else 0.36
            add(o["t"], kat if o["rim"] else don, g)
        elif o["kind"] == "roll":
            for k, tk in enumerate(o["ticks"]):
                add(tk, don, 0.2, 0.25 if k % 2 else -0.25)
        else:
            for k, tk in enumerate(o["hits"]):
                add(tk, don, 0.22, 0.25 if k % 2 else -0.25)
    mix = np.tanh(mix * 1.1) / np.tanh(1.1)
    # fade out the tail
    fade = min(n_total, int(1.5 * SR))
    mix[-fade:] *= np.linspace(1, 0, fade)[:, None]
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "2", "-i", "-", str(out_wav)],
                   input=mix.astype(np.float32).tobytes(), check=True)


# ---------------------------------------------------------------- drawing

DON = (0.92, 0.29, 0.23)
KAT = (0.24, 0.62, 0.86)
ROLL = (0.98, 0.76, 0.18)
SWELL = (0.96, 0.55, 0.16)
LANE_Y, LANE_H = 400, 240
TARGET_X = 520
DRUM_W = 330
PX_PER_MS = 0.9
R_SMALL, R_BIG = 58, 88
FONT = "Noto Sans"


def rgba(c, a=1.0):
    return (*c, a)


def text(cr, s, x, y, size, color=(1, 1, 1), align="left", weight=cairo.FONT_WEIGHT_BOLD, alpha=1.0):
    cr.select_font_face(FONT, cairo.FONT_SLANT_NORMAL, weight)
    cr.set_font_size(size)
    ext = cr.text_extents(s)
    if align == "center":
        x -= ext.x_advance / 2
    elif align == "right":
        x -= ext.x_advance
    cr.move_to(x, y)
    cr.set_source_rgba(*color, alpha)
    cr.show_text(s)


def note(cr, x, y, r, color, alpha=1.0):
    cr.arc(x, y, r + 7, 0, 2 * math.pi)
    cr.set_source_rgba(0, 0, 0, 0.35 * alpha)
    cr.fill()
    cr.arc(x, y, r, 0, 2 * math.pi)
    cr.set_source_rgba(1, 1, 1, alpha)
    cr.fill()
    g = cairo.RadialGradient(x - r * 0.3, y - r * 0.35, r * 0.1, x, y, r * 0.86)
    g.add_color_stop_rgba(0, *[min(1, c + 0.22) for c in color], alpha)
    g.add_color_stop_rgba(1, *color, alpha)
    cr.arc(x, y, r * 0.86, 0, 2 * math.pi)
    cr.set_source(g)
    cr.fill()


def load_bg(path):
    im = Image.open(path).convert("RGB")
    rows = np.asarray(im.convert("L"), np.float32).mean(axis=1)
    keep = np.nonzero(rows > 14)[0]  # crop baked-in letterbox bars (e.g. YouTube thumbnails)
    if len(keep) > im.height // 3:
        im = im.crop((0, int(keep[0]), im.width, int(keep[-1]) + 1))
    s = max(W / im.width, H / im.height)
    im = im.resize((int(im.width * s) + 1, int(im.height * s) + 1), Image.LANCZOS)
    l, t = (im.width - W) // 2, (im.height - H) // 2
    im = im.crop((l, t, l + W, t + H)).filter(ImageFilter.GaussianBlur(6))
    a = np.asarray(im, np.float32) * 0.32
    bgrx = np.zeros((H, W, 4), np.uint8)
    bgrx[..., 0], bgrx[..., 1], bgrx[..., 2] = a[..., 2], a[..., 1], a[..., 0]
    return cairo.ImageSurface.create_for_data(bytearray(bgrx.tobytes()), cairo.FORMAT_RGB24, W, H, W * 4)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("osu")
    ap.add_argument("out")
    ap.add_argument("--fps", type=int, default=60)
    ap.add_argument("--start", type=float)
    ap.add_argument("--end", type=float)
    a = ap.parse_args()

    osu = Path(a.osu)
    d = parse_osu(osu)
    objs, ref_beat = convert(d)
    md = d["Metadata"]
    song = osu.parent / d["General"]["AudioFilename"]
    dur_audio = float(subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0",
                                      str(song)], capture_output=True, text=True).stdout)
    last = max(o.get("end", o["t"]) for o in objs) / 1000
    t0 = a.start if a.start is not None else max(0.0, objs[0]["t"] / 1000 - 3.0)
    t1 = a.end if a.end is not None else max(dur_audio, last + 5.0)  # room for the results card

    # judgement events: (time_ms, kind) for every scoring hit, autoplay = always GREAT
    events = []
    for o in objs:
        if o["kind"] == "hit":
            events.append((o["t"], "rim" if o["rim"] else "don", o["strong"], True))
        elif o["kind"] == "roll":
            events += [(tk, "don", False, False) for tk in o["ticks"]]
        else:
            events += [(tk, "don", False, False) for tk in o["hits"]]
    events.sort()
    ev_t = np.array([e[0] for e in events])
    hit_times = np.array([o["t"] for o in objs if o["kind"] == "hit"])
    total_hits = len(hit_times)
    print(f"{len(objs)} taiko objects ({total_hits} hits, "
          f"{sum(o['kind'] == 'roll' for o in objs)} drumrolls, {sum(o['kind'] == 'swell' for o in objs)} swells); "
          f"rendering {t1 - t0:.1f}s", file=sys.stderr)

    wav = Path(a.out).with_suffix(".drums.wav")
    build_audio(song, objs, wav, t0, t1)

    bg = load_bg(osu.parent / d["bg"]) if d["bg"] and (osu.parent / d["bg"]).exists() else None
    surf = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H)
    cr = cairo.Context(surf)

    ff = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgr0", "-s", f"{W}x{H}",
                           "-r", str(a.fps), "-i", "-", "-i", str(wav), "-c:v", "libx264", "-preset", "veryfast",
                           "-crf", "18", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", "-shortest",
                           "-movflags", "+faststart", a.out], stdin=subprocess.PIPE)
    nframes = int((t1 - t0) * a.fps)
    title = md.get("Title", "")
    artist = md.get("Artist", "")
    version = md.get("Version", "")
    creator = md.get("Creator", "")
    first_t, last_t = objs[0]["t"], last * 1000

    for fi in range(nframes):
        now = (t0 + fi / a.fps) * 1000
        # --- background
        if bg:
            cr.set_source_surface(bg, 0, 0)
            cr.paint()
        else:
            cr.set_source_rgb(0.06, 0.06, 0.08)
            cr.paint()

        # --- lane
        cr.rectangle(0, LANE_Y - LANE_H / 2, W, LANE_H)
        cr.set_source_rgba(0.05, 0.05, 0.07, 0.82)
        cr.fill()
        for yy in (LANE_Y - LANE_H / 2, LANE_Y + LANE_H / 2 - 4):
            cr.rectangle(0, yy, W, 4)
            cr.set_source_rgba(1, 1, 1, 0.12)
            cr.fill()
        # bar lines
        B = ref_beat
        tp0 = d["timing"][0][0]
        k0 = math.floor((now - tp0) / (4 * B)) - 1
        for k in range(k0, k0 + 8):
            bt = tp0 + k * 4 * B
            x = TARGET_X + (bt - now) * PX_PER_MS
            if DRUM_W < x < W:
                cr.rectangle(x - 1, LANE_Y - LANE_H / 2 + 4, 2, LANE_H - 8)
                cr.set_source_rgba(1, 1, 1, 0.18)
                cr.fill()

        # --- hit target + flash
        recent = np.searchsorted(ev_t, now, "right") - 1
        flash = None
        if recent >= 0 and now - ev_t[recent] < 140:
            flash = events[recent]
        if flash:
            age = (now - flash[0]) / 140
            c = KAT if flash[1] == "rim" else DON
            g = cairo.RadialGradient(TARGET_X, LANE_Y, 0, TARGET_X, LANE_Y, 150)
            g.add_color_stop_rgba(0, *c, 0.55 * (1 - age))
            g.add_color_stop_rgba(1, *c, 0)
            cr.arc(TARGET_X, LANE_Y, 150, 0, 2 * math.pi)
            cr.set_source(g)
            cr.fill()
        cr.set_line_width(5)
        cr.arc(TARGET_X, LANE_Y, R_BIG + 4, 0, 2 * math.pi)
        cr.set_source_rgba(1, 1, 1, 0.22)
        cr.stroke()
        cr.arc(TARGET_X, LANE_Y, R_SMALL + 2, 0, 2 * math.pi)
        cr.set_source_rgba(1, 1, 1, 0.45)
        cr.stroke()

        # --- objects (draw far ones first)
        for o in reversed(objs):
            sp = PX_PER_MS * o["speed"]
            if o["kind"] == "hit":
                if o["t"] < now:
                    continue
                x = TARGET_X + (o["t"] - now) * sp
                if x - R_BIG > W:
                    continue
                note(cr, x, LANE_Y, R_BIG if o["strong"] else R_SMALL, KAT if o["rim"] else DON)
            elif o["kind"] == "roll":
                if o["end"] < now:
                    continue
                xs = max(TARGET_X, TARGET_X + (o["t"] - now) * sp)
                xe = TARGET_X + (o["end"] - now) * sp
                if xs - R_BIG > W:
                    continue
                r = R_BIG if o["strong"] else R_SMALL
                cr.set_source_rgba(0, 0, 0, 0.35)
                cr.rectangle(xs, LANE_Y - r - 7, xe - xs, 2 * r + 14)
                cr.fill()
                cr.arc(xe, LANE_Y, r + 7, -math.pi / 2, math.pi / 2)
                cr.fill()
                cr.set_source_rgb(1, 1, 1)
                cr.rectangle(xs, LANE_Y - r, xe - xs, 2 * r)
                cr.fill()
                cr.arc(xe, LANE_Y, r, -math.pi / 2, math.pi / 2)
                cr.fill()
                cr.set_source_rgb(*ROLL)
                cr.rectangle(xs, LANE_Y - r * 0.86, xe - xs, 2 * r * 0.86)
                cr.fill()
                cr.arc(xe, LANE_Y, r * 0.86, -math.pi / 2, math.pi / 2)
                cr.fill()
                for tk in o["ticks"]:
                    if tk >= now:
                        tx = TARGET_X + (tk - now) * sp
                        cr.arc(tx, LANE_Y, 9, 0, 2 * math.pi)
                        cr.set_source_rgba(1, 1, 1, 0.9)
                        cr.fill()
                note(cr, xs, LANE_Y, r, ROLL)
            else:  # swell
                if o["end"] < now:
                    continue
                x = max(TARGET_X, TARGET_X + (o["t"] - now) * sp)
                if x - R_BIG > W:
                    continue
                note(cr, x, LANE_Y, R_BIG, SWELL)
                if now >= o["t"]:
                    left = o["need"] - int(np.searchsorted(o["hits"], now, "right"))
                    text(cr, str(max(0, left)), x, LANE_Y + 20, 56, align="center")
                cr.set_line_width(5)
                cr.set_source_rgba(1, 1, 1, 0.85)
                for k in range(3):
                    cr.arc(x, LANE_Y, 22 + k * 18, k, k + 4.2)
                    cr.stroke()

        # --- judgement text
        for e in events[max(0, recent - 2): recent + 1]:
            age = now - e[0]
            if e[3] and 0 <= age < 350:
                p = age / 350
                text(cr, "GREAT", TARGET_X, LANE_Y - LANE_H / 2 - 18 - 30 * p, 44,
                     color=(0.55, 0.85, 1.0), align="center", alpha=1 - p ** 2)

        # --- drum panel
        cr.rectangle(0, LANE_Y - LANE_H / 2, DRUM_W, LANE_H)
        cr.set_source_rgba(0.1, 0.1, 0.13, 0.96)
        cr.fill()
        cx, cy, R = DRUM_W / 2, LANE_Y, 92
        side = (recent % 2) if recent >= 0 else 0
        for half in (0, 1):
            a0, a1 = (math.pi / 2, 3 * math.pi / 2) if half == 0 else (-math.pi / 2, math.pi / 2)
            lit = flash is not None and (side == half or flash[2])
            age = (now - flash[0]) / 140 if flash else 1
            # rim
            cr.move_to(cx, cy)
            cr.arc(cx, cy, R, a0, a1)
            cr.close_path()
            rim_lit = lit and flash[1] == "rim"
            cr.set_source_rgba(*(KAT if rim_lit else (0.75, 0.75, 0.78)), 1 if not rim_lit else 1 - 0.4 * age)
            cr.fill()
            cr.move_to(cx, cy)
            cr.arc(cx, cy, R * 0.72, a0, a1)
            cr.close_path()
            don_lit = lit and flash[1] == "don"
            cr.set_source_rgba(*(DON if don_lit else (0.93, 0.9, 0.84)), 1 if not don_lit else 1 - 0.4 * age)
            cr.fill()
        cr.set_source_rgba(0.1, 0.1, 0.13, 1)
        cr.rectangle(cx - 2, cy - R, 4, 2 * R)
        cr.fill()

        # --- combo
        combo = int(np.searchsorted(hit_times, now, "right"))
        if combo:
            text(cr, str(combo), cx, LANE_Y + LANE_H / 2 + 74, 62, align="center")
            text(cr, "COMBO", cx, LANE_Y + LANE_H / 2 + 106, 24, color=(0.8, 0.8, 0.85), align="center")

        # --- HUD
        score = int(1_000_000 * combo / max(1, total_hits))
        text(cr, f"{score:08d}", W - 50, 92, 72, align="right")
        text(cr, "100.00%", W - 50, 146, 42, align="right", color=(0.85, 0.95, 1.0))
        text(cr, title, 50, 76, 44)
        text(cr, f"{artist}  ·  {version} (taiko)  ·  {creator}", 50, 118, 28, color=(0.85, 0.85, 0.9),
             weight=cairo.FONT_WEIGHT_NORMAL)
        cr.set_source_rgba(1, 1, 1, 0.92)
        cr.rectangle(50, 140, 108, 40)
        cr.fill()
        text(cr, "AUTO", 104, 171, 28, color=(0.08, 0.08, 0.1), align="center")

        # progress
        prog = min(1, max(0, (now - first_t) / max(1, last_t - first_t)))
        cr.rectangle(0, H - 10, W, 10)
        cr.set_source_rgba(1, 1, 1, 0.12)
        cr.fill()
        cr.rectangle(0, H - 10, W * prog, 10)
        cr.set_source_rgba(*DON, 0.9)
        cr.fill()

        # --- results card
        if now > last_t + 800:
            p = min(1, (now - last_t - 800) / 500)
            cr.rectangle(0, 0, W, H)
            cr.set_source_rgba(0, 0, 0, 0.6 * p)
            cr.fill()
            text(cr, "SS", W / 2, H / 2 + 40, 260, color=(1.0, 0.85, 0.35), align="center", alpha=p)
            text(cr, f"100.00%  ·  {total_hits}x FULL COMBO  ·  {total_hits} GREAT  ·  0 MISS", W / 2, H / 2 + 130, 40,
                 align="center", alpha=p)

        # fade in/out
        fade = min(1, fi / (0.6 * a.fps), (nframes - fi) / (1.2 * a.fps))
        if fade < 1:
            cr.rectangle(0, 0, W, H)
            cr.set_source_rgba(0, 0, 0, 1 - fade)
            cr.fill()

        surf.flush()
        ff.stdin.write(surf.get_data())
        if fi % (a.fps * 15) == 0:
            print(f"  {fi / a.fps:5.0f}s / {nframes / a.fps:.0f}s", file=sys.stderr, flush=True)

    ff.stdin.close()
    ff.wait()
    wav.unlink(missing_ok=True)
    print(f"done -> {a.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
