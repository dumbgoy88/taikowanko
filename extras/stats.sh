#!/usr/bin/env bash
# Print stars + object counts for each generated .osz under output/
ROOT="$(cd "$(dirname "$0")" && pwd)"
for z in "$ROOT"/output/*/*.osz; do
  d="$(dirname "$z")/x"; mkdir -p "$d"; unzip -oq "$z" -d "$d"
  f=$(ls "$d"/*.osu | head -1)
  "$ROOT/.venv/bin/python" - "$f" <<'PY'
import sys, rosu_pp_py as r
f=sys.argv[1]; m=r.Beatmap(path=f); s=r.Difficulty().calculate(m)
ho=open(f,encoding='utf8').read().split('[HitObjects]')[1].split()
c=sum(1 for l in ho if int(l.split(',')[3])&1); sl=sum(1 for l in ho if int(l.split(',')[3])&2)
print(f"{f.split('/output/')[1].split('/')[0]:10s} {s.stars:.2f}*  circles={c} sliders={sl}")
PY
done
