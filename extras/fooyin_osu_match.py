"""Match fooyin's 5-star tracks against ranked/loved osu! beatmapsets.

Uses the osu_beatmapsets.sql table from a data.ppy.sh dump (ranked/approved/loved
sets only; graveyard/pending are not in it).

Usage: python fooyin_osu_match.py osu_beatmapsets.sql out.tsv [min_rating]
Output columns: beatmapset_id, status, set artist, set title, track artist, track title, path
"""
import re
import sqlite3
import sys
import unicodedata
from pathlib import Path

DB = Path.home() / ".local/share/fooyin/fooyin.db"
STATUS = {1: "ranked", 2: "approved", 3: "qualified", 4: "loved"}


def parse_values(sql):
    """Yield row tuples from mysqldump INSERT ... VALUES (...),(...); lines."""
    for line in sql.split("\n"):
        if not line.startswith("INSERT INTO"):
            continue
        i = line.index("VALUES ") + 7
        n = len(line)
        while i < n:
            if line[i] != "(":
                i += 1
                continue
            i += 1
            row, cur, in_str = [], [], False
            while True:
                c = line[i]
                if in_str:
                    if c == "\\":
                        cur.append({"n": "\n", "t": "\t", "0": "\0"}.get(line[i + 1], line[i + 1]))
                        i += 2
                        continue
                    if c == "'":
                        in_str = False
                    else:
                        cur.append(c)
                    i += 1
                    continue
                if c == "'":
                    in_str = True
                elif c in ",)":
                    v = "".join(cur)
                    row.append(None if v == "NULL" else v)
                    cur = []
                    if c == ")":
                        i += 1
                        break
                else:
                    cur.append(c)
                i += 1
            yield row


def norm(s):
    if not s:
        return ""
    s = unicodedata.normalize("NFKC", s).casefold()
    s = re.sub(r"\s*[\(\[【（].*?[\)\]】）]", "", s)          # drop (TV size), [remix], etc.
    s = re.sub(r"\s+(feat\.?|ft\.?|featuring)\s.*", "", s)
    s = re.sub(r"\.(mp3|flac|ogg|m4a|opus|wav)$", "", s)
    s = re.sub(r"[^\w]+", "", s)                         # keep letters/digits/kana/kanji
    return s


def artist_tokens(s):
    s = unicodedata.normalize("NFKC", s or "").casefold()
    parts = re.split(r"\s*(?:,|&|/|;| x | and | feat\.?| ft\.?| vs\.?|\u3001|\u00d7)\s*", s)
    return {norm(p) for p in parts if norm(p)}


def five_star_tracks(min_rating=1.0):
    """(artist, album_artist, title, path) for fooyin tracks rated >= min_rating."""
    con = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)
    return con.execute(
        """select t.Artists, t.AlbumArtist, t.Title, t.FilePath from Tracks t
           join TrackStats s using(StatisticsKey) where s.Rating >= ?""",
        (min_rating,),
    ).fetchall()


def candidates(artists, album_artist, title, path):
    """(artist, title) readings of a track, incl. "Artist - Title" style names."""
    title = re.sub(r"^\s*\d{1,3}(?:\s*[.\-_]\s*|\s+)", "", title or Path(path).stem)  # "09. ", "07 - "
    cands = [(artists or album_artist or "", title)]
    parts = re.split(r"\s+-\s*|\s*-\s+", title, maxsplit=1)  # "Artist - Title", "Artist- Title"
    if len(parts) == 2 and parts[0] and parts[1]:
        cands.append(tuple(parts))
    return [(a, t) for a, t in cands if not re.fullmatch(r"[\d\s._-]*", t)]


def artist_match(track_tokens, set_tokens):
    """Token equality or containment (>=4 chars) to avoid generic-title noise."""
    return any(x == y or (min(len(x), len(y)) >= 4 and (x in y or y in x))
               for x in track_tokens for y in set_tokens)


def main():
    DUMP, OUT = sys.argv[1], sys.argv[2]
    MIN_RATING = float(sys.argv[3]) if len(sys.argv) > 3 else 1.0
    # --- osu! sets: index by normalized title (and unicode title) ---
    sets = {}
    for r in parse_values(Path(DUMP).read_text(encoding="utf8", errors="replace")):
        sid, artist, artist_u, title, title_u, approved = r[0], r[3], r[4], r[5], r[6], int(r[15])
        if r[42] is not None or approved not in STATUS:  # deleted_at, status filter
            continue
        entry = (int(sid), STATUS[approved], artist, title, artist_tokens(artist) | artist_tokens(artist_u))
        for t in {norm(title), norm(title_u)} - {""}:
            sets.setdefault(t, []).append(entry)
    print(f"{sum(map(len, sets.values()))} title keys from dump", file=sys.stderr)

    # --- fooyin tracks ---
    rows = five_star_tracks(MIN_RATING)
    print(f"{len(rows)} tracks rated >= {MIN_RATING}", file=sys.stderr)

    hits, seen = [], set()
    for artists, album_artist, title, path in rows:
        for a, t in candidates(artists, album_artist, title, path):
            tracks_art = artist_tokens(a) | artist_tokens(album_artist)
            for sid, status, s_art, s_title, s_tokens in sets.get(norm(t), []):
                if not artist_match(tracks_art, s_tokens):
                    continue
                if sid in seen:
                    continue
                seen.add(sid)
                hits.append((sid, status, s_art, s_title, a, t, path))

    with open(OUT, "w", encoding="utf8") as f:
        for h in sorted(hits, key=lambda h: (h[4].casefold(), h[5].casefold(), h[0])):
            f.write("\t".join(map(str, h)) + "\n")
    print(f"{len(hits)} beatmapsets matched across "
          f"{len({(h[4].casefold(), h[5].casefold()) for h in hits})} songs -> {OUT}", file=sys.stderr)



if __name__ == "__main__":
    main()
