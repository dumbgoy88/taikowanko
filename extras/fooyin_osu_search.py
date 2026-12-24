"""Search an osu! mirror (osu.direct) for every 5-star fooyin track, all statuses.

Finds graveyard/WIP/pending sets the data.ppy.sh dump lacks. One request per unique
(artist, title), about 1/sec, cached on disk so it can be stopped and resumed.

Usage: python fooyin_osu_search.py out_dir [min_rating] [--dry-run]
Writes out_dir/search_matches.tsv:
  beatmapset_id, status, set artist, set title, creator, modes, track artist, track title, path
"""
import hashlib
import json
import re
import sys
import time
import unicodedata
import urllib.parse
import urllib.request
from pathlib import Path

from fooyin_osu_match import artist_match, artist_tokens, candidates, five_star_tracks, norm

API = "https://osu.direct/api/v2/search"
DELAY = 1.0
args = [a for a in sys.argv[1:] if not a.startswith("--")]
OUT = Path(args[0])
MIN_RATING = float(args[1]) if len(args) > 1 else 1.0
DRY = "--dry-run" in sys.argv
CACHE = OUT / "search_cache"
CACHE.mkdir(parents=True, exist_ok=True)


def query_text(artist, title):
    """Readable query: drop bracketed bits, feat., file extensions, label/catalog tails."""
    def clean(s):
        s = unicodedata.normalize("NFKC", s or "")
        s = re.sub(r"\s*[\(\[【（].*?[\)\]】）]", " ", s)
        s = re.sub(r"\s+(feat\.?|ft\.?|featuring)\s.*", "", s, flags=re.I)
        s = re.sub(r"\.(mp3|flac|ogg|m4a|opus|wav)$", "", s, flags=re.I)
        return re.sub(r"\s+", " ", s).strip()
    title = clean(title).split(" - ")[0]  # "Title - Label 123" tails
    return f"{clean(artist)} {title}".strip(), title


def search(q):
    f = CACHE / (hashlib.sha1(q.encode()).hexdigest() + ".json")
    if f.exists():
        return json.loads(f.read_text()), False
    url = f"{API}?{urllib.parse.urlencode({'q': q, 'amount': 100})}"
    for attempt in range(6):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "osu-fetch-script"})
            with urllib.request.urlopen(req, timeout=30) as r:
                data = json.load(r)
            if not isinstance(data, list):
                data = []
            f.write_text(json.dumps(data))
            return data, True
        except urllib.error.HTTPError as e:
            if e.code == 404:
                f.write_text("[]")
                return [], True
            wait = 30 * (attempt + 1) if e.code == 429 else 5 * (attempt + 1)
        except Exception:
            wait = 5 * (attempt + 1)
        print(f"  retry in {wait}s: {q}", file=sys.stderr)
        time.sleep(wait)
    print(f"  GAVE UP: {q}", file=sys.stderr)
    return [], True


# build unique queries
queries = {}  # query -> list of (artist, title, path)
for artists, album_artist, title, path in five_star_tracks(MIN_RATING):
    for a, t in candidates(artists, album_artist, title, path)[-1:]:  # prefer the "Artist - Title" split
        q, t_clean = query_text(a, t)
        if len(norm(t_clean)) < 2:
            continue
        queries.setdefault(q, []).append((a, album_artist, t_clean, path))
print(f"{len(queries)} unique queries", file=sys.stderr)
if DRY:
    for q in list(queries)[:30]:
        print(q)
    sys.exit()

hits, seen = [], set()
t0 = time.time()
for n, (q, tracks) in enumerate(queries.items(), 1):
    results, fetched = search(q)
    for a, album_artist, t, path in tracks:
        t_key, t_art = norm(t), artist_tokens(a) | artist_tokens(album_artist)
        for s in results:
            if s.get("deleted_at") or s["id"] in seen:
                continue
            if t_key not in {norm(s["title"]), norm(s.get("title_unicode"))}:
                continue
            if not artist_match(t_art, artist_tokens(s["artist"]) | artist_tokens(s.get("artist_unicode"))):
                continue
            seen.add(s["id"])
            modes = ",".join(sorted({b["mode"] for b in s.get("beatmaps", [])}))
            hits.append((s["id"], s["status"], s["artist"], s["title"], s["creator"], modes, a, t, path))
    if n % 100 == 0:
        eta = (time.time() - t0) / n * (len(queries) - n)
        print(f"{n}/{len(queries)} queries, {len(hits)} sets so far, ~{eta/60:.0f} min left",
              file=sys.stderr, flush=True)
    if fetched:
        time.sleep(DELAY)

with open(OUT / "search_matches.tsv", "w", encoding="utf8") as f:
    for h in sorted(hits, key=lambda h: (h[6].casefold(), h[7].casefold(), h[0])):
        f.write("\t".join(map(str, h)) + "\n")
print(f"{len(hits)} beatmapsets across {len({(h[6].casefold(), h[7].casefold()) for h in hits})} songs "
      f"-> {OUT / 'search_matches.tsv'}", file=sys.stderr)
