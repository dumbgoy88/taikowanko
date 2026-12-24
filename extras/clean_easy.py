"""Remove too-dense notes from a generated Easy map.

Drops any object tapped less than MIN_GAP beats after the previous tap, or that
starts during a slider (hidden stacked doubles, 1/4 and 1/2 gaps). When a circle collides with a
following slider, the circle is dropped so the slider (the "main" note) stays.

Usage: python clean_easy.py in.osu out.osu ["New Version Name"] [min_gap_beats]
"""
import sys

src, dst = sys.argv[1], sys.argv[2]
new_version = sys.argv[3] if len(sys.argv) > 3 else None
MIN_GAP = float(sys.argv[4]) if len(sys.argv) > 4 else 0.75

lines = open(src, encoding="utf8").read().splitlines()
sec = None
slider_mult = 1.0
timing = []  # (time, beat_len or None, sv)
obj_idx = []
for i, l in enumerate(lines):
    if l.startswith("[") and l.endswith("]"):
        sec = l
        continue
    if not l.strip():
        continue
    if sec == "[Difficulty]" and l.startswith("SliderMultiplier:"):
        slider_mult = float(l.split(":")[1])
    elif sec == "[TimingPoints]":
        p = l.split(",")
        t, bl = float(p[0]), float(p[1])
        uninherited = len(p) < 7 or p[6] == "1"
        timing.append((t, bl if uninherited else None, 1.0 if uninherited else -100 / bl))
    elif sec == "[HitObjects]":
        obj_idx.append(i)


def state_at(t):
    beat, sv = timing[0][1], 1.0
    for tt, bl, s in timing:
        if tt > t:
            break
        if bl is not None:
            beat, sv = bl, 1.0
        else:
            sv = s
    return beat, sv


def parse(i):
    p = lines[i].split(",")
    t, typ = int(p[2]), int(p[3])
    beat, sv = state_at(t)
    end = t
    if typ & 2:
        end = t + float(p[7]) / (slider_mult * 100 * sv) * beat * int(p[6])
    elif typ & 8:
        end = int(p[5])
    return dict(i=i, t=t, end=end, typ=typ, beat=beat, p=p)


objs = [parse(i) for i in obj_idx]
keep = []
removed = []
for o in objs:
    if keep:
        prev = keep[-1]
        # Gap between taps (slider ends aren't tapped), or a note during a slider body.
        gap = (o["t"] - prev["t"]) / o["beat"]
        if gap < MIN_GAP or o["t"] < prev["end"] - 5:
            # Prefer keeping a slider over a circle; otherwise drop the later note.
            if prev["typ"] & 1 and o["typ"] & 2 and len(keep) >= 1:
                drop = keep.pop()
                # re-check the slider against the note before the dropped circle
                if keep and ((o["t"] - keep[-1]["t"]) / o["beat"] < MIN_GAP or o["t"] < keep[-1]["end"] - 5):
                    removed.append((o, "too close even after dropping circle"))
                    keep.append(drop)
                    continue
                if drop["typ"] & 4:  # carry new-combo flag
                    o["typ"] |= 4
                removed.append((drop, f"circle before slider, gap {gap:.2f} beats"))
            else:
                if o["typ"] & 4 and keep:
                    pass
                removed.append((o, f"gap {gap:.2f} beats after previous note"))
                continue
    keep.append(o)

for o, why in removed:
    m, s = divmod(o["t"] / 1000, 60)
    print(f"removed {int(m)}:{s:05.2f}  ({why})")
print(f"{len(objs)} -> {len(keep)} objects")

kept_lines = []
for o in keep:
    o["p"][3] = str(o["typ"])
    kept_lines.append(",".join(o["p"]))

first, last = obj_idx[0], obj_idx[-1]
out = lines[:first] + kept_lines + lines[last + 1:]
if new_version:
    out = [f"Version:{new_version}" if l.startswith("Version:") else l for l in out]
    out = [("BeatmapID:0" if l.startswith("BeatmapID:") else l) for l in out]
open(dst, "w", encoding="utf8").write("\n".join(out) + "\n")
