# Extras

Separate osu! helper scripts from before Taikowanko. The app does not use them.

| Script | What it does |
|---|---|
| `taiko_render.py` | Renders an autoplay osu!taiko run of any map to video |
| `generate_easy.sh`, `generate_easy_batch.py` | Easy osu!standard maps with [Mapperatorinator](https://github.com/OliBomby/Mapperatorinator), one song or many |
| `clean_easy.py` | Removes notes that are too dense from a generated easy map |
| `stats.sh` | Prints stars and object counts of generated maps |
| `fooyin_osu_match.py`, `fooyin_osu_search.py` | Find osu! maps for the songs you rated in the fooyin music player |

`playlist_maps/` is a list of human-made maps for one playlist, with links to osu.ppy.sh.

The generator scripts expect a `Mapperatorinator` checkout and a `.venv` in the same folder as the
script, so copy them next to yours. No music or beatmaps are included.
