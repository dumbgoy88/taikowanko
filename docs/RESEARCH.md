# Research notes

What was looked up, what was measured, and what it changed. Search summaries were used for some
Japanese pages where only excerpts were available; those are marked (excerpt).

## This player (measured from six local osu! replays, 23 Dec 2026)

Judging the replays with this app reproduces osu!'s own great/ok/miss counts exactly on five plays
and within one hit on the sixth, so the numbers below can be trusted to that extent.

- **The star numbers were misleading.** Five of the six plays were osu!standard maps converted to
  taiko, and lazer stores their standard rating. Rated as taiko they are 0.89 to 1.49★, not 1.7 to
  2.7★. The working level comes out near 1.15★ taiko.
- Hits that land are steady: average error between −5 and +19 ms, spread 25–35 ms.
- Mistakes are mixed: 77 on the wrong zone, 70 never struck, 39 struck far too late.
- After a colour change 82% of notes are hit, on a repeated colour 92% (571 notes each, compared at
  matching note spacing). This is the clearest weakness.
- DKK groups: 43% against 88% for other three-note groups at the same speed, but over only seven
  groups. Treated as an early sign.
- None of the six charts contained a single 16th-note burst.

## This library

241 native taiko difficulties, 175 converted, in osu!lazer 2026.1223.1.

- **The easiest native chart with a three-note 16th burst is 2.40★.** Between 1.0★ and 2.4★ there
  are only beats and 8ths; from 2.4★ up a chart typically has 20–50 bursts. The ranking criteria
  explain this: Kantan and Futsuu may not go below 1/2 and 1/3 beat, Muzukashii allows runs of up
  to five 1/4 notes. The practice set exists to fill this step.

## Physical playing

- **Grip**: pinch between thumb and index finger, other fingers supporting; do not clench.
  Hit with the wrist. ([former ranker's blog](https://taikomasterysuke.hatenablog.com/entry/2022/03/08/205152),
  [Minamitori](https://minamitori.jp/column/column-1804/) (excerpt),
  [Kodansha interview](https://cocreco.kodansha.co.jp/telemaga/news/phra2?page=2) (excerpt))
- An alternative little-finger grip reaches the rim more easily and is less precise in rolls.
  ([Chiebukuro](https://detail.chiebukuro.yahoo.co.jp/qa/question_detail/q14164513759) (excerpt))
- **Rebound**: relax at impact so the bounce survives; steep strikes waste it.
  ([Yaza Bachi Koubou](https://yaza-bati-koubou.com/%E3%82%B3%E3%83%A9%E3%83%A0/setumei/) (excerpt))
- **Rim**: lean slightly toward the hand that plays the rim. (same blog as above)
- **Lead hand restarting (利き手始動) or alternating (交互)?** Sources disagree. Restarting makes each
  pattern feel the same and fixes "which hand now?" in chains of ドドカ, but tires the strong hand.
  Alternating is the long-term foundation; a staged way in is: use the weak hand more, alternate
  8ths, then start 16th triplets from either hand.
  ([Chiebukuro](https://detail.chiebukuro.yahoo.co.jp/qa/question_detail/q14266523884) (excerpt),
  [rhythm-maker](https://rhythm-maker.com/kougo/))
  → Both are taught, with trade-offs; restarting is the default suggestion for now.
- **One hand per colour** clears むずかしい quickly but is a dead end for mixed bursts. Mentioned as
  temporary.
- No good source was found for home-drum height and distance. That lesson uses general ergonomics
  (forearms sloping gently down, elbows near the body) and says how to check it on yourself.

Keyboard advice that was deliberately not used: finger-based layouts (KDDK/DDKK), and speed targets
from keyboard players. On a drum, colour changes cost arm movement, which keyboard maps ignore.

## Rythmagica TDC10

See [CONTROLLER.md](CONTROLLER.md).

## osu! formats and rules

- Hit windows and scoring: [osu! wiki, taiko judgement](https://osu.ppy.sh/wiki/en/Gameplay/Judgement/osu%21taiko).
  Great ±(50−3·OD), OK ±(120−8·OD) up to OD 5. A second hand within 30 ms upgrades a large note.
- Difficulty guidelines: [ranking criteria, osu!taiko](https://osu.ppy.sh/wiki/en/Ranking_criteria/osu%21taiko).
- lazer storage: files are named by SHA-256 and the file names exist only in `client.realm`
  ([wiki](https://github.com/ppy/osu/wiki/User-file-storage)).
- Star ratings: [rosu-pp](https://github.com/MaxOhn/rosu-pp) 4.0.1 against the values lazer stored
  here: at most 0.012★ apart on all 80 native charts below 2.6★, up to 0.27★ apart above 5★ (lazer's
  algorithm is newer). Original charts therefore show lazer's own number.

## Audio measurements

- Charted note times lead the detected attack by a median of 27 ms (MP3, 46 songs) and 26 ms (OGG,
  18 songs). The detector itself is within 4 ms on synthetic clicks. Music is shifted 22 ms to
  compensate, so a calibrated player lands in the centre.
- Rubber Band's default engine moves drum attacks by up to 27 ms at half speed. Its R3 engine stays
  within about 1 ms, so that is what slow practice uses.
- The tempo finder for songs without charts agrees with the charted BPM on 51 of 54 steady songs
  (counting half and double time as agreement) and with the beat position on 46. The rest are
  mostly half-beat errors, which one button corrects.

## Mapperatorinator

Commit a6048f5, config v32, ROCm PyTorch 2.10, taiko checkpoint already cached. Supported options
were read from its `config.py`: `gamemode`, `difficulty`, `seed`, `end_time`, `scroll_speed_ratio`,
`overall_difficulty` and others. One 90-second song took 28 s on the RX 9070 XT.
([repository](https://github.com/OliBomby/Mapperatorinator))
