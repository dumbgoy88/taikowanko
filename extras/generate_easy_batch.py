"""Generate Easy charts for many songs, loading Mapperatorinator only once.

Same settings as generate_easy.sh, then clean_easy.py, then a star/coverage check.
Songs that come out too hard or too empty are retried with other seeds; best try is kept.

Usage: .venv/bin/python generate_easy_batch.py output/playlist_easy [--only 001,002]
Reads  <dir>/songs.txt (id|artist|title|title_unicode|artist_unicode) and <dir>/src/<id>/{audio.mp3,bg.jpg}
Writes <dir>/osz/<id> Artist - Title.osz and <dir>/report.tsv. Finished songs are skipped on rerun.
"""
import os
import re
import subprocess
import sys
import time
import traceback
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
BASE = Path(sys.argv[1]).resolve()
ONLY = set(sys.argv[3].split(",")) if len(sys.argv) > 3 else None
SEEDS = [(1, 1.4), (2, 1.2), (3, 1.5)]
MAX_STARS = 2.5

os.chdir(ROOT / "Mapperatorinator")
sys.path.insert(0, os.getcwd())
import rosu_pp_py as rosu
from hydra import compose, initialize_config_dir
from omegaconf import OmegaConf
import inference as inf


def make_args(audio, out, artist, title, seed, sr, extra=()):
    q = lambda s: "'" + str(s).replace("\\", "\\\\").replace("'", "\\'") + "'"
    cfg = compose("v32", overrides=[
        f"audio_path={q(audio)}", f"output_path={q(out)}", "gamemode=0", f"difficulty={sr}", "year=2023",
        "descriptors=['style/clean']", "cfg_scale=2.0", "hp_drain_rate=3", "circle_size=3",
        "overall_difficulty=3", "approach_rate=4", "slider_multiplier=1.0", f"title={q(title)}",
        f"artist={q(artist)}", "creator=Mapperatorinator", "version='Easy (AI)'", f"seed={seed}", *extra])
    args = OmegaConf.to_object(cfg)
    inf.compile_args(args, verbose=False)
    inf.setup_inference_environment(args.seed)
    return args


def load(args):
    def one(auto):
        return inf.load_model_with_server(
            args.model_path, args.train, args.device, max_batch_size=args.max_batch_size, use_server=False,
            precision=args.precision, attn_implementation=args.attn_implementation, lora_path=args.lora_path if auto else None,
            gamemode=args.gamemode, auto_select_gamemode_model=auto, fast_decoder_loop=args.fast_decoder_loop)
    model, tok = one(args.auto_select_gamemode_model)
    tm, tt = one(False) if inf.should_load_separate_timing_model(args) else (None, None)
    return dict(model=model, tokenizer=tok, timing_model=tm, timing_tokenizer=tt)


def stats(osu, dur):
    stars = rosu.Difficulty().calculate(rosu.Beatmap(path=str(osu))).stars
    conv = rosu.Beatmap(path=str(osu))
    conv.convert(rosu.GameMode.Taiko)
    taiko = rosu.Difficulty().calculate(conv).stars
    t = [int(l.split(",")[2]) / 1000 for l in osu.read_text("utf8").split("[HitObjects]")[1].split("\n") if l.count(",") >= 4]
    span = (t[-1] - t[0]) / dur if t else 0
    gap = max((b - a for a, b in zip(t, t[1:])), default=dur)
    return stars, taiko, len(t), span, gap


def set_meta(osu, artist, title, artist_u, title_u):
    s = osu.read_text("utf8")
    for k, v in {"Title": title, "TitleUnicode": title_u or title, "Artist": artist, "ArtistUnicode": artist_u or artist,
                 "Version": "Easy (AI)", "Creator": "Mapperatorinator", "BeatmapID": "0", "BeatmapSetID": "-1",
                 "Tags": "ai-generated mapperatorinator ai mapperatorinator-v32"}.items():
        s = re.sub(rf"(?m)^{k}:.*$", lambda _: f"{k}:{v}", s)
    osu.write_text(s, "utf8")


def main():
    (BASE / "osz").mkdir(exist_ok=True)
    models = None
    with initialize_config_dir(str(ROOT / "Mapperatorinator/configs/inference"), version_base="1.1"):
        for line in (BASE / "songs.txt").read_text("utf8").splitlines():
            sid, artist, title, title_u, artist_u = (line.split("|") + [""] * 3)[:5]
            src, name = BASE / "src" / sid, re.sub(r'[\\/:*?"<>|]', "_", f"{artist} - {title}")
            if (ONLY and sid not in ONLY) or not (src / "audio.mp3").exists() or list((BASE / "osz").glob(f"{sid} *.osz")):
                continue
            t0, tries = time.time(), []
            dur = float(subprocess.check_output(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", src / "audio.mp3"]))
            for seed, sr in SEEDS:
                try:
                    work = src / f"seed{seed}"
                    args = make_args(src / "audio.mp3", work, artist, title, seed, sr)
                    models = models or load(args)
                    gen, bm = inf.get_config(args)
                    _, raw = inf.generate(args, generation_config=gen, beatmap_config=bm, verbose=False, **models)
                    clean = work / "clean.osu"
                    subprocess.run([sys.executable, ROOT / "clean_easy.py", raw, clean, "Easy (AI)"], check=True, stdout=subprocess.DEVNULL)
                    stars, taiko, n, span, gap = stats(clean, dur)
                    ok = 0.8 <= stars <= MAX_STARS and taiko <= MAX_STARS and span > 0.7 and n / dur > 0.35 and gap < 25
                    tries.append((not ok, abs(stars - 1.7) + (gap > 25) + (span < 0.7) * 2, seed, clean, stars, taiko, n, span, gap))
                    if ok:
                        break
                except Exception:
                    traceback.print_exc()
            if not tries:
                print(sid, "FAILED", name, flush=True)
                continue
            bad, _, seed, clean, stars, taiko, n, span, gap = min(tries, key=lambda x: x[:3])
            osu = src / "final.osu"
            osu.write_text(clean.read_text("utf8"), "utf8")
            set_meta(osu, artist, title, artist_u, title_u)
            s = osu.read_text("utf8")
            s = re.sub(r"(?m)^AudioFilename:.*$", "AudioFilename: audio.mp3", s)
            if (src / "bg.jpg").exists() and '"bg.jpg"' not in s:
                s = re.sub(r'(?m)^0,0,".*$\n?', "", s).replace("[Events]\n", '[Events]\n0,0,"bg.jpg",0,0\n', 1)
            osu.write_text(s, "utf8")
            tmp = BASE / f"{sid}.tmp"
            with zipfile.ZipFile(tmp, "w", zipfile.ZIP_DEFLATED) as z:
                z.write(osu, f"{name[:100]} (Mapperatorinator) [Easy (AI)].osu")
                z.write(src / "audio.mp3", "audio.mp3")
                if (src / "bg.jpg").exists():
                    z.write(src / "bg.jpg", "bg.jpg")
            tmp.rename(BASE / "osz" / f"{sid} {name[:100]}.osz")
            row = [sid, "CHECK" if bad else "ok", f"{stars:.2f}", f"{taiko:.2f}", n, f"{span:.2f}", f"{gap:.0f}", seed, len(tries), f"{dur:.0f}", f"{time.time() - t0:.0f}s", name]
            with open(BASE / "report.tsv", "a", encoding="utf8") as f:
                f.write("\t".join(map(str, row)) + "\n")
            print(*row, flush=True)


if __name__ == "__main__":
    main()
